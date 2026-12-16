#nullable enable
using System.Collections.Generic;
using System.Text;

namespace ASL.Bytecode;

using ASL.Semantics;
using Facts = Dictionary<int, ReferenceFacts.Fact>;

/// <summary>Folds scalar observations of references without changing allocation or object identity.</summary>
internal static class ReferenceFacts
{
    private const int TextLimit = 256;

    internal enum Kind { Unknown, Null, NonNull, Array, Text }

    // A merge can lose the characters, retain the length, or prove only that a value is present.
    internal readonly record struct Fact(Kind Kind, int Length = -1, string? Text = null)
    {
        public Fact Join(Fact other)
        {
            if (this == other) return this;
            if (Kind is Kind.Unknown or Kind.Null || other.Kind is Kind.Unknown or Kind.Null) return default;
            if (Kind != other.Kind) return new(Kind.NonNull);
            return new(Kind, Length == other.Length ? Length : -1);
        }
    }

    public static int Run(BytecodeFunction function)
    {
        int count = function.Blocks.Count;
        bool needed = false;
        long budget = 0;
        foreach (var block in function.Blocks)
        {
            budget += 64L * block.Instructions.Count;
            if (!needed) needed = block.Instructions.Exists(ObservesReference);
        }
        if (!needed) return 0;

        var locals = NumericLocals.FindReferences(function);
        var slots = new HashSet<int>(locals.Values);
        var localRegisters = LocalRegisters(function);
        var incoming = new Facts?[count];
        var pending = new Queue<int>();
        var queued = new bool[count];
        void Reach(int index, Facts? facts)
        {
            budget -= 1L + (incoming[index]?.Count ?? facts?.Count ?? 0);
            if (budget < 0) return;
            if (incoming[index] is not { } current) incoming[index] = facts is null ? [] : new(facts);
            else
            {
                bool changed = false;
                foreach ((int key, Fact before) in current)
                {
                    Fact after = facts is null ? default : before.Join(facts.GetValueOrDefault(key));
                    if (before == after) continue;
                    if (after.Kind == Kind.Unknown) current.Remove(key);
                    else current[key] = after;
                    changed = true;
                }
                if (!changed) return;
            }
            if (!queued[index]) pending.Enqueue(index);
            queued[index] = true;
        }

        // Unwind edges may precede a write. Back edges may widen any optimistic entry fact.
        // A budget exit leaves the whole function unchanged.
        Reach(0, null);
        while (pending.TryDequeue(out int index))
        {
            queued[index] = false;
            var code = function.Blocks[index].Instructions;
            budget -= code.Count + incoming[index]!.Count;
            if (budget < 0) return 0;
            Facts facts = new(incoming[index]!);
            int? previous = null;
            for (int i = 0; i < code.Count; i++)
            {
                var ip = code[i];
                if (ip.Unwind is { } handler) Reach(handler.Index, null);
                int? last = previous;
                previous = Step(ip, facts, locals, slots);
                if (!Ops.IsTerminator(ip.Op)) continue;
                bool adjacent = ip.Op == Op.BrIf && i > 0 && ip.Operands[0] is { Kind: OperandKind.Register } condition
                    && !code[i - 1].ResultIsSlot && condition.Index == code[i - 1].Result;
                var refinement = adjacent && !last.HasValue ? Refinement(code, i - 1, facts, locals) : null;
                foreach (int key in facts.Keys)
                    if (key >= 0 && key < localRegisters.Length && localRegisters[key] > 0) facts.Remove(key);
                if (adjacent && last.HasValue)
                {
                    Reach(ip.Operands[last == 0 ? 2 : 1].Block!.Index, facts);
                    continue;
                }
                if (refinement is { } guard)
                {
                    // A failed text match imposes no nullness constraint.
                    if (guard.value.Kind == Kind.Null) facts[guard.key] = new Fact(Kind.NonNull);
                    Reach(ip.Operands[guard.equal ? 2 : 1].Block!.Index, facts);
                    facts[guard.key] = guard.value;
                    Reach(ip.Operands[guard.equal ? 1 : 2].Block!.Index, facts);
                    continue;
                }
                foreach (var operand in ip.Operands)
                    if (operand.Block is { } target) Reach(target.Index, facts);
                foreach (var target in ip.CaseTargets) Reach(target.Index, facts);
            }
        }
        if (budget < 0) return 0;

        int folded = 0;
        foreach (var block in function.Blocks)
        {
            if (incoming[block.Index] is not { } facts) continue;
            foreach (var ip in block.Instructions)
            {
                if (Step(ip, facts, locals, slots) is not int result) continue;
                bool boolean = Ops.IsComparison(ip.Op) || ip.Op == Op.DynamicTruthy;
                ip.Op = boolean ? Op.ConstBool : Op.ConstInt;
                if (boolean) ip.Type = BytecodeType.Bool;
                ip.IntConstant = result;
                ip.SecondType = BytecodeType.Void;
                ip.Operands.Clear();
                ip.Symbol = null;
                ip.DeclaredType = null;
                ip.Unwind = null;
                folded++;
            }
        }
        return folded;
    }

