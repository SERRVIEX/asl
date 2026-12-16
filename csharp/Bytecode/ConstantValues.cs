#nullable enable
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace ASL.Bytecode;

using ASL.Runtime;
using ASL.Semantics;
using Facts = Dictionary<ConstantValues.Key, NumericFact>;

/// <summary>Tracks exact constants and bounded integers along executable edges.</summary>
internal sealed class ConstantValues
{
    // A pair of immutable inputs also has an ordering. Store its possible signs
    // (-1, 0, 1) in the same lattice so joins and loop widening work uniformly.
    internal readonly record struct Key(OperandKind Kind, int Index, int Other = -1)
    {
        public static Key Order(BytecodeOperand a, BytecodeOperand b, ref Op op)
        {
            if (a.Index <= b.Index) return new(OperandKind.None, a.Index, b.Index);
            op = NumericFact.Reverse(op);
            return new(OperandKind.None, b.Index, a.Index);
        }
    }

    // The register table describes definitions. Edge facts can narrow a register or
    // parameter locally, and hold the current contents of unaliased numeric slots.
    private readonly BytecodeFunction _function;
    private readonly Dictionary<int, int> _locals;
    private readonly HashSet<int> _slots;
    private readonly Dictionary<int, NumericFact> _registers = [];
    private readonly Facts?[] _incoming;
    private readonly Queue<int> _pending = new();
    private readonly bool[] _queued;
    private readonly int[] _changes;
    private Dictionary<int, List<int>>? _users;
    private int _source;
    private long _budget;

    private ConstantValues(BytecodeFunction function)
    {
        _function = function;
        foreach (BytecodeBlock block in function.Blocks) _budget += 96L * block.Instructions.Count;
        _locals = NumericLocals.Find(function);
        _slots = new(_locals.Values);
        _incoming = new Facts?[function.Blocks.Count];
        _queued = new bool[function.Blocks.Count];
        _changes = new int[function.Blocks.Count];
    }

    public static int Run(BytecodeFunction function)
    {
        if (function.Blocks.Count == 0) return 0;
        var analysis = new ConstantValues(function);
        analysis.Solve();
        // No bytecode edits have been made if a dense graph exhausts the work limit.
        return (analysis._budget < 0 ? 0 : analysis.Rewrite()) + Optimise.FoldImmediates(function);
    }

    private void Schedule(int block)
    {
        if (_queued[block]) return;
        _queued[block] = true;
        _pending.Enqueue(block);
    }

    private static bool Same(BytecodeOperand left, BytecodeOperand right)
        => left.Kind == right.Kind && left.Constant == right.Constant;

    private void Reach(BytecodeBlock target, Facts? facts)
    {
        int index = target.Index;
        _budget -= 1L + (_incoming[index]?.Count ?? facts?.Count ?? 0);
        if (_budget < 0) return;
        if (_incoming[index] is not { } current)
        {
            _incoming[index] = facts is null ? [] : new(facts);
            Schedule(index);
            return;
        }

        // Only cycles require widening. Applying it on the way out of a guard
        // would discard the fresh bound on every trip around the loop.
        bool widen = index <= _source && _changes[index] >= 4;
        bool changed = false;
        foreach (var (key, old) in current)
        {
            var joined = facts == null ? default : old.Join(facts.GetValueOrDefault(key), widen);
            if (joined == old) continue;
            if (joined.Unknown) current.Remove(key);
            else current[key] = joined;
            changed = true;
        }
        if (changed)
        {
            _changes[index]++;
            Schedule(index);
        }
    }

