#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Copies small functions into the places that call them: a getter, a setter, an operator.</summary>
/// <remarks>
/// <para>
/// A call costs a frame — set up, filled, torn down — and a getter does nothing but read one field. So
/// a direct call to a function that is one block of a few plain instructions (fields, statics,
/// arithmetic, compares, conversions, calls — nothing that allocates, branches or catches) becomes
/// those instructions, in the caller, on fresh registers: its parameters are the call's arguments, and
/// what it returns lands where the call's result went. Making a struct is as plain as that: the local one is
/// kept in gets no allocation (Forge keeps it in the frame), so an operator on vectors is its arithmetic.
/// </para>
/// <para>
/// A by-value parameter is copied into a local of its own on entry; that local, written once and only
/// read after, is the argument itself. What the instructions do is what they did in the callee: the
/// same field read through a null raises the same fault with the same words, from the caller's try
/// when it has one.
/// </para>
/// <para>
/// A struct's local becomes a local of the caller. A struct parameter's copy is the argument itself only when
/// nothing in the body could change what either holds; else it is copied as a call copies it.
/// </para>
/// </remarks>
public static class Inline
{
    private const int MostInstructions = 20;

    // One on structs: each field is read, worked out and written on its own
    private const int MostStructInstructions = 48;

    // What a body may hold to be copied
    private static readonly HashSet<Op> Plain =
    [
        Op.ConstInt, Op.ConstFloat, Op.ConstBool, Op.ConstNull, Op.FieldLoad, Op.FieldStore, Op.StaticLoad,
        Op.StaticStore, Op.ArrayLen, Op.ArrayLoad, Op.ArrayStore, Op.Add, Op.Sub, Op.Mul, Op.Div, Op.Rem, Op.Neg, Op.And, Op.Or, Op.Xor,
        Op.Shl, Op.Shr, Op.Ushr, Op.Not, Op.CmpEq, Op.CmpNe, Op.CmpLt, Op.CmpLe, Op.CmpGt, Op.CmpGe, Op.Conv,
        Op.AddReal, Op.SubReal, Op.MulReal, Op.DivReal, Op.RemReal, Op.NegReal, Op.CmpEqReal, Op.CmpNeReal,
        Op.CmpLtReal, Op.CmpLeReal, Op.CmpGtReal, Op.CmpGeReal, Op.Load,

        // Calls too: a helper that calls a callback (`Apply(f, x)`) is copied with its call, which then
        // sits where its delegate is known. What the call throws lands in the caller's try, as before.
        Op.Call, Op.CallVirt, Op.CallIface, Op.CallDelegate,
    ];

    /// <summary>Copies every small enough callee into its callers.</summary>
    /// <param name="module">The module.</param>
    /// <returns>How many calls were replaced.</returns>
    public static int Run(BytecodeModule module)
    {
        ArgumentNullException.ThrowIfNull(module);
        var bySymbol = new Dictionary<MethodSymbol, BytecodeFunction>();
        foreach (BytecodeFunction function in module.Functions)
        {
            if (function.Symbol is { } symbol)
            {
                bySymbol.TryAdd(symbol, function);
            }
        }

        var plans = new Dictionary<BytecodeFunction, Plan?>();
        var specialized = new FunctionSpecialization();
        int inlined = 0;
        foreach (BytecodeFunction caller in module.Functions)
        {
            bool changed = false;
            var locals = new List<BytecodeInstruction>();
            foreach (BytecodeBlock block in caller.Blocks)
            {
                List<BytecodeInstruction> code = block.Instructions;
                for (int i = 0; i < code.Count; i++)
                {
                    BytecodeInstruction call = code[i];
                    if (call.Op != Op.Call || call.Symbol is not MethodSymbol method
                        || !bySymbol.TryGetValue(method, out BytecodeFunction? callee) || ReferenceEquals(callee, caller))
                    {
                        continue;
                    }

                    if (!plans.TryGetValue(callee, out Plan? plan))
                    {
                        plan = PlanFor(callee);
                        plans[callee] = plan;
                    }

                    if (call.Operands.Count != callee.ParameterTypes.Count) continue;
                    plan ??= specialized.TryPlan(callee, call);
                    if (plan is null || Expand(plan, call, caller, locals) is not { } body)
                    {
                        continue;
                    }

                    code.RemoveAt(i);
                    code.InsertRange(i, body);
                    i += body.Count - 1;
                    inlined++;
                    changed = true;
                }
            }

            if (changed)
            {
                List<BytecodeInstruction> entry = caller.Blocks[0].Instructions;
                entry.InsertRange(entry.TakeWhile(static ip => ip.Op == Op.Alloca).Count(), locals);
                caller.InvalidateSlotLimit();
                Optimise.Run(caller);
                // Plans hold the callee's instruction objects. Optimising this body may replace
                // producers and rewrite their users, so a plan made before those edits is stale.
                plans.Remove(caller);
                specialized.Invalidate(caller);
            }
        }

        return inlined;
    }