    private static bool ObservesReference(BytecodeInstruction ip)
        => ip.Op is Op.StringLen or Op.StringIndex or Op.ArrayLen or Op.StrEq or Op.StrNe
            or Op.IsInst or Op.DynamicTruthy or Op.DelegateEq or Op.DelegateNe
            || ip.Op is Op.CmpEq or Op.CmpNe && ip.Type.IsManagedPointer;

    // A definition used only in its own block need never be copied along outgoing edges.
    // Mark a use before its definition as cross-block too, since blocks can be out of order.
    internal static int[] LocalRegisters(BytecodeFunction function)
    {
        if (function.Blocks.Count == 1) return [];
        var owner = new int[function.RegisterCount];
        foreach (var block in function.Blocks)
            foreach (var ip in block.Instructions)
            {
                foreach (var arg in ip.Operands)
                    if (arg.Kind == OperandKind.Register && arg.Index < owner.Length && owner[arg.Index] != block.Index + 1)
                        owner[arg.Index] = -1;
                if (ip.HasResult && !ip.ResultIsSlot && ip.Result < owner.Length && owner[ip.Result] == 0)
                    owner[ip.Result] = block.Index + 1;
            }
        return owner;
    }

    // Registers are nonnegative. The complement of a slot index names the value held there.
    private static Fact Read(BytecodeOperand input, Facts facts) => input.Kind switch
    {
        OperandKind.Register => facts.GetValueOrDefault(input.Index),
        OperandKind.Slot => facts.GetValueOrDefault(~input.Index),
        _ => default,
    };

    private static (int key, Fact value, bool equal)? Refinement(List<BytecodeInstruction> code, int i, Facts facts,
        Dictionary<int, int> locals)
    {
        var cmp = code[i];
        bool pointer = cmp.Op is Op.CmpEq or Op.CmpNe && cmp.Type.IsManagedPointer;
        if (!pointer && cmp.Op is not (Op.StrEq or Op.StrNe)) return null;
        Fact Exact(BytecodeOperand arg)
        {
            if (pointer && IsZero(arg)) return new(Kind.Null);
            Fact value = Read(arg, facts);
            return value.Kind == Kind.Null || !pointer && value.Text != null ? value : default;
        }

        var input = cmp.Operands[0];
        var known = Exact(cmp.Operands[1]);
        if (known.Kind == Kind.Unknown)
        {
            known = Exact(input);
            input = cmp.Operands[1];
        }
        if (known.Kind == Kind.Unknown || input.Kind != OperandKind.Register) return null;

        // A load followed only by literal operands still names the value in that slot.
        int key = input.Index;
        if (i > 0 && code[i - 1] is { Op: Op.ConstString or Op.ConstNull, ResultIsSlot: false }) i--;
        if (i > 0 && code[i - 1] is { Op: Op.Load, ResultIsSlot: false } load && load.Result == key
            && load.Operands[0].Kind == OperandKind.Register && locals.TryGetValue(load.Operands[0].Index, out int slot))
            key = ~slot;
        return (key, known, cmp.Op is Op.CmpEq or Op.StrEq);
    }

    private static int? Step(BytecodeInstruction ip, Facts facts, Dictionary<int, int> locals, HashSet<int> slots)
    {
        int key;
        Fact value;
        if (ip.Op == Op.Store && ip.Operands is [var input, { Kind: OperandKind.Register } address]
            && locals.TryGetValue(address.Index, out int slot))
        {
            key = ~slot;
            value = Read(input, facts);
        }
        else if (ip.HasResult)
        {
            if (!ip.Type.IsManagedPointer && !ObservesReference(ip)) return null;
            var left = ip.Operands.Count > 0 ? Read(ip.Operands[0], facts) : default;
            var right = ip.Operands.Count > 1 ? Read(ip.Operands[1], facts) : default;
            if (!ip.Type.IsManagedPointer || Ops.IsComparison(ip.Op)) return Observe(ip, left, right);
            if (ip.ResultIsSlot && !slots.Contains(ip.Result)) return null;
            key = ip.ResultIsSlot ? ~ip.Result : ip.Result;
            value = ip.Op switch
            {
                Op.Load when ip.Operands[0].Kind == OperandKind.Register && locals.TryGetValue(ip.Operands[0].Index, out int from)
                    => facts.GetValueOrDefault(~from),
                Op.ConstNull => new(Kind.Null),
                Op.ConstString => Literal(ip.TextConstant),
                Op.StringConcat => Concat(left, right),
                Op.StringToChars => new(Kind.Array, left.Kind == Kind.Null ? 0 : left.Kind == Kind.Text ? left.Length : -1),
                Op.ArrayNew => new(Kind.Array, ip.Operands[0] is { Kind: OperandKind.Immediate, Constant: >= 0 and <= int.MaxValue } size
                    ? (int)size.Constant : -1),
                Op.New => new(Kind.NonNull),
                // A conversion from any shares this opcode and preserves null.
                Op.DelegateNew when ip.IntConstant == 0 => new(Kind.NonNull),
                Op.DelegateNew when left.Kind == Kind.Null => left,
                Op.Box when ip.SecondType.IsNumeric => new(Kind.NonNull),
                Op.Cast when left.Kind is Kind.Null or Kind.Text or Kind.Array => left,
                Op.AsInst when left.Kind == Kind.Null || left.Kind == Kind.Text && TestsString(ip) => left,
                _ => default,
            };
        }
        else return null;
        if (value.Kind == Kind.Unknown) facts.Remove(key);
        else facts[key] = value;
        return null;
    }