    private void Solve()
    {
        Reach(_function.Blocks[0], null);
        while (_pending.TryDequeue(out int index))
        {
            _source = index;
            _queued[index] = false;
            var code = _function.Blocks[index].Instructions;
            _budget -= code.Count + _incoming[index]!.Count;
            if (_budget < 0) return;
            var facts = new Facts(_incoming[index]!);
            for (int i = 0; i < code.Count; i++)
            {
                var ip = code[i];
                // An exception can precede the interrupted instruction's write.
                if (ip.Unwind is { } handler) Reach(handler, null);
                if (ip.HasResult && !ip.ResultIsSlot)
                {
                    facts.Remove(new(OperandKind.Register, ip.Result));
                    NumericFact value = Result(ip, facts);
                    if (_registers.TryGetValue(ip.Result, out var old))
                    {
                        value = old.Join(value, widen: false);
                        if (old != value)
                        {
                            // A widening definition may affect a distant consumer even
                            // when none of the intervening edge facts changed.
                            _users ??= RegisterUsers();
                            if (_users.TryGetValue(ip.Result, out var users))
                                foreach (int user in users)
                                    if (user != index && _incoming[user] != null) Schedule(user);
                        }
                    }
                    if (value.Unknown) _registers.Remove(ip.Result);
                    else _registers[ip.Result] = value;
                }
                Write(ip, facts);
                if (Ops.IsTerminator(ip.Op)) Successors(code, i, facts);
            }
        }
    }

    private NumericFact Value(BytecodeOperand operand, Facts facts)
    {
        if (operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal) return NumericFact.Of(operand);
        if (facts.TryGetValue(new(operand.Kind, operand.Index), out var refined)) return refined;
        return operand.Kind == OperandKind.Register ? _registers.GetValueOrDefault(operand.Index) : default;
    }

    private static NumericFact Ordering(Op op, BytecodeInstruction ip, Facts facts)
    {
        if (ip.Operands[0].Kind != OperandKind.Parameter || ip.Operands[1].Kind != OperandKind.Parameter)
            return default;
        var key = Key.Order(ip.Operands[0], ip.Operands[1], ref op);
        return facts.TryGetValue(key, out var order) ? NumericFact.Compare(op, order, NumericFact.Integer(0)) : default;
    }

    private NumericFact Result(BytecodeInstruction ip, Facts facts)
    {
        if (ip.Op is Op.ConstInt or Op.ConstBool) return NumericFact.Integer(ip.IntConstant);
        if (ip.Op == Op.ConstFloat) return NumericFact.Of(Real(ip.FloatConstant, ip.Type));
        if (ip.Op == Op.Load && ip.Operands is [{ Kind: OperandKind.Register } address]
            && _locals.TryGetValue(address.Index, out int slot)) return facts.GetValueOrDefault(new(OperandKind.Slot, slot));
        if (!ip.Type.IsNumeric || ip.Operands.Count is < 1 or > 2) return default;
        NumericFact left = Value(ip.Operands[0], facts);
        NumericFact right = ip.Operands.Count == 2 ? Value(ip.Operands[1], facts) : default;
        if (left.Exact && Evaluate(ip, left.Constant, right.Constant, out var result)) return NumericFact.Of(result);
        if (ip.Type.IsInteger && Ops.IsComparison(ip.Op) && ip.Operands.Count == 2
            && Ordering(ip.Op, ip, facts) is { Exact: true } proof) return proof;
        return NumericFact.Calculate(ip, left, right);
    }

    private void Write(BytecodeInstruction ip, Facts facts)
    {
        int slot;
        NumericFact value;
        if (ip.HasResult && ip.ResultIsSlot && _slots.Contains(ip.Result))
        {
            slot = ip.Result;
            value = Result(ip, facts);
        }
        else if (ip.Op == Op.Store && ip.Operands is [var input, { Kind: OperandKind.Register } address]
            && _locals.TryGetValue(address.Index, out slot))
        {
            value = Value(input, facts);
            if (value.IsInteger ? !value.Fits(ip.Type) : !Fits(value.Constant, ip.Type)) value = default;
        }
        else return;
        if (value.Unknown) facts.Remove(new(OperandKind.Slot, slot));
        else facts[new(OperandKind.Slot, slot)] = value;
    }

    internal static Op Comparison(Op branch) => branch switch
    {
        Op.BrEq or Op.BrEqReal => Op.CmpEq,
        Op.BrNe or Op.BrNeReal => Op.CmpNe,
        Op.BrLt or Op.BrLtReal => Op.CmpLt,
        Op.BrLe or Op.BrLeReal => Op.CmpLe,
        Op.BrGt or Op.BrGtReal => Op.CmpGt,
        Op.BrGe or Op.BrGeReal => Op.CmpGe,
        _ => Op.Unreachable,
    };