    internal static Plan? PlanFor(BytecodeFunction callee)
    {
        if (callee.Blocks.Count != 1)
        {
            return null;
        }

        List<BytecodeInstruction> code = callee.Blocks[0].Instructions;
        if (code.Count == 0 || code.Count > MostStructInstructions || code[^1].Op != Op.Ret
            || (code.Count > MostInstructions && !code.Exists(static ip => ip.Type.Kind == BytecodeTypeKind.Struct)))
        {
            return null;
        }

        // Locals: each must be a by-value parameter's copy, stored once, never written again, or hold a struct
        var slotOfRegister = new Dictionary<int, int>();
        var structs = new Dictionary<int, BytecodeInstruction>();
        int slots = 0;
        int at = 0;
        for (; at < code.Count && code[at].Op == Op.Alloca; at++)
        {
            BytecodeInstruction alloca = code[at];
            if (!alloca.HasResult)
            {
                return null;
            }

            if (alloca.Type.Kind == BytecodeTypeKind.Struct)
            {
                if (alloca.Type.Aggregate is not { } held || IsGeneric(held)) return null;
                structs[slots] = alloca;
            }
            else if (alloca.IntConstant > 1)
            {
                return null;
            }

            slotOfRegister[alloca.Result] = slots;
            slots += (int)Math.Max(alloca.IntConstant, 1);
        }

        StructLocals locals = StructLocals.Of(code, at, slotOfRegister, structs);

        var parameterSlots = new Dictionary<int, int>();
        var parameterRegisters = new Dictionary<int, int>();

        // A local of its own, written once before it is read (`const t = …;`): a register in the caller
        var onceSlots = new HashSet<int>();
        var body = new List<BytecodeInstruction>();
        for (; at < code.Count - 1; at++)
        {
            BytecodeInstruction ip = code[at];
            if (ip.Op == Op.Store && ip.Operands.Count == 2
                && ip.Operands[0].Kind == OperandKind.Parameter
                && ip.Operands[1].Kind == OperandKind.Register
                && slotOfRegister.TryGetValue(ip.Operands[1].Index, out int slot)
                && !parameterSlots.ContainsKey(slot))
            {
                parameterSlots[slot] = ip.Operands[0].Index;
                parameterRegisters[ip.Operands[1].Index] = ip.Operands[0].Index;
                continue;
            }

            // A struct parameter's copy that only stands for it
            if (ip.Op == Op.StructStore && locals.SlotOf(ip.Operands[0]) is int copied && locals.IsArgument(copied))
            {
                parameterSlots[copied] = ip.Operands[1].Index;
                parameterRegisters[structs[copied].Result] = ip.Operands[1].Index;
                structs.Remove(copied);
                continue;
            }

            if (!(Plain.Contains(ip.Op) || IsNativeMath(ip) || OnStructs(ip)) || ip.Unwind is not null)
            {
                return null;
            }

            // A load only of a parameter's local; nothing else may name a local by its register
            foreach (BytecodeOperand operand in ip.Operands)
            {
                if (operand.Kind == OperandKind.Register && slotOfRegister.TryGetValue(operand.Index, out int named)
                    && !structs.ContainsKey(named) && !(ip.Op == Op.Load && parameterRegisters.ContainsKey(operand.Index)))
                {
                    return null;
                }

                if (operand.Kind == OperandKind.Slot && !structs.ContainsKey(operand.Index) && !parameterSlots.ContainsKey(operand.Index)
                    && !onceSlots.Contains(operand.Index))
                {
                    return null;
                }
            }

            if (ip.HasResult && ip.ResultIsSlot)
            {
                // Only a local of its own, the first time it is written, by an instruction of its own
                // width: a register holds an int as an int and a float as a float, as the local would
                if (parameterSlots.ContainsKey(ip.Result) || !onceSlots.Add(ip.Result) || !SameWidth(ip))
                {
                    return null;
                }
            }

            if (ip.Op == Op.Load && (ip.Operands.Count != 1 || ip.Operands[0].Kind != OperandKind.Register))
            {
                return null;
            }

            body.Add(ip);
        }

        // Value forwarding can leave an alloca with no reads or writes. It reserves no value the
        // inline body needs, and must not stop an otherwise-small helper from being copied.
        var usedSlots = new HashSet<int>();
        foreach (BytecodeInstruction ip in code)
        {
            if (ip.HasResult && ip.ResultIsSlot) usedSlots.Add(ip.Result);
            foreach (BytecodeOperand operand in ip.Operands)
            {
                if (operand.Kind == OperandKind.Slot) usedSlots.Add(operand.Index);
                else if (operand.Kind == OperandKind.Register && slotOfRegister.TryGetValue(operand.Index, out int slot)) usedSlots.Add(slot);
            }
        }

        // Every used local accounted for: a parameter's copy, one written once, or a struct
        if (usedSlots.Any(used => !parameterSlots.ContainsKey(used) && !onceSlots.Contains(used) && !structs.ContainsKey(used)))
        {
            return null;
        }

        BytecodeInstruction ret = code[^1];
        BytecodeOperand? returned = ret.Operands.Count == 1 ? ret.Operands[0] : null;
        if (ret.Operands.Count > 1)
        {
            return null;
        }

        // A final producer can write the call's destination directly. Otherwise copy numeric
        // values at the return itself: assigning earlier would expose a result if later work throws.
        bool directReturn = false;
        if (callee.ReturnType.Kind == BytecodeTypeKind.Struct)
        {
            // A struct made or read in the body: the register it is in is the call's result. One of the locals is read into it
            if (returned is not { } given)
            {
                return null;
            }

            if (locals.SlotOf(given) is int from && structs.TryGetValue(from, out BytecodeInstruction? held))
            {
                // (A number no register of the body has: it is mapped, as theirs are)
                var read = new BytecodeInstruction { Op = Op.Load, Type = callee.ReturnType, Result = int.MaxValue, Span = ret.Span };
                read.Operands.Add(BytecodeOperand.Register(held.Result));
                body.Add(read);
                returned = BytecodeOperand.Register(read.Result);
            }
            else if (given.Kind != OperandKind.Register || !body.Exists(b => b.HasResult && !b.ResultIsSlot && b.Result == given.Index))
            {
                return null;
            }

            directReturn = true;
        }
        else if (returned is { } value)
        {
            directReturn = value.Kind == OperandKind.Register && body.Count != 0
                && body[^1].HasResult && !body[^1].ResultIsSlot && body[^1].Result == value.Index
                && body[^1].Op != Op.Load;
            bool known = value.Kind is OperandKind.Parameter or OperandKind.Immediate or OperandKind.ImmediateReal
                || value.Kind == OperandKind.Slot && (parameterSlots.ContainsKey(value.Index) || onceSlots.Contains(value.Index))
                || value.Kind == OperandKind.Register && body.Any(b => b.HasResult && !b.ResultIsSlot && b.Result == value.Index);
            if (!known || !directReturn && !callee.ReturnType.IsNumeric)
            {
                return null;
            }
        }

        return new Plan(body, parameterSlots, parameterRegisters, returned, directReturn, callee.ParameterTypes,
            [.. structs.Where(one => usedSlots.Contains(one.Key)).OrderBy(one => one.Key)
                .Select(one => (one.Key, one.Value, !locals.IsFilledFirst(one.Key)))]);
    }

