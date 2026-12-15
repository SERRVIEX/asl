#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>An iterator method: its factory, cursor and cleanup functions.</summary>
public sealed partial class BytecodeGenerator
{
    private IteratorInfo? _iterator;
    private BytecodeBlock? _iteratorDone;
    private readonly List<BytecodeBlock> _resumeBlocks = [];

    /// <summary>Generates the functions a method with a <c>yield</c> becomes.</summary>
    /// <param name="method">The method that yielded.</param>
    /// <param name="body">Its bound body.</param>
    /// <param name="info">The state machine the binder built.</param>
    private void GenerateIteratorMethod(MethodSymbol method, BoundBlock body, IteratorInfo info)
    {
        // The machine at the arguments in reach, where the iterator is generic (see MachineAt)
        (TypeSymbol machine, ASLType? constructed) = MachineAt(info.Machine);
        var machineType = new BytecodeType(BytecodeTypeKind.Ptr, machine);

        Optimise.Run(GenerateIteratorFactory(method, info, machine, machineType));
        Optimise.Run(GenerateIteratorNext(body, info, MachineMethod(info.Next, constructed), machineType));

        BytecodeFunction close = Begin(MachineMethod(info.Close, constructed), machineType);
        close.ReturnType = BytecodeType.Void;
        _builder.EmitVoid(Op.FieldStore, BytecodeType.Bool, info.ClosingField, BytecodeOperand.Parameter(0),
            _builder.ConstInt(1, BytecodeType.Bool));
        _builder.EmitCall(Op.Call, BytecodeType.Bool, MachineMethod(info.Next, constructed), BytecodeOperand.Parameter(0));
        _builder.EmitReturn(default);
        Optimise.Run(close);

        // Current hands back the field the last yield wrote.
        BytecodeFunction current = Begin(MachineMethod(info.Current, constructed), machineType);
        current.ReturnType = TypeOf(info.ElementType);
        _builder.EmitReturn(_builder.EmitSymbol(
            Op.FieldLoad, TypeOf(info.ElementType), info.CurrentField, BytecodeOperand.Parameter(0)));
        Optimise.Run(current);

        // GetIterator returns the machine itself: one object is both the sequence and the cursor over
        // it, so iterating what an iterator returned allocates nothing more.
        BytecodeFunction getIterator = Begin(MachineMethod(info.GetIterator, constructed), machineType);
        getIterator.ReturnType = machineType;
        _builder.EmitReturn(BytecodeOperand.Parameter(0));
        Optimise.Run(getIterator);
    }

    private BytecodeFunction Begin(MethodSymbol method, BytecodeType machineType)
    {
        _iterator = null;
        _async = null;
        BytecodeFunction function = _module.AddFunction(method, method.QualifiedName);
        _builder.Begin(function);
        function.ParameterTypes.Add(machineType);
        function.ParameterNames.Add("self");
        _builder.Block = function.AddBlock("bb0");
        return function;
    }

    /// <summary>
    /// The method the caller sees, whose body no longer runs anything the source wrote.
    /// </summary>
    /// <remarks>
    /// It makes the machine, copies the arguments in, and hands it back. Everything else moved to
    /// <c>Next</c>.
    /// </remarks>
    private BytecodeFunction GenerateIteratorFactory(
        MethodSymbol method, IteratorInfo info, TypeSymbol machineSymbol, BytecodeType machineType)
    {
        _locals.Clear();
        _parameterSlots.Clear();
        _capturedFields.Clear();
        _capturedSelf = null;
        _iterator = null;

        BytecodeFunction factory = _module.AddFunction(method, method.QualifiedName);
        _builder.Begin(factory);
        factory.ReturnType = TypeOf(method.ReturnType);

        var owner = method.Container as TypeSymbol;
        bool hasReceiver = owner is not null && !method.IsStatic;
        if (hasReceiver)
        {
            factory.ParameterTypes.Add(TypeOf(_types.SelfType(owner!)));
            factory.ParameterNames.Add("self");
        }

        foreach (ParameterSymbol parameter in method.Parameters)
        {
            factory.ParameterTypes.Add(TypeOf(parameter.Type));
            factory.ParameterNames.Add(parameter.Name);
        }

        _builder.Block = factory.AddBlock("bb0");
        BytecodeOperand machine = _builder.EmitSymbol(Op.New, machineType, machineSymbol);

        if (info.SelfField is { } selfField && hasReceiver)
        {
            _builder.EmitVoid(
                Op.FieldStore,
                TypeOf(_types.SelfType(owner!)),
                selfField,
                machine,
                BytecodeOperand.Parameter(0));
        }

        int index = hasReceiver ? 1 : 0;
        foreach (ParameterSymbol parameter in method.Parameters)
        {
            foreach (BoundCapture slot in info.Slots)
            {
                if (ReferenceEquals(slot.Captured, parameter))
                {
                    _builder.EmitVoid(
                        Op.FieldStore,
                        TypeOf(parameter.Type),
                        slot.Field,
                        machine,
                        BytecodeOperand.Parameter(index));
                    break;
                }
            }

            index++;
        }

        _builder.EmitReturn(machine);
        return factory;
    }

