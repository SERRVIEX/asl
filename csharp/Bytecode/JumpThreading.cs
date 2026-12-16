#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

/// <summary>Redirects individual incoming edges around a test whose answer is known on that edge.</summary>
internal sealed class JumpThreading
{
    private const int Excluded = -1;
    private const int Shared = -2;

    private readonly List<BytecodeType> _parameters;
    private readonly Dictionary<int, int> _locals;
    private readonly int[] _owners;
    private readonly Dictionary<(OperandKind Kind, int Index), BytecodeOperand> _values = [];
    private long _budget;

    private JumpThreading(BytecodeFunction function, long budget)
    {
        _parameters = function.ParameterTypes;
        _locals = NumericLocals.Find(function);
        _owners = ReferenceFacts.LocalRegisters(function);
        _budget = budget;
    }

    public static int Run(BytecodeFunction function)
    {
        if (function.Blocks.Count < 4) return 0;

        // Only consider forward joins. A back edge may carry both a changing
        // induction variable and the runtime's cancellation check.
        var incoming = new int[function.Blocks.Count];
        long budget = 0;
        foreach (var block in function.Blocks)
        {
            foreach (var ip in block.Instructions)
            {
                budget += 4L + ip.Operands.Count + ip.CaseTargets.Count;
                if (ip.Unwind is { } handler) incoming[handler.Index] = Excluded;
                foreach (var arg in ip.Operands)
                    if (arg.Block is { } target) Note(incoming, block, target);
                foreach (var target in ip.CaseTargets) Note(incoming, block, target);
            }
        }

        bool needed = false;
        foreach (var block in function.Blocks)
        {
            if (incoming[block.Index] != Shared) continue;
            var code = block.Instructions;
            if (code.Count == 0 || !ForwardTest(code[^1], block.Index)) incoming[block.Index] = 0;
            else needed = true;
        }
        if (!needed) return 0;

        // Record decisions against the original graph. No code is copied, and
        // an unproved edge continues to use the original join.
        var analysis = new JumpThreading(function, budget);
        var changes = new List<(BytecodeInstruction Branch, int Index, BytecodeBlock To)>();
        foreach (var source in function.Blocks)
        {
            var code = source.Instructions;
            if (analysis._budget <= 0) break;
            if (code.Count == 0) continue;
            var branch = code[^1];
            if (branch.Unwind != null || !Branch(branch.Op)) continue;
            int parent = incoming[source.Index] - 1;
            var prior = parent >= 0 ? function.Blocks[parent].Instructions : null;
            for (int i = 0; i < branch.Operands.Count + branch.CaseTargets.Count; i++)
            {
                int label = i - branch.Operands.Count;
                var join = label < 0 ? branch.Operands[i].Block : branch.CaseTargets[label];
                if (join == null || incoming[join.Index] != Shared) continue;
                if (analysis.Destination(prior, source, i, join) is { } to) changes.Add((branch, i, to));
                if (analysis._budget <= 0) break;
            }
        }
        if (changes.Count == 0) return 0;
        foreach (var (branch, index, to) in changes)
        {
            if (index < branch.Operands.Count) branch.Operands[index] = BytecodeOperand.ForBlock(to);
            else branch.CaseTargets[index - branch.Operands.Count] = to;
        }
        return changes.Count + Optimise.MergeBlocks(function);
    }

    private static void Note(int[] incoming, BytecodeBlock from, BytecodeBlock to)
    {
        // Positive entries name a unique predecessor, offset by one so zero means unseen.
        ref int entry = ref incoming[to.Index];
        if (to.Index <= from.Index) entry = Excluded;
        else if (entry != Excluded) entry = entry == 0 ? from.Index + 1 : Shared;
    }

    private static bool Branch(Op op)
        => op is >= Op.Br and <= Op.Switch or >= Op.BrEqReal and <= Op.BrGeReal;

    private static bool ForwardTest(BytecodeInstruction branch, int index)
    {
        if (!Branch(branch.Op) || branch.Op == Op.Br || branch.Unwind != null) return false;
        foreach (var arg in branch.Operands)
            if (arg.Block is { } target && target.Index <= index) return false;
        foreach (var target in branch.CaseTargets)
            if (target.Index <= index) return false;
        return true;
    }