    private BytecodeBlock? Destination(BytecodeInstruction branch, Facts facts)
    {
        if (branch.Operands.Count < 2) return null;
        var left = Value(branch.Operands[0], facts);
        if (branch.Op == Op.BrIf && left.IsInteger && !left.Contains(0)) return branch.Operands[1].Block;
        if (branch.Op is Op.BrIf or Op.Switch) return Select(branch, left.Constant);
        if (branch.Operands.Count != 4 || Comparison(branch.Op) == Op.Unreachable) return null;
        var compare = Comparison(branch.Op);
        var right = Value(branch.Operands[1], facts);
        if (left.Exact && right.Exact)
        {
            var test = new BytecodeInstruction { Op = compare, Type = branch.Type };
            if (Evaluate(test, left.Constant, right.Constant, out var result))
                return branch.Operands[result.Constant != 0 ? 2 : 3].Block;
        }
        if (!branch.Type.IsInteger) return null;
        var proof = Ordering(compare, branch, facts);
        if (!proof.Exact) proof = NumericFact.Compare(compare, left, right);
        return proof.Exact ? branch.Operands[proof.Min != 0 ? 2 : 3].Block : null;
    }

    // A load is a snapshot. Only refine its source when no instruction could have
    // changed it since the read. The usual pair of loads before a comparison qualifies.
    private void Refine(Facts facts, BytecodeOperand operand, NumericFact value, List<BytecodeInstruction> code, int at)
    {
        if (value.Unknown || operand.Kind is not (OperandKind.Register or OperandKind.Parameter or OperandKind.Slot)) return;
        if (operand.Kind == OperandKind.Slot && !_slots.Contains(operand.Index)) return;
        facts[new(operand.Kind, operand.Index)] = value;
        if (operand.Kind != OperandKind.Register) return;
        for (int i = at - 1; i >= 0 && i >= at - 2; i--)
        {
            var load = code[i];
            if (load.Op != Op.Load || load.ResultIsSlot) break;
            if (load.Result == operand.Index && load.Operands is [{ Kind: OperandKind.Register } address]
                && _locals.TryGetValue(address.Index, out int slot))
                facts[new(OperandKind.Slot, slot)] = value;
        }
    }