    private static bool IsGeneric(TypeSymbol type) => type.TypeParameters.Count > 0 || type.InstantiatedFrom is not null;

    // What a body may do with a struct beside what is plain of everything: make one, copy one, name a field one is in
    private static bool OnStructs(BytecodeInstruction ip) => ip.Op switch
    {
        Op.New or Op.StructStore => ip.Symbol is TypeSymbol { AggregateKind: AggregateKind.Struct } type && !IsGeneric(type),
        Op.FieldAddr => true,
        _ => false,
    };

    // What a body does with its struct locals
    private sealed class StructLocals
    {
        private readonly Dictionary<int, int> _slotOfRegister;
        private readonly Dictionary<int, BytecodeInstruction> _structs;

        // By slot, the parameter it is a copy of; the ones written after, or not filled whole before anything else
        private readonly Dictionary<int, int> _copies = [];
        private readonly HashSet<int> _written = [];
        private readonly HashSet<int> _unfilled = [];
        private readonly HashSet<int> _seen = [];

        // The struct each register is in: a local's slot, or one made here
        private readonly Dictionary<int, int> _roots = [];
        private const int Made = -1;

        // Whether something in the body could change a struct that is not its own
        private bool _changesOthers;

        private StructLocals(Dictionary<int, int> slotOfRegister, Dictionary<int, BytecodeInstruction> structs)
        {
            _slotOfRegister = slotOfRegister;
            _structs = structs;
        }

