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
/// what it returns lands where the call's result went.
/// </para>
/// <para>
/// A by-value parameter is copied into a local of its own on entry; that local, written once and only
/// read after, is the argument itself. What the instructions do is what they did in the callee: the
/// same field read through a null raises the same fault with the same words, from the caller's try
/// when it has one.
/// </para>
/// </remarks>
public static class Inline
{
    private const int MostInstructions = 20;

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
                    if (plan is null || Expand(plan, call, caller) is not { } body)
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
        if (code.Count == 0 || code.Count > MostInstructions || code[^1].Op != Op.Ret)
        {
            return null;
        }

        // Locals: each must be a by-value parameter's copy, stored once, never written again
        var slotOfRegister = new Dictionary<int, int>();
        int slots = 0;
        int at = 0;
        for (; at < code.Count && code[at].Op == Op.Alloca; at++)
        {
            BytecodeInstruction alloca = code[at];
            if (alloca.Type.Kind == BytecodeTypeKind.Struct || alloca.IntConstant > 1 || !alloca.HasResult)
            {
                return null;
            }

            slotOfRegister[alloca.Result] = slots++;
        }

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

            if (!(Plain.Contains(ip.Op) || IsNativeMath(ip)) || ip.Unwind is not null
                || ip.Type.Kind == BytecodeTypeKind.Struct)
            {
                return null;
            }

            // A load only of a parameter's local; nothing else may name a local by its register
            foreach (BytecodeOperand operand in ip.Operands)
            {
                if (operand.Kind == OperandKind.Register && slotOfRegister.ContainsKey(operand.Index)
                    && !(ip.Op == Op.Load && parameterRegisters.ContainsKey(operand.Index)))
                {
                    return null;
                }

                if (operand.Kind == OperandKind.Slot && !parameterSlots.ContainsKey(operand.Index)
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

        // Every used local accounted for: a parameter's copy, or one written once
        if (parameterSlots.Count + onceSlots.Count != usedSlots.Count)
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
        if (returned is { } value)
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

        return new Plan(body, parameterSlots, parameterRegisters, returned, directReturn, callee.ParameterTypes);
    }

    // The callee's instructions for this call, on the caller's registers; null when they will not fit
    private static List<BytecodeInstruction>? Expand(Plan plan, BytecodeInstruction call, BytecodeFunction caller)
    {
        // A value handed back with nowhere to land, or a result with no value: leave the call alone
        if (call.HasResult && plan.Returned is null)
        {
            return null;
        }

        var registers = new Dictionary<int, int>();
        var locals = new Dictionary<int, int>();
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
        List<BytecodeType> ParameterTypes);
}
