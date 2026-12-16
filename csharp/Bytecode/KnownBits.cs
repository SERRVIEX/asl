#nullable enable
using System.Collections.Generic;
using System.Numerics;

namespace ASL.Bytecode;

/// <summary>Bit positions that must be zero or one, even when the whole integer varies.</summary>
internal readonly record struct KnownBits(long Zero, long One)
{
    private long Known => Zero | One;
    private long Minimum => One | (long.MinValue & ~Zero);
    private long Maximum => One | (long.MaxValue & ~Zero);

    public static int Run(BytecodeFunction function)
    {
        // A register has a single definition. Only carry facts already proved in this
        // scan. Mutable slots and definitions we have yet to see supply no facts.
        var values = new Dictionary<int, KnownBits>();
        int changed = 0;
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (!ip.HasResult || ip.ResultIsSlot || !ip.Type.IsInteger) continue;
                if (ip.Op is Op.ConstInt or Op.ConstBool)
                {
                    values[ip.Result] = Exact(ip.IntConstant);
                    continue;
                }
                if (!CommonExpressions.Pure(ip) || ip.Operands.Count is < 1 or > 2) continue;
                KnownBits bits = Evaluate(ip, values);
                if (bits.Known == 0) continue;
                values[ip.Result] = bits;
                if (bits.Known != -1) continue;

                // Only replace the pure use. Calls and possibly faulting instructions
                // that supplied either operand still execute in their original order.
                if (Ops.IsComparison(ip.Op)) ip.Type = BytecodeType.Bool;
                ip.Op = Op.ConstInt;
                ip.IntConstant = bits.One;
                ip.SecondType = BytecodeType.Void;
                ip.Operands.Clear();
                ip.Unwind = null;
                changed++;
            }
        return changed;
    }

    private static KnownBits Exact(long value) => new(~value, value);

    private static KnownBits Read(BytecodeOperand input, Dictionary<int, KnownBits> values) => input.Kind switch
    {
        OperandKind.Immediate => Exact(input.Constant),
        OperandKind.Register => values.GetValueOrDefault(input.Index),
        _ => default,
    };

    private static KnownBits Evaluate(BytecodeInstruction ip, Dictionary<int, KnownBits> values)
    {
        BytecodeOperand first = ip.Operands[0];
        BytecodeOperand second = ip.Operands.Count == 2 ? ip.Operands[1] : default;
        KnownBits a = Read(first, values), b = Read(second, values);
        bool same = first.Kind is OperandKind.Register or OperandKind.Parameter
            && first.Kind == second.Kind && first.Index == second.Index;
        BytecodeTypeKind kind = ip.Type.Kind;
        if (Ops.IsComparison(ip.Op))
        {
            if (same) a = b = Exact(0);
            return ip.Op switch
            {
                Op.CmpEq or Op.CmpNe when ((a.One & b.Zero) | (a.Zero & b.One)) != 0 => Exact(ip.Op == Op.CmpNe ? 1 : 0),
                Op.CmpEq or Op.CmpNe when (a.Known & b.Known) == -1 => Exact(ip.Op == Op.CmpEq ? 1 : 0),
                Op.CmpLt => Less(a, b, false),
                Op.CmpLe => Less(a, b, true),
                Op.CmpGt => Less(b, a, false),
                Op.CmpGe => Less(b, a, true),
                _ => default,
            };
        }

        KnownBits result = ip.Op switch
        {
            Op.Sub or Op.Xor when same => Exact(0),
            Op.And => new(a.Zero | b.Zero, a.One & b.One),
            Op.Or => new(a.Zero & b.Zero, a.One | b.One),
            Op.Xor => new((a.Zero & b.Zero) | (a.One & b.One), (a.One & b.Zero) | (a.Zero & b.One)),
            Op.Not when kind == BytecodeTypeKind.I1 => a.Truth(true),
            Op.Not => new(a.One, a.Zero),
            Op.Shl or Op.Shr or Op.Ushr => a.Shift(ip.Op, b, kind == BytecodeTypeKind.I64),
            Op.Add or Op.Sub => Add(a, b, ip.Op == Op.Sub),
            Op.Neg => Add(Exact(0), a, true),
            Op.Mul => Product(a, b),
            Op.Conv when ip.SecondType.IsInteger => kind == BytecodeTypeKind.I1 ? a.Truth(false) : a,
            _ => default,
        };
        return result.Fit(kind);
    }

    // Forge sign-extends int results to a word, and zero-extends bytes.
    private KnownBits Fit(BytecodeTypeKind kind) => kind switch
    {
        BytecodeTypeKind.I32 => new(unchecked((int)Zero), unchecked((int)One)),
        BytecodeTypeKind.I8 => new(Zero | ~255L, One & 255),
        _ => this,
    };

    private KnownBits Truth(bool invert) => One != 0 ? Exact(invert ? 0 : 1)
        : Zero == -1 ? Exact(invert ? 1 : 0) : default;

    private static KnownBits Less(KnownBits a, KnownBits b, bool equal)
    {
        if (equal ? a.Maximum <= b.Minimum : a.Maximum < b.Minimum) return Exact(1);
        if (equal ? a.Minimum > b.Maximum : a.Minimum >= b.Maximum) return Exact(0);
        return default;
    }

    private KnownBits Shift(Op op, KnownBits count, bool wide)
    {
        // Only the low five or six bits of the count affect a shift.
        int mask = wide ? 63 : 31;
        if ((count.Known & mask) != mask) return Zero == -1 ? Exact(0) : default;
        int n = (int)(count.One & mask);
        if (op == Op.Shl) return new(~(~Zero << n), One << n);
        if (op == Op.Shr)
        {
            KnownBits signed = wide ? this : Fit(BytecodeTypeKind.I32);
            return new(signed.Zero >> n, signed.One >> n);
        }
        long word = wide ? -1 : uint.MaxValue;
        return new(~((~Zero & word) >>> n), (One & word) >>> n);
    }

    private static KnownBits Add(KnownBits a, KnownBits b, bool subtract)
    {
        // At each bit with two known inputs, the carry is bounded by setting every
        // unknown lower bit to zero or one. For a borrow, reverse the subtrahend.
        long low = unchecked(subtract ? a.One - ~b.Zero : a.One + b.One);
        long high = unchecked(subtract ? ~a.Zero - b.One : ~a.Zero + ~b.Zero);
        long known = a.Known & b.Known & ~(low ^ high);
        return new(~low & known, low & known);
    }

    private static KnownBits Product(KnownBits a, KnownBits b)
    {
        if ((a.Known & b.Known) == -1) return Exact(unchecked(a.One * b.One));
        int zeros = BitOperations.TrailingZeroCount(unchecked((ulong)~a.Zero))
            + BitOperations.TrailingZeroCount(unchecked((ulong)~b.Zero));
        return zeros >= 64 ? Exact(0) : new(~(-1L << zeros), 0);
    }
}