        public static StructLocals Of(List<BytecodeInstruction> code, int at, Dictionary<int, int> slotOfRegister,
            Dictionary<int, BytecodeInstruction> structs)
        {
            var locals = new StructLocals(slotOfRegister, new Dictionary<int, BytecodeInstruction>(structs));
            for (; at < code.Count; at++) locals.Look(code[at]);
            return locals;
        }

        private void Look(BytecodeInstruction ip)
        {
            bool fills = ip.Op == Op.StructStore && SlotOf(ip.Operands[0]) is not null;
            for (int k = fills ? 1 : 0; k < ip.Operands.Count; k++)
            {
                if (SlotOf(ip.Operands[k]) is int read && _seen.Add(read)) _unfilled.Add(read);
            }

            int? root = ip.Operands.Count > 0 ? RootOf(ip.Operands[0]) : null;
            switch (ip.Op)
            {
                case Op.StructStore when SlotOf(ip.Operands[0]) is int into:
                    if (_seen.Add(into) && ip.Operands[1].Kind == OperandKind.Parameter) _copies[into] = ip.Operands[1].Index;
                    else _written.Add(into);
                    break;
                case Op.StructStore or Op.FieldStore or Op.FieldAddr:
                    if (root is { } slot) _written.Add(slot);
                    else _changesOthers = true;
                    if (ip.Op == Op.FieldAddr && root is { } addressed) _roots[ip.Result] = addressed;
                    break;
                case Op.ArrayStore when ip.Type.Kind == BytecodeTypeKind.Struct:
                    _changesOthers = true;
                    break;
                case Op.New:
                    _roots[ip.Result] = Made;
                    break;
                case Op.Load or Op.FieldLoad when ip.Type.Kind == BytecodeTypeKind.Struct && !ip.ResultIsSlot && root is { } inside:
                    _roots[ip.Result] = inside;
                    break;
                case Op.Ret when root is { } returned:
                    _written.Add(returned);
                    break;
                case Op.Call or Op.CallVirt or Op.CallIface or Op.CallDelegate when !IsNativeMath(ip):
                    _changesOthers = true;
                    break;
            }
        }

        /// <summary>The struct local an operand names, by its slot.</summary>
        public int? SlotOf(in BytecodeOperand operand)
        {
            int slot = operand.Kind == OperandKind.Slot ? operand.Index
                : operand.Kind == OperandKind.Register && _slotOfRegister.TryGetValue(operand.Index, out int own) ? own : -1;
            return _structs.ContainsKey(slot) ? slot : null;
        }

        private int? RootOf(in BytecodeOperand operand)
            => SlotOf(operand) ?? (operand.Kind == OperandKind.Register && _roots.TryGetValue(operand.Index, out int root) ? root : null);

        /// <summary>Whether a local is a parameter's copy that the argument can stand for.</summary>
        public bool IsArgument(int slot) => !_changesOthers && _copies.ContainsKey(slot) && !_written.Contains(slot) && !_unfilled.Contains(slot);

        /// <summary>Whether a local is given a whole struct before anything reads it or writes a part of it.</summary>
        public bool IsFilledFirst(int slot) => !_unfilled.Contains(slot);
    }

