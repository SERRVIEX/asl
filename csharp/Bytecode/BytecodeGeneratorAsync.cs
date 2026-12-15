#nullable enable
using System.Linq;
namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>An async function: one bound body, two functions (see <see cref="AsyncInfo"/>).</summary>
public sealed partial class BytecodeGenerator
{
    private AsyncInfo? _async;

    private void GenerateAsyncMethod(MethodSymbol method, BoundBlock body, AsyncInfo info)
    {
        (TypeSymbol machine, ASLType? constructed) = MachineAt(info.Machine);
        var machineType = new BytecodeType(BytecodeTypeKind.Ptr, machine);
        Optimise.Run(GenerateAsyncStart(method, info, machine, machineType));
        Optimise.Run(GenerateAsyncStep(body, info, MachineMethod(info.Step, constructed), machineType));
    }

    /// <summary>The machine as this body is generated: the generic machine at the arguments in reach (a
    /// <c>Box&lt;int&gt;</c>'s holds ints), or the machine itself where nothing is generic.</summary>
    private (TypeSymbol Type, ASLType? Constructed) MachineAt(TypeSymbol machine)
    {
        if (machine.TypeParameters.Count == 0 || _substitution.Count == 0)
        {
            return (machine, null);
        }

        ASLType constructed = _types.Aggregate(machine, [.. machine.TypeParameters.Select(p => Concrete(_types.Parameter(p)))]);
        return (InstantiatedType(constructed) ?? machine, constructed);
    }

    /// <summary>One of the machine's methods at those arguments: the name dispatch looks for on it.</summary>
    private MethodSymbol MachineMethod(MethodSymbol method, ASLType? constructed)
        => constructed is null ? method : Instantiated(method, constructed, []) ?? method;

    /// <summary>
    /// The function the caller sees: makes the machine, copies the arguments in, and hands it to
    /// <c>AsyncRun.start</c>, which runs the body up to its first await and returns the promise.
    /// </summary>
    private BytecodeFunction GenerateAsyncStart(MethodSymbol method, AsyncInfo info, TypeSymbol machineSymbol, BytecodeType machineType)
    {
        _locals.Clear();
        _parameterSlots.Clear();
        _capturedFields.Clear();
        _capturedSelf = null;
        _iterator = null;
        _async = null;

        BytecodeFunction start = _module.AddFunction(method, method.QualifiedName);
        _builder.Begin(start);
        start.ReturnType = TypeOf(method.ReturnType);

        var owner = method.Container as TypeSymbol;
        bool hasReceiver = owner is not null && !method.IsStatic;
        if (hasReceiver)
        {
            start.ParameterTypes.Add(TypeOf(_types.SelfType(owner!)));
            start.ParameterNames.Add("self");
        }

        foreach (ParameterSymbol parameter in method.Parameters)
        {
            start.ParameterTypes.Add(TypeOf(parameter.Type));
            start.ParameterNames.Add(parameter.Name);
        }

        _builder.Block = start.AddBlock("bb0");
        BytecodeOperand machine = _builder.EmitSymbol(Op.New, machineType, machineSymbol);

        // A closure's: what it holds copied in (its captures, the instance it was written in)
        foreach ((FieldSymbol from, FieldSymbol to) in info.Copies)
        {
            BytecodeOperand held = _builder.EmitSymbol(Op.FieldLoad, TypeOf(from.Type), from, BytecodeOperand.Parameter(0));
            _builder.EmitVoid(Op.FieldStore, TypeOf(from.Type), to, machine, held);
        }

        if (info.SelfField is { } selfField && hasReceiver && !info.IsClosure)
        {
            _builder.EmitVoid(Op.FieldStore, TypeOf(_types.SelfType(owner!)), selfField, machine, BytecodeOperand.Parameter(0));
        }

        int index = hasReceiver ? 1 : 0;
        foreach (ParameterSymbol parameter in method.Parameters)
        {
            foreach (BoundCapture slot in info.Slots)
            {
                if (ReferenceEquals(slot.Captured, parameter))
                {
                    _builder.EmitVoid(Op.FieldStore, TypeOf(parameter.Type), slot.Field, machine, BytecodeOperand.Parameter(index));
                    break;
                }
            }

            index++;
        }

        MethodSymbol? run = info.Result.IsVoid ? info.Start : Instantiated(info.Start, null, [Concrete(info.Result)]);

        // A function written in place given to a delegate that returns nothing: its promise let go
        if (method.ReturnType.IsVoid)
        {
            _builder.EmitCall(Op.Call, BytecodeType.Pointer, run, machine);
            _builder.EmitReturn(default);
            return start;
        }

        _builder.EmitReturn(_builder.EmitCall(Op.Call, TypeOf(method.ReturnType), run, machine));
        return start;
    }

