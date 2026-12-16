#nullable enable
using System;

namespace ASL.Bytecode;

/// <summary>
/// Tracks the exact bits of a real or a bounded union of closed integer intervals.
/// A missing fact means any value. The solver tracks unreachable edges separately.
/// </summary>
internal readonly record struct NumericFact
{
    private const int MaxParts = 8;
    private const int MaxLabels = 64;

    private readonly OperandKind _kind;
    private readonly long _min;
    private readonly long _max;
    private readonly Segment[]? _parts;

    public bool Unknown => _kind == OperandKind.None;
    public bool IsInteger => _kind == OperandKind.Immediate;
    public bool Exact => !Unknown && _min == _max;
    public long Min => IsInteger ? _min : long.MinValue;
    public long Max => IsInteger ? _max : long.MaxValue;
    private int Count => _parts?.Length ?? 1;

    public BytecodeOperand Constant => !Exact ? default : IsInteger
        ? BytecodeOperand.Immediate(_min) : BytecodeOperand.ImmediateReal(BitConverter.Int64BitsToDouble(_min));

    private NumericFact(OperandKind kind, long min, long max, Segment[]? parts = null)
        => (_kind, _min, _max, _parts) = (kind, min, max, parts);

    public bool Equals(NumericFact other) => _kind == other._kind && _min == other._min && _max == other._max
        && (_parts == other._parts || _parts.AsSpan().SequenceEqual(other._parts));

    public override int GetHashCode() => HashCode.Combine(_kind, _min, _max);

    public static NumericFact Of(BytecodeOperand operand) => new(operand.Kind, operand.Constant, operand.Constant);
    public static NumericFact Integer(long value) => new(OperandKind.Immediate, value, value);

    private static NumericFact Interval(long min, long max)
        => min > max || min == long.MinValue && max == long.MaxValue
            ? default : new(OperandKind.Immediate, min, max);

    private Segment Part(int index) => _parts == null ? new(Min, Max) : _parts[index];

    // Store a single interval inline. Only genuinely disjoint results need a shared
    // immutable array. On overflow, cover every possible value with the outer bounds.
    private static NumericFact Normalize(Span<Segment> ranges)
    {
        if (ranges.Length == 0) return default;
        if (ranges.Length == 1) return Interval(ranges[0].Lo, ranges[0].Hi);
        ranges.Sort();
        int last = 0;
        for (int i = 1; i < ranges.Length; i++)
        {
            var (lo, hi) = ranges[i];
            var previous = ranges[last];
            if (lo > previous.Hi && lo != previous.Hi + 1) ranges[++last] = ranges[i];
            else if (hi > previous.Hi) ranges[last] = new(previous.Lo, hi);
        }
        long min = ranges[0].Lo, max = ranges[last].Hi;
        if (last == 0 || last >= MaxParts) return Interval(min, max);
        return new(OperandKind.Immediate, min, max, ranges[..(last + 1)].ToArray());
    }

    public bool Contains(long value)
    {
        if (value < Min || value > Max) return false;
        if (_parts == null) return true;
        foreach (var part in _parts)
        {
            if (value < part.Lo) return false;
            if (value <= part.Hi) return true;
        }
        return false;
    }

    private bool Overlaps(NumericFact other)
    {
        if (Max < other.Min || other.Max < Min) return false;
        if (_parts == null && other._parts == null) return true;
        int i = 0, j = 0;
        while (i < Count && j < other.Count)
        {
            var a = Part(i);
            var b = other.Part(j);
            if (a.Hi < b.Lo) i++;
            else if (b.Hi < a.Lo) j++;
            else return true;
        }
        return false;
    }

    public NumericFact Join(NumericFact next, bool widen)
    {
        if (this == next) return this;
        if (!IsInteger || !next.IsInteger) return default;
        if (widen)
            return Interval(next.Min < Min ? long.MinValue : Min, next.Max > Max ? long.MaxValue : Max);
        if (_parts == null && next.Min >= Min && next.Max <= Max) return this;
        if (next._parts == null && Min >= next.Min && Max <= next.Max) return next;
        Span<Segment> ranges = stackalloc Segment[2 * MaxParts];
        int n = 0;
        for (int i = 0; i < Count; i++) ranges[n++] = Part(i);
        for (int i = 0; i < next.Count; i++) ranges[n++] = next.Part(i);
        return Normalize(ranges[..n]);
    }

    private NumericFact Intersect(NumericFact other)
    {
        if (Unknown) return other;
        if (other.Unknown) return this;
        if (_parts == null && other._parts == null)
            return Interval(Math.Max(Min, other.Min), Math.Min(Max, other.Max));
        Span<Segment> ranges = stackalloc Segment[2 * MaxParts];
        int i = 0, j = 0, n = 0;
        while (i < Count && j < other.Count)
        {
            var a = Part(i);
            var b = other.Part(j);
            long lo = Math.Max(a.Lo, b.Lo), hi = Math.Min(a.Hi, b.Hi);
            if (lo <= hi) ranges[n++] = new(lo, hi);
            if (a.Hi < b.Hi) i++;
            else j++;
        }
        return Normalize(ranges[..n]);
    }

    // Null means every possible value has a label. For very large tables keep
    // the original default edge instead of sorting an unbounded number of keys.
    public NumericFact? Without(ReadOnlySpan<long> labels)
    {
        if (labels.Length == 0 || labels.Length > MaxLabels) return this;
        Span<long> sorted = stackalloc long[labels.Length];
        labels.CopyTo(sorted);
        sorted.Sort();
        Span<Segment> ranges = stackalloc Segment[MaxParts];
        int n = 0, pos = 0;
        for (int i = 0; i < Count; i++)
        {
            var (lo, hi) = Part(i);
            bool exhausted = false;
            while (pos < sorted.Length && sorted[pos] <= hi)
            {
                long value = sorted[pos++];
                if (value < lo) continue;
                if (value > lo)
                {
                    if (n == MaxParts) return this;
                    ranges[n++] = new(lo, value - 1);
                }
                if (value == hi) { exhausted = true; break; }
                lo = value + 1;
            }
            if (!exhausted)
            {
                if (n == MaxParts) return this;
                ranges[n++] = new(lo, hi);
            }
        }
        return n == 0 ? null : Normalize(ranges[..n]);
    }

    public NumericFact Restrict(Op op, NumericFact other) => op switch
    {
        Op.CmpEq => Intersect(other),
        Op.CmpNe when other.Exact && Contains(other.Min) => Without([other.Min]) ?? default,
        Op.CmpLt when other.Max != long.MinValue => Intersect(Interval(long.MinValue, other.Max - 1)),
        Op.CmpLe => Intersect(Interval(long.MinValue, other.Max)),
        Op.CmpGt when other.Min != long.MaxValue => Intersect(Interval(other.Min + 1, long.MaxValue)),
        Op.CmpGe => Intersect(Interval(other.Min, long.MaxValue)),
        _ => this,
    };

    public static Op Inverse(Op op) => op switch
    {
        Op.CmpEq => Op.CmpNe, Op.CmpNe => Op.CmpEq,
        Op.CmpLt => Op.CmpGe, Op.CmpLe => Op.CmpGt,
        Op.CmpGt => Op.CmpLe, Op.CmpGe => Op.CmpLt,
        _ => op,
    };

    public static Op Reverse(Op op) => op switch
    {
        Op.CmpLt => Op.CmpGt, Op.CmpLe => Op.CmpGe,
        Op.CmpGt => Op.CmpLt, Op.CmpGe => Op.CmpLe,
        _ => op,
    };

    public static NumericFact Compare(Op op, NumericFact a, NumericFact b)
    {
        if (a.Exact && b.Exact && op is Op.CmpEq or Op.CmpNe)
            return Integer((a.Min == b.Min) == (op == Op.CmpEq) ? 1 : 0);
        bool apart = op is Op.CmpEq or Op.CmpNe && !a.Overlaps(b);
        bool? result = op switch
        {
            Op.CmpEq when apart => false, Op.CmpNe when apart => true,
            Op.CmpLt when a.Max < b.Min => true, Op.CmpLt when a.Min >= b.Max => false,
            Op.CmpLe when a.Max <= b.Min => true, Op.CmpLe when a.Min > b.Max => false,
            Op.CmpGt when a.Min > b.Max => true, Op.CmpGt when a.Max <= b.Min => false,
            Op.CmpGe when a.Min >= b.Max => true, Op.CmpGe when a.Max < b.Min => false,
            _ => null,
        };
        return result.HasValue ? Integer(result.Value ? 1 : 0) : Interval(0, 1);
    }

    public bool Fits(BytecodeType type) => IsInteger && type.Kind switch
    {
        BytecodeTypeKind.I1 => Min >= 0 && Max <= 1,
        BytecodeTypeKind.I8 => Min >= 0 && Max <= byte.MaxValue,
        BytecodeTypeKind.I32 => Min >= int.MinValue && Max <= int.MaxValue,
        BytecodeTypeKind.I64 => true,
        _ => false,
    };

    public static NumericFact Calculate(BytecodeInstruction ip, NumericFact a, NumericFact b)
    {
        if (!ip.Type.IsInteger) return default;
        if (ip.Op is Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe or Op.CmpGt or Op.CmpGe)
            return Compare(ip.Op, a, b);
        if (ip.Op == Op.Conv && ip.SecondType.IsInteger && ip.DeclaredType?.Kind != Semantics.TypeKind.Char)
            return a.Fits(ip.Type) ? a : default;

        if ((a.Count > 1 || b.Count > 1) && ip.Op is Op.Add or Op.Sub or Op.Mul or Op.Neg
            && a.Count * b.Count <= 2 * MaxParts)
        {
            Span<Segment> ranges = stackalloc Segment[2 * MaxParts];
            int n = 0;
            for (int i = 0; i < a.Count; i++)
                for (int j = 0; j < b.Count; j++)
                {
                    var left = a.Part(i);
                    var right = b.Part(j);
                    var result = Arithmetic(ip, Interval(left.Lo, left.Hi), Interval(right.Lo, right.Hi));
                    if (result.Unknown) return default;
                    ranges[n++] = new(result.Min, result.Max);
                }
            return Normalize(ranges[..n]);
        }
        return Arithmetic(ip, a, b);
    }

    private static NumericFact Arithmetic(BytecodeInstruction ip, NumericFact a, NumericFact b)
    {
        // Use wider endpoints, then discard a proof if any result could wrap.
        // Only an exact, non-zero divisor permits reasoning about a remainder.
        Int128 low, high;
        switch (ip.Op)
        {
            case Op.Add: low = (Int128)a.Min + b.Min; high = (Int128)a.Max + b.Max; break;
            case Op.Sub: low = (Int128)a.Min - b.Max; high = (Int128)a.Max - b.Min; break;
            case Op.Neg: low = -(Int128)a.Max; high = -(Int128)a.Min; break;
            case Op.Mul:
                Int128 ll = (Int128)a.Min * b.Min, lh = (Int128)a.Min * b.Max;
                Int128 hl = (Int128)a.Max * b.Min, hh = (Int128)a.Max * b.Max;
                low = Int128.Min(Int128.Min(ll, lh), Int128.Min(hl, hh));
                high = Int128.Max(Int128.Max(ll, lh), Int128.Max(hl, hh));
                break;
            case Op.Rem when b.IsInteger && b.Exact && b.Min != 0:
                Int128 limit = Int128.Abs(b.Min) - 1;
                low = a.Min >= 0 ? 0 : -limit;
                high = a.Max <= 0 ? 0 : limit;
                break;
            case Op.And when a.Min >= 0 || b.Min >= 0:
                low = 0;
                high = Int128.Min(a.Min >= 0 ? a.Max : long.MaxValue, b.Min >= 0 ? b.Max : long.MaxValue);
                break;
            default: return default;
        }
        if (low < long.MinValue || high > long.MaxValue) return default;
        var range = Interval((long)low, (long)high);
        return range.Fits(ip.Type) ? range : default;
    }

    private readonly record struct Segment(long Lo, long Hi) : IComparable<Segment>
    {
        public int CompareTo(Segment other) => Lo.CompareTo(other.Lo);
    }
}