    // The callee's instructions for this call, on the caller's registers; null when they will not fit
    private static List<BytecodeInstruction>? Expand(Plan plan, BytecodeInstruction call, BytecodeFunction caller, List<BytecodeInstruction> added)
    {
        // A value handed back with nowhere to land, or a result with no value: leave the call alone
        if (call.HasResult && plan.Returned is null)
        {
            return null;
        }

        // What a struct's register stands for is read by its number: a result kept in a local has none
        bool structResult = plan.DirectReturn && plan.Returned is { } handed && call.Type.Kind == BytecodeTypeKind.Struct;
        if (structResult && call.ResultIsSlot)
        {
            return null;
        }

        var registers = new Dictionary<int, int>();
        var locals = new Dictionary<int, int>();
        var structs = new Dictionary<int, int>();
        var made = new List<BytecodeInstruction>();
        var arguments = call.Operands.ToArray();
        // Calls inside a helper may mutate caller locals through aliases or callbacks. A call
        // normally snapshots all its arguments before entering its body; keep that boundary.
        if (plan.Body.Any(ip => ip.Op is Op.Call or Op.CallVirt or Op.CallIface or Op.CallDelegate))
        {
            for (int i = 0; i < arguments.Length; i++)
            {
                if (arguments[i].Kind != OperandKind.Slot) continue;
                BytecodeType type = plan.ParameterTypes[i];
                if (type.Kind == BytecodeTypeKind.Struct) continue;
                if (!type.IsNumeric) return null;
                var snapshot = new BytecodeInstruction
                {
                    Op = Op.Conv, Type = type, SecondType = type, Result = caller.NextRegister(), Span = call.Span,
                };
                snapshot.Operands.Add(arguments[i]);
                made.Add(snapshot);
                arguments[i] = BytecodeOperand.Register(snapshot.Result);
            }
        }

        // A struct's local is one of the caller's, zero each time as a call's is (unless the body fills it first)
        foreach ((int slot, BytecodeInstruction local, bool isZeroed) in plan.Structs)
        {
            var alloca = new BytecodeInstruction
            {
                Op = Op.Alloca, Type = local.Type, SecondType = local.SecondType, DeclaredType = local.DeclaredType, Symbol = local.Symbol,
                IntConstant = local.IntConstant, Result = caller.NextRegister(), Span = call.Span,
            };
            structs[slot] = caller.SlotLimit + (int)added.Sum(static one => Math.Max(one.IntConstant, 1));
            added.Add(alloca);
            registers[local.Result] = alloca.Result;
            if (!isZeroed) continue;

            TypeSymbol type = local.Type.Aggregate!;
            var zero = new BytecodeInstruction { Op = Op.New, Type = local.Type, Symbol = type, Result = caller.NextRegister(), Span = call.Span, Unwind = call.Unwind };
            var fill = new BytecodeInstruction { Op = Op.StructStore, Type = local.Type, Symbol = type, IntConstant = Layout.Of(type).Size, Span = call.Span, Unwind = call.Unwind };
            fill.Operands.Add(BytecodeOperand.Register(alloca.Result));
            fill.Operands.Add(BytecodeOperand.Register(zero.Result));
            made.Add(zero);
            made.Add(fill);
        }

        foreach (BytecodeInstruction ip in plan.Body)
        {
            // A read of a parameter's local is the argument itself: nothing to copy
            if (ip.Op == Op.Load && plan.ParameterRegisters.TryGetValue(ip.Operands[0].Index, out int parameter))
            {
                // Stands for the argument wherever its result is read
                registers[ip.Result] = -1 - parameter;
                continue;
            }

            var copy = new BytecodeInstruction
            {
                Op = ip.Op,
                Type = ip.Type,
                SecondType = ip.SecondType,
                DeclaredType = ip.DeclaredType,
                Symbol = ip.Symbol,
                IntConstant = ip.IntConstant,
                FloatConstant = ip.FloatConstant,
                TextConstant = ip.TextConstant,
                Span = call.Span,
                Unwind = call.Unwind,
                Dispatches = ip.Dispatches,
            };

            foreach (BytecodeOperand operand in ip.Operands)
            {
                copy.Operands.Add(operand.Kind == OperandKind.Slot && locals.TryGetValue(operand.Index, out int local)
                    ? BytecodeOperand.Register(local)
                    : operand.Kind == OperandKind.Slot && structs.TryGetValue(operand.Index, out int own)
                    ? BytecodeOperand.Slot(own, operand.Width, operand.IsFloat)
                    : Map(operand, plan, arguments, registers));
            }

            if (ip.HasResult && ip.ResultIsSlot)
            {
                // The local of its own: a fresh register from here on
                int fresh = caller.NextRegister();
                locals[ip.Result] = fresh;
                copy.Result = fresh;
            }
            else if (ip.HasResult)
            {
                if (plan.DirectReturn && plan.Returned is { } value && value.Index == ip.Result && call.HasResult)
                {
                    // The returned value goes where the call's result went
                    copy.Result = call.Result;
                    copy.ResultIsSlot = call.ResultIsSlot;
                    copy.ResultSlotWidth = call.ResultSlotWidth;
                    copy.ResultSlotIsFloat = call.ResultSlotIsFloat;
                    if (structResult) registers[ip.Result] = call.Result;
                }
                else
                {
                    int fresh = caller.NextRegister();
                    registers[ip.Result] = fresh;
                    copy.Result = fresh;
                }
            }

            made.Add(copy);
        }

        if (call.HasResult && !plan.DirectReturn && plan.Returned is { } returned)
        {
            var copy = new BytecodeInstruction
            {
                Op = Op.Conv, Type = call.Type, SecondType = call.Type, DeclaredType = call.DeclaredType,
                Result = call.Result, ResultIsSlot = call.ResultIsSlot,
                ResultSlotWidth = call.ResultSlotWidth, ResultSlotIsFloat = call.ResultSlotIsFloat,
                Span = call.Span,
            };
            copy.Operands.Add(returned.Kind == OperandKind.Slot && locals.TryGetValue(returned.Index, out int local)
                ? BytecodeOperand.Register(local) : Map(returned, plan, arguments, registers));
            made.Add(copy);
        }

        return made;
    }