    /// <summary><c>Next</c>: the original body, chopped at its yields.</summary>
    /// <remarks>
    /// The dispatch block is the entry, so it is created first and filled in last — which resume
    /// points exist is not known until the body has been walked.
    /// </remarks>
    private BytecodeFunction GenerateIteratorNext(
        BoundBlock body, IteratorInfo info, MethodSymbol nextSymbol, BytecodeType machineType)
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
        _iterator = info;

        // Every parameter and local of the original method now lives in a field, so the body reads
        // and writes them through the receiver without knowing anything changed.
        foreach (BoundCapture slot in info.Slots)
        {
            _capturedFields[slot.Captured] = slot.Field;
        }

        BytecodeFunction next = _module.AddFunction(nextSymbol, nextSymbol.QualifiedName);
        _builder.Begin(next);
        next.ReturnType = BytecodeType.Bool;
        next.ParameterTypes.Add(machineType);
        next.ParameterNames.Add("self");

        BytecodeBlock dispatch = next.AddBlock("dispatch");
        BytecodeBlock entry = next.AddBlock("start");
        _iteratorDone = next.AddBlock("done");

        _builder.Block = entry;
        BytecodeBlock start = next.AddBlock("body");
        _builder.EmitBranchIf(IsClosing(info), _iteratorDone, start);
        _builder.Block = start;
        MarkIteratorDone(info);
        GenerateBlock(body);

        // Falling off the end of the body is the end of the sequence.
        _builder.EmitBranch(_iteratorDone);

        // Finished, and marked so: a later call returns false again rather than starting over.
        _builder.Block = _iteratorDone;
        MarkIteratorDone(info);
        _builder.EmitReturn(_builder.ConstInt(0, BytecodeType.Bool));

        _builder.Block = dispatch;
        BytecodeOperand state = _builder.EmitSymbol(
            Op.FieldLoad, BytecodeType.Int, info.StateField, BytecodeOperand.Parameter(0));

        var jump = new BytecodeInstruction { Op = Op.Switch, Type = BytecodeType.Int };
        jump.Operands.Add(state);
        jump.Operands.Add(BytecodeOperand.ForBlock(_iteratorDone));
        jump.CaseValues.Add(0);
        jump.CaseTargets.Add(entry);

        for (int i = 0; i < _resumeBlocks.Count; i++)
        {
            jump.CaseValues.Add(i + 1);
            jump.CaseTargets.Add(_resumeBlocks[i]);
        }

        dispatch.Instructions.Add(jump);

        _iterator = null;
        _iteratorDone = null;
        return next;
    }

    /// <summary>
    /// A <c>yield return</c>: write the element, record where to come back to, and return.
    /// </summary>
    /// <remarks>
    /// The block after this is a resume point, and the dispatch switch at the top branches to it —
    /// which is the whole of what a state machine is.
    /// </remarks>
    private void GenerateYieldReturn(BoundYieldReturn statement)
    {
        if (_iterator is not { } info)
        {
            return;
        }

        BytecodeOperand value = GenerateExpression(statement.Value);

        _builder.EmitVoid(
            Op.FieldStore,
            TypeOf(info.ElementType),
            info.CurrentField,
            BytecodeOperand.Parameter(0),
            value);

        _builder.EmitVoid(
            Op.FieldStore,
            BytecodeType.Int,
            info.StateField,
            BytecodeOperand.Parameter(0),
            _builder.ConstInt(_resumeBlocks.Count + 1, BytecodeType.Int));

        _builder.EmitReturn(_builder.ConstInt(1, BytecodeType.Bool));

        BytecodeBlock resume = _builder.NewBlock("resume");
        _resumeBlocks.Add(resume);
        _builder.Block = resume;
        MarkIteratorDone(info);
        BytecodeBlock continuation = _builder.NewBlock("yield.continue");
        BytecodeBlock closing = _builder.NewBlock("yield.close");
        _builder.EmitBranchIf(IsClosing(info), closing, continuation);
        _builder.Block = closing;
        _builder.EmitVoid(Op.FieldStore, BytecodeType.Bool, info.ClosingField, BytecodeOperand.Parameter(0),
            _builder.ConstInt(0, BytecodeType.Bool));
        LeaveThrough(0);
        _builder.EmitBranch(_iteratorDone!);
        _builder.Block = continuation;
    }

    private BytecodeOperand IsClosing(IteratorInfo info)
        => _builder.EmitSymbol(Op.FieldLoad, BytecodeType.Bool, info.ClosingField, BytecodeOperand.Parameter(0));

    private void MarkIteratorDone(IteratorInfo info)
        => _builder.EmitVoid(Op.FieldStore, BytecodeType.Int, info.StateField, BytecodeOperand.Parameter(0),
            _builder.ConstInt(-1, BytecodeType.Int));

    /// <summary>A local of an iterator is already a field: it has to survive the return a yield performs.</summary>
    private bool StoreHoisted(Symbol symbol, BytecodeType type, BytecodeOperand value)
    {
        if (!_capturedFields.TryGetValue(symbol, out FieldSymbol? field))
        {
            return false;
        }

        _builder.EmitVoid(Op.FieldStore, type, field, BytecodeOperand.Parameter(0), value);
        return true;
    }
}