    private void Successors(List<BytecodeInstruction> code, int at, Facts facts)
    {
        var ip = code[at];
        if (Destination(ip, facts) is { } taken)
        {
            Reach(taken, facts);
            return;
        }

        if (ip.Op == Op.Switch && ip.Type.IsInteger)
        {
            var input = ip.Operands[0];
            var range = Value(input, facts);
            if (range.Without(CollectionsMarshal.AsSpan(ip.CaseValues)) is { } remaining)
            {
                var fallback = new Facts(facts);
                Refine(fallback, input, remaining, code, at);
                Reach(ip.Operands[1].Block!, fallback);
            }
            for (int i = 0; i < ip.CaseValues.Count; i++)
            {
                if (!range.Contains(ip.CaseValues[i])) continue;
                if ((_budget -= 1 + facts.Count) < 0) return;
                var edge = new Facts(facts);
                Refine(edge, input, NumericFact.Integer(ip.CaseValues[i]), code, at);
                Reach(ip.CaseTargets[i], edge);
            }
            return;
        }

        bool split = ip.Op == Op.BrIf;
        var test = ip;
        int testAt = at;
        int saved = -1;
        if (split && at > 0 && ip.Operands[0].Kind == OperandKind.Register)
        {
            // Short-circuit expressions save the left boolean immediately before
            // testing it. The saved copy has the same truth on each outgoing edge.
            if (code[at - 1] is { Op: Op.Store, Type.Kind: BytecodeTypeKind.I1 } store
                && store.Operands is [{ Kind: OperandKind.Register } value, { Kind: OperandKind.Register } address]
                && value.Index == ip.Operands[0].Index && _locals.TryGetValue(address.Index, out int slot))
            {
                saved = slot;
                testAt--;
            }
            if (testAt > 0 && code[testAt - 1] is { HasResult: true, ResultIsSlot: false } prior
                && prior.Result == ip.Operands[0].Index && Ops.IsComparison(prior.Op)
                && (saved < 0 || !prior.Operands.Exists(o => o.Kind == OperandKind.Slot)))
                test = code[--testAt];
        }
        Op comparison = split ? test.Op : Comparison(ip.Op);
        bool integer = test.Type.IsInteger && comparison is Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe or Op.CmpGt or Op.CmpGe;
        if (split || integer)
        {
            var a = ip.Operands[0];
            var b = integer ? test.Operands[1] : default;
            var left = integer ? Value(test.Operands[0], facts) : default;
            var right = integer ? Value(b, facts) : default;
            for (int arm = 0; arm < 2; arm++)
            {
                bool yes = arm == 0;
                if ((_budget -= 1 + facts.Count) < 0) return;
                var edge = new Facts(facts);
                if (split)
                {
                    var condition = Value(a, facts);
                    var truth = yes ? condition.Restrict(Op.CmpNe, NumericFact.Integer(0)) : NumericFact.Integer(0);
                    Refine(edge, a, truth, code, at);
                }
                if (integer)
                {
                    var op = yes ? comparison : NumericFact.Inverse(comparison);
                    Refine(edge, test.Operands[0], left.Restrict(op, right), code, testAt);
                    Refine(edge, b, right.Restrict(NumericFact.Reverse(op), left), code, testAt);
                    if (test.Operands[0].Kind == OperandKind.Parameter && b.Kind == OperandKind.Parameter)
                    {
                        var key = Key.Order(test.Operands[0], b, ref op);
                        edge[key] = facts.GetValueOrDefault(key).Restrict(op, NumericFact.Integer(0));
                    }
                }
                if (saved >= 0)
                {
                    var truth = edge.GetValueOrDefault(new Key(a.Kind, a.Index));
                    if (truth.Exact) edge[new(OperandKind.Slot, saved)] = truth;
                    else edge.Remove(new(OperandKind.Slot, saved));
                }
                Reach(ip.Operands[ip.Operands.Count - (yes ? 2 : 1)].Block!, edge);
            }
            return;
        }

        foreach (BytecodeOperand operand in ip.Operands)
            if (operand.Block is { } target) Reach(target, facts);
        foreach (BytecodeBlock target in ip.CaseTargets) Reach(target, facts);
    }