    private static bool TestsString(BytecodeInstruction ip) => ip.Symbol is null && ip.DeclaredType?.Kind == TypeKind.String;

    private static int? Observe(BytecodeInstruction ip, Fact left, Fact right)
    {
        switch (ip.Op)
        {
            case Op.ArrayLen when left.Kind == Kind.Array && left.Length >= 0:
            case Op.StringLen when left.Kind == Kind.Text && left.Length >= 0:
                return left.Length;
            case Op.StringIndex when left.Text is { } text && ip.Operands[1].Kind == OperandKind.Immediate:
                long index = ip.Operands[1].Constant;
                if (index < 0 || index >= left.Length) return null;
                foreach (var rune in text.EnumerateRunes()) if (index-- == 0) return rune.Value;
                return null;
            case Op.IsInst when left.Kind == Kind.Null: return 0;
            case Op.IsInst when TestsString(ip) && left.Kind is Kind.Text or Kind.Array: return left.Kind == Kind.Text ? 1 : 0;
            case Op.DynamicTruthy when left.Kind == Kind.Null: return 0;
            case Op.DynamicTruthy when left.Kind == Kind.Array: return 1;
            case Op.DynamicTruthy when left.Kind == Kind.Text && left.Length >= 0: return left.Length > 0 ? 1 : 0;
            case Op.CmpEq or Op.CmpNe when ip.Type.IsManagedPointer:
                // Null comparisons can already use an immediate zero after FoldImmediates.
                if (IsZero(ip.Operands[0])) left = new(Kind.Null);
                if (IsZero(ip.Operands[1])) right = new(Kind.Null);
                break;
            case Op.StrEq or Op.StrNe when left.Kind == Kind.Text && right.Kind == Kind.Text:
                if (left.Text != null && right.Text != null) return (left.Text == right.Text) == (ip.Op == Op.StrEq) ? 1 : 0;
                if (left.Length >= 0 && right.Length >= 0 && left.Length != right.Length) return ip.Op == Op.StrNe ? 1 : 0;
                return null;
            case Op.StrEq or Op.StrNe or Op.DelegateEq or Op.DelegateNe: break;
            default: return null;
        }
        if (left.Kind == Kind.Unknown || right.Kind == Kind.Unknown || left.Kind != Kind.Null && right.Kind != Kind.Null) return null;
        return (left.Kind == right.Kind) == (ip.Op is Op.CmpEq or Op.StrEq or Op.DelegateEq) ? 1 : 0;
    }

    private static bool IsZero(BytecodeOperand operand) => operand.Kind == OperandKind.Immediate && operand.Constant == 0;

    // ASL counts Unicode code points. Bound retained text to keep repeated concatenation cheap.
    private static Fact Literal(string text)
    {
        int length = 0;
        for (int at = 0; at < text.Length; length++)
        {
            if (!Rune.TryGetRuneAt(text, at, out var rune)) return new(Kind.NonNull);
            at += rune.Utf16SequenceLength;
        }
        return new(Kind.Text, length, length <= TextLimit ? text : null);
    }

    private static Fact Concat(Fact a, Fact b)
    {
        if (a.Kind == Kind.Null) a = new(Kind.Text, 0, "");
        if (b.Kind == Kind.Null) b = new(Kind.Text, 0, "");
        if (a.Kind != Kind.Text || b.Kind != Kind.Text || a.Length < 0 || b.Length < 0 || a.Length > int.MaxValue - b.Length)
            return new(Kind.NonNull);
        int length = a.Length + b.Length;
        return new(Kind.Text, length, length <= TextLimit && a.Text != null && b.Text != null ? a.Text + b.Text : null);
    }
}