    private BytecodeBlock? Destination(List<BytecodeInstruction>? prior, BytecodeBlock source, int edge, BytecodeBlock join)
    {
        var code = join.Instructions;
        var test = code[^1];
        // Cap repeated work when many switch labels enter the same large block.
        _budget -= (long)(prior?.Count ?? 0) + source.Instructions.Count + code.Count + test.CaseValues.Count;
        if (_budget < 0) return null;
        _values.Clear();
        // A nested if can reach the join through either the outer or the inner
        // condition. Retain the outer predicate only on a single-entry path.
        if (prior is { Count: > 0 } && prior[^1] is { Op: Op.BrIf or Op.BrEq or Op.BrNe, Unwind: null } branch)
            Seed(prior, branch.Operands.Count - (branch.Operands[^2].Block == source ? 2 : 1), stores: false);
        Seed(source.Instructions, edge, stores: true);

        // Skipping the join must skip only private, fully evaluable definitions.
        // In particular a store, an escaping register or a possible fault stays.
        for (int i = 0; i < code.Count - 1; i++)
        {
            var ip = code[i];
            if (!ip.HasResult || ip.ResultIsSlot || ip.Unwind != null
                || ip.Result >= _owners.Length || _owners[ip.Result] != join.Index + 1) return null;
            var result = Evaluate(ip);
            if (result.IsNone) return null;
            _values[(OperandKind.Register, ip.Result)] = result;
        }

        var first = Read(test.Operands[0]);
        if (first.IsNone) return null;
        if (test.Op is Op.BrIf or Op.Switch) return ConstantValues.Select(test, first);
        var compare = new BytecodeInstruction { Op = ConstantValues.Comparison(test.Op), Type = test.Type };
        return ConstantValues.Evaluate(compare, first, Read(test.Operands[1]), out var answer)
            ? test.Operands[answer.Constant != 0 ? 2 : 3].Block : null;
    }

    // The predecessor still runs. Record its last store to each unaliased
    // numeric slot, including a comparison saved by && or || before branching.
    private void Seed(List<BytecodeInstruction> source, int edge, bool stores)
    {
        var branch = source[^1];
        if (branch.Op == Op.BrIf && branch.Operands[0] is { Kind: OperandKind.Parameter } flag
            && flag.Index < _parameters.Count && _parameters[flag.Index] == BytecodeType.Bool)
            _values[(flag.Kind, flag.Index)] = BytecodeOperand.Immediate(edge == 1 ? 1 : 0);
        else if (branch.Op is Op.BrEq or Op.BrNe) Equality(branch, edge == 2);
        else if (branch.Op == Op.Switch && branch.Type.IsInteger && edge >= branch.Operands.Count)
        {
            var key = branch.Operands[0];
            if (key.Kind is OperandKind.Parameter or OperandKind.Register)
                _values[(key.Kind, key.Index)] = BytecodeOperand.Immediate(branch.CaseValues[edge - branch.Operands.Count]);
        }

        for (int i = 0; i < source.Count - 1; i++)
        {
            var ip = source[i];
            if (ip.HasResult && ip.ResultIsSlot)
                _values.Remove((OperandKind.Slot, ip.Result));
            else if (stores && ip.Op == Op.Store && ip.Operands is [var input, { Kind: OperandKind.Register } address]
                && _locals.TryGetValue(address.Index, out int slot))
            {
                var stored = Read(input);
                if (ConstantValues.Fits(stored, ip.Type)) _values[(OperandKind.Slot, slot)] = stored;
                else _values.Remove((OperandKind.Slot, slot));
            }
            else if (ip.HasResult && ip.Op == Op.ConstInt)
                _values[(OperandKind.Register, ip.Result)] = BytecodeOperand.Immediate(ip.IntConstant);
            else if (ip.HasResult && branch.Op == Op.BrIf && branch.Operands[0].Kind == OperandKind.Register
                && branch.Operands[0].Index == ip.Result && Ops.IsComparison(ip.Op))
            {
                _values[(OperandKind.Register, ip.Result)] = BytecodeOperand.Immediate(edge == 1 ? 1 : 0);
                Equality(ip, edge == 1);
            }
        }
    }

    // Only immutable values survive the intervening instructions. Real equality
    // cannot substitute an exact value because the signs of zero compare equal.
    private void Equality(BytecodeInstruction test, bool yes)
    {
        if (!test.Type.IsInteger || !(yes ? test.Op is Op.CmpEq or Op.BrEq : test.Op is Op.CmpNe or Op.BrNe)) return;
        var left = test.Operands[0];
        var right = test.Operands[1];
        if (left.Kind == OperandKind.Immediate) (left, right) = (right, left);
        if (left.Kind is OperandKind.Parameter or OperandKind.Register && right.Kind == OperandKind.Immediate)
            _values[(left.Kind, left.Index)] = right;
    }

    private BytecodeOperand Read(BytecodeOperand operand)
        => operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal
            ? operand : _values.GetValueOrDefault((operand.Kind, operand.Index));

    private BytecodeOperand Evaluate(BytecodeInstruction ip)
    {
        if (ip.Op is Op.ConstInt or Op.ConstBool) return BytecodeOperand.Immediate(ip.IntConstant);
        if (ip.Op == Op.Load && ip.Operands is [{ Kind: OperandKind.Register } address]
            && _locals.TryGetValue(address.Index, out int slot)) return _values.GetValueOrDefault((OperandKind.Slot, slot));
        if (ip.Operands.Count is < 1 or > 2 || !ip.Type.IsNumeric) return default;
        var first = Read(ip.Operands[0]);
        if (first.IsNone) return default;
        var second = ip.Operands.Count == 2 ? Read(ip.Operands[1]) : default;
        return ConstantValues.Evaluate(ip, first, second, out var answer) ? answer : default;
    }
}