    private Dictionary<int, List<int>> RegisterUsers()
    {
        var users = new Dictionary<int, List<int>>();
        foreach (BytecodeBlock block in _function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
                foreach (BytecodeOperand operand in ip.Operands)
                    if (operand.Kind == OperandKind.Register)
                    {
                        if (!users.TryGetValue(operand.Index, out var list)) users[operand.Index] = list = [];
                        if (list.Count == 0 || list[^1] != block.Index) list.Add(block.Index);
                    }
        return users;
    }

    internal static bool Fits(BytecodeOperand value, BytecodeType type) => value.Kind switch
    {
        OperandKind.Immediate => type.IsInteger && (type.Kind != BytecodeTypeKind.I1 || value.Constant is 0 or 1)
            && Same(Integer(value.Constant, type), value),
        OperandKind.ImmediateReal => type.IsFloat && Same(Real(value.RealValue, type), value),
        _ => false,
    };

    internal static BytecodeBlock? Select(BytecodeInstruction branch, BytecodeOperand value)
    {
        if (value.Kind != OperandKind.Immediate) return null;
        if (branch.Op == Op.BrIf) return branch.Operands[value.Constant != 0 ? 1 : 2].Block;
        if (branch.Op != Op.Switch) return null;
        int index = branch.CaseValues.IndexOf(value.Constant);
        return index >= 0 ? branch.CaseTargets[index] : branch.Operands[1].Block;
    }

    internal static void Jump(BytecodeInstruction branch, BytecodeBlock target)
    {
        branch.Op = Op.Br;
        branch.Type = BytecodeType.Void;
        branch.Operands.Clear();
        branch.Operands.Add(BytecodeOperand.ForBlock(target));
        branch.CaseValues.Clear();
        branch.CaseTargets.Clear();
    }

    // Rewrite after convergence. A wide integer can replace a register definition but
    // cannot be encoded as an immediate input in ASLX.
    private int Rewrite()
    {
        int changed = 0;
        foreach (BytecodeBlock block in _function.Blocks)
        {
            if (_incoming[block.Index] is not { } facts) continue;
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (ip.HasResult && !ip.ResultIsSlot) facts.Remove(new(OperandKind.Register, ip.Result));
                if (Ops.IsTerminator(ip.Op) && Destination(ip, facts) is { } taken)
                {
                    Jump(ip, taken);
                    changed++;
                    continue;
                }
                if (ip.Op == Op.Switch && ip.Type.IsInteger)
                {
                    var range = Value(ip.Operands[0], facts);
                    bool exhaustive = range.Without(CollectionsMarshal.AsSpan(ip.CaseValues)) == null;
                    int kept = 0;
                    for (int i = 0; i < ip.CaseValues.Count; i++)
                    {
                        if (!range.Contains(ip.CaseValues[i])) continue;
                        ip.CaseValues[kept] = ip.CaseValues[i];
                        ip.CaseTargets[kept++] = ip.CaseTargets[i];
                    }
                    // ASLX requires a default. If all values are covered, use the last
                    // surviving arm as fallback and omit its redundant label.
                    if (exhaustive && kept != 0)
                        ip.Operands[1] = BytecodeOperand.ForBlock(ip.CaseTargets[--kept]);
                    int removed = ip.CaseValues.Count - kept;
                    if (removed != 0)
                    {
                        ip.CaseValues.RemoveRange(kept, removed);
                        ip.CaseTargets.RemoveRange(kept, removed);
                        if (kept == 0) Jump(ip, ip.Operands[1].Block!);
                        changed += removed;
                    }
                }

                if (ip.HasResult && !ip.ResultIsSlot && _registers.TryGetValue(ip.Result, out var fact)
                    && fact.Exact && ip.Op is not (Op.ConstInt or Op.ConstBool or Op.ConstFloat))
                {
                    var value = fact.Constant;
                    if (Ops.IsComparison(ip.Op)) ip.Type = BytecodeType.Bool;
                    ip.Op = value.Kind == OperandKind.ImmediateReal ? Op.ConstFloat : Op.ConstInt;
                    ip.IntConstant = value.Constant;
                    ip.FloatConstant = value.Kind == OperandKind.ImmediateReal ? value.RealValue : 0;
                    ip.SecondType = BytecodeType.Void;
                    ip.Operands.Clear();
                    ip.Unwind = null;
                    changed++;
                    continue;
                }
                if (facts.Count != 0)
                    for (int i = 0; i < ip.Operands.Count; i++)
                    {
                        var operand = ip.Operands[i];
                        if (!facts.TryGetValue(new(operand.Kind, operand.Index), out var known) || !known.Exact) continue;
                        var value = known.Constant;
                        if (value.Kind == OperandKind.Immediate && value.Constant is < int.MinValue or > int.MaxValue) continue;
                        ip.Operands[i] = value;
                        changed++;
                    }
                Write(ip, facts);
            }
        }
        return changed;
    }