    // Whether what an instruction makes is exactly what its local holds, width and kind
    private static bool SameWidth(BytecodeInstruction ip)
    {
        int width = ip.ResultSlotWidth == 0 ? 8 : ip.ResultSlotWidth;
        return ip.Type.Kind switch
        {
            BytecodeTypeKind.I32 => width == 4 && !ip.ResultSlotIsFloat,
            BytecodeTypeKind.F32 => width == 4 && ip.ResultSlotIsFloat,
            BytecodeTypeKind.I8 => width == 1 && !ip.ResultSlotIsFloat,
            BytecodeTypeKind.F64 => width == 8 && ip.ResultSlotIsFloat,
            BytecodeTypeKind.I64 or BytecodeTypeKind.Ptr => width == 8 && !ip.ResultSlotIsFloat,
            _ => false,
        };
    }

    // The library's math that runs as one native instruction (Clamp, Lerp, Sin…): a call to one is as
    // plain as an addition
    private static bool IsNativeMath(BytecodeInstruction ip)
        => ip.Op == Op.Call && ip.Symbol is MethodSymbol method && ASL.Forge.ForgeLibrary.IsNativeMath(method);

    private static BytecodeOperand Map(BytecodeOperand operand, Plan plan, BytecodeOperand[] arguments, Dictionary<int, int> registers)
    {
        switch (operand.Kind)
        {
            case OperandKind.Parameter:
                return arguments[operand.Index];
            case OperandKind.Slot when plan.ParameterSlots.TryGetValue(operand.Index, out int parameter):
                return arguments[parameter];
            case OperandKind.Register when registers.TryGetValue(operand.Index, out int mapped):
                return mapped < 0 ? arguments[-1 - mapped] : BytecodeOperand.Register(mapped);
            default:
                return operand;
        }
    }

    // What a callee is made of, when it can be copied: its instructions, the locals that only hold a
    // parameter (by slot and by register, to which parameter), and what it returns
    internal sealed record Plan(
        List<BytecodeInstruction> Body,
        Dictionary<int, int> ParameterSlots,
        Dictionary<int, int> ParameterRegisters,
        BytecodeOperand? Returned,
        bool DirectReturn,
        List<BytecodeType> ParameterTypes,
        List<(int Slot, BytecodeInstruction Local, bool IsZeroed)> Structs);
}