    /// <summary><c>step(run)</c>: the original body, cut at its awaits, going on from where it stopped.</summary>
    private BytecodeFunction GenerateAsyncStep(BoundBlock body, AsyncInfo info, MethodSymbol stepSymbol, BytecodeType machineType)
    {
        _locals.Clear();
        _parameterSlots.Clear();
        _capturedFields.Clear();
        _capturedSelf = info.SelfField;
        _breakTargets.Clear();
        _continueTargets.Clear();
        _resumeBlocks.Clear();
        _finallies.Clear();
        _caught.Clear();
        _iterator = null;
        _async = info;

        // Every parameter and local lives in a field: the body reads them through the machine
        foreach (BoundCapture slot in info.Slots)
        {
            _capturedFields[slot.Captured] = slot.Field;
        }

        BytecodeFunction step = _module.AddFunction(stepSymbol, stepSymbol.QualifiedName);
        _builder.Begin(step);
        step.ReturnType = BytecodeType.Void;
        step.ParameterTypes.Add(machineType);
        step.ParameterNames.Add("self");
        step.ParameterTypes.Add(TypeOf(info.Step.Parameters[0].Type));
        step.ParameterNames.Add("run");

        BytecodeBlock dispatch = step.AddBlock("dispatch");
        BytecodeBlock entry = step.AddBlock("start");
        BytecodeBlock gone = step.AddBlock("gone");

        _builder.Block = entry;
        GenerateBlock(body);
        if (_builder.Live)
        {
            _builder.EmitReturn(default);
        }

        // A state no await wrote: nothing to go on with
        _builder.Block = gone;
        _builder.EmitReturn(default);

        _builder.Block = dispatch;
        BytecodeOperand state = _builder.EmitSymbol(Op.FieldLoad, BytecodeType.Int, info.StateField, BytecodeOperand.Parameter(0));
        var jump = new BytecodeInstruction { Op = Op.Switch, Type = BytecodeType.Int };
        jump.Operands.Add(state);
        jump.Operands.Add(BytecodeOperand.ForBlock(gone));
        jump.CaseValues.Add(0);
        jump.CaseTargets.Add(entry);
        for (int i = 0; i < _resumeBlocks.Count; i++)
        {
            jump.CaseValues.Add(i + 1);
            jump.CaseTargets.Add(_resumeBlocks[i]);
        }

        dispatch.Instructions.Add(jump);

        _async = null;
        return step;
    }

    /// <summary>
    /// An <c>await</c>: record where to go on from, hand the promise to the run, and return. The block
    /// after is where the body goes on, and what the await gives is what the run says it went on with
    /// (a rejection is thrown from there, inside whatever <c>try</c> the await was in).
    /// </summary>
    private BytecodeOperand GenerateAwait(BoundAwait await)
    {
        BytecodeOperand promise = GenerateExpression(await.Promise);
        if (_async is not { } info || !_builder.Live)
        {
            return default;
        }

        _builder.EmitVoid(
            Op.FieldStore,
            BytecodeType.Int,
            info.StateField,
            BytecodeOperand.Parameter(0),
            _builder.ConstInt(_resumeBlocks.Count + 1, BytecodeType.Int));
        _builder.EmitCall(Op.Call, BytecodeType.Void, info.Suspend, BytecodeOperand.Parameter(1), promise);
        _builder.EmitReturn(default);

        BytecodeBlock resume = _builder.NewBlock("resume");
        _resumeBlocks.Add(resume);
        _builder.Block = resume;

        BytecodeOperand value = _builder.EmitCall(Op.Call, TypeOf(_types.Any), info.Resumed, BytecodeOperand.Parameter(1));
        return await.Type.IsVoid ? default : value;
    }

    /// <summary>An async function's <c>return</c>: the caller's promise settles with the value (an
    /// <c>any</c>, null for none), and the body is done.</summary>
    private bool GenerateAsyncReturn(BoundReturn statement)
    {
        if (_async is not { } info)
        {
            return false;
        }

        BytecodeOperand value = statement.Value is null
            ? _builder.Emit(Op.ConstNull, TypeOf(_types.Any))
            : GenerateExpression(statement.Value);

        // Every finally the return leaves runs before the promise settles
        LeaveThrough(0);
        _builder.EmitCall(Op.Call, BytecodeType.Void, info.Finish, BytecodeOperand.Parameter(1), value);
        _builder.EmitReturn(default);
        return true;
    }
}