    internal static bool Evaluate(BytecodeInstruction ip, BytecodeOperand left, BytecodeOperand right, out BytecodeOperand value)
    {
        value = default;
        if (!ip.Type.IsNumeric) return false;
        bool real = left.Kind == OperandKind.ImmediateReal;
        if (ip.Op == Op.Conv)
        {
            if (!ip.SecondType.IsNumeric || real != ip.SecondType.IsFloat) return false;
            // Boolean casts from real values are not an arithmetic conversion emitted by the
            // language. Leave that backend-specific combination untouched.
            if (real && ip.Type.Kind == BytecodeTypeKind.I1) return false;
            if (ip.Type.IsFloat)
            {
                // int -> float is one conversion; int -> double -> float can double-round.
                double converted = real ? left.RealValue : ip.Type.Kind == BytecodeTypeKind.F32 ? (float)left.Constant : (double)left.Constant;
                value = Real(converted, ip.Type);
            }
            else
            {
                long converted = real ? IntegerConversion.FromReal(left.RealValue) : left.Constant;
                if (real && ip.DeclaredType?.Kind == TypeKind.Char) converted = unchecked((ushort)converted);
                else if (!real && ip.Type.Kind == BytecodeTypeKind.I1) converted = converted != 0 ? 1 : 0;
                value = Integer(converted, ip.Type);
            }
            return true;
        }

        bool unary = ip.Op is Op.Neg or Op.NegReal or Op.Not;
        if (real != ip.Type.IsFloat || !unary && right.Kind != left.Kind) return false;
        if (real)
        {
            double a = left.RealValue, b = right.RealValue;
            double answer;
            switch (ip.Op)
            {
                case Op.Add: case Op.AddReal: answer = a + b; break;
                case Op.Sub: case Op.SubReal: answer = a - b; break;
                case Op.Mul: case Op.MulReal: answer = a * b; break;
                case Op.Div: case Op.DivReal: answer = a / b; break;
                case Op.Rem: case Op.RemReal: answer = a % b; break;
                case Op.Neg: case Op.NegReal: answer = -a; break;
                case Op.CmpEq: case Op.CmpEqReal: value = Boolean(a == b); return true;
                case Op.CmpNe: case Op.CmpNeReal: value = Boolean(a != b); return true;
                case Op.CmpLt: case Op.CmpLtReal: value = Boolean(a < b); return true;
                case Op.CmpLe: case Op.CmpLeReal: value = Boolean(a <= b); return true;
                case Op.CmpGt: case Op.CmpGtReal: value = Boolean(a > b); return true;
                case Op.CmpGe: case Op.CmpGeReal: value = Boolean(a >= b); return true;
                default: return false;
            }
            value = Real(answer, ip.Type);
            return true;
        }

        long x = left.Constant, y = right.Constant, result;
        bool int32 = ip.Type.Kind != BytecodeTypeKind.I64;
        unchecked
        {
            switch (ip.Op)
            {
                case Op.Add: result = x + y; break;
                case Op.Sub: result = x - y; break;
                case Op.Mul: result = x * y; break;
                case Op.Div when y != 0: result = x == long.MinValue && y == -1 ? long.MinValue : x / y; break;
                case Op.Rem when y != 0: result = x == long.MinValue && y == -1 ? 0 : x % y; break;
                case Op.Neg: result = -x; break;
                case Op.Not: result = ip.Type.Kind == BytecodeTypeKind.I1 ? x == 0 ? 1 : 0 : ~x; break;
                case Op.And: result = x & y; break;
                case Op.Or: result = x | y; break;
                case Op.Xor: result = x ^ y; break;
                case Op.Shl: result = int32 ? (int)x << (int)y : x << (int)y; break;
                case Op.Shr: result = int32 ? (int)x >> (int)y : x >> (int)y; break;
                case Op.Ushr: result = int32 ? (int)x >>> (int)y : x >>> (int)y; break;
                case Op.CmpEq: value = Boolean(x == y); return true;
                case Op.CmpNe: value = Boolean(x != y); return true;
                case Op.CmpLt: value = Boolean(x < y); return true;
                case Op.CmpLe: value = Boolean(x <= y); return true;
                case Op.CmpGt: value = Boolean(x > y); return true;
                case Op.CmpGe: value = Boolean(x >= y); return true;
                default: return false;
            }
        }
        value = Integer(result, ip.Type);
        return true;
    }

    private static BytecodeOperand Integer(long value, BytecodeType type) => BytecodeOperand.Immediate(type.Kind switch
    {
        BytecodeTypeKind.I8 => unchecked((byte)value),
        BytecodeTypeKind.I32 => unchecked((int)value),
        _ => value,
    });
    private static BytecodeOperand Real(double value, BytecodeType type)
        => BytecodeOperand.ImmediateReal(type.Kind == BytecodeTypeKind.F32 ? (float)value : value);
    private static BytecodeOperand Boolean(bool value) => BytecodeOperand.Immediate(value ? 1 : 0);
}
