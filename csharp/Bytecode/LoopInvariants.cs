#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

/// <summary>Moves nontrapping scalar calculations out of natural loops with a plain preheader.</summary>
internal static class LoopInvariants
{
    private sealed class Local(BytecodeType type)
    {
        public readonly BytecodeType Type = type;
        public readonly List<BytecodeBlock> Writes = [];
    }

    public static int Run(BytecodeFunction function)
    {
        if (function.Blocks.Count < 2 || function.Blocks.Any(block => block.Instructions.Any(ip =>
            ip.Unwind is not null || ip.Op is Op.Invoke or Op.LandingPad or Op.ThrowTo or Op.Resume))) return 0;

        var flow = new CommonExpressions.Dominance(function);
        var predecessors = function.Blocks.ToDictionary(block => block, _ => new HashSet<BytecodeBlock>());
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                foreach (BytecodeOperand operand in ip.Operands)
                    if (operand.Block is { } target) predecessors[target].Add(block);
                foreach (BytecodeBlock target in ip.CaseTargets) predecessors[target].Add(block);
            }

        // All backedges to a header belong to one loop: hoisting above just one latch is unsound.
        var loops = new Dictionary<BytecodeBlock, HashSet<BytecodeBlock>>();
        foreach (BytecodeBlock header in function.Blocks)
            foreach (BytecodeBlock tail in predecessors[header])
            {
                if (!flow.Dominates(header, tail)) continue;
                if (!loops.TryGetValue(header, out var loop)) loops.Add(header, loop = [header]);
                var pending = new Stack<BytecodeBlock>();
                pending.Push(tail);
                while (pending.TryPop(out BytecodeBlock? block))
                {
                    if (!loop.Add(block)) continue;
                    foreach (BytecodeBlock before in predecessors[block]) pending.Push(before);
                }
            }

        if (loops.Count == 0) return 0;
        Dictionary<int, Local> locals = CollectWrites(function);
        var stableSlots = new Dictionary<int, BytecodeType>();
        int changed = 0;
        foreach (var pair in loops.OrderBy(pair => pair.Value.Count))
        {
            BytecodeBlock header = pair.Key;
            HashSet<BytecodeBlock> loop = pair.Value;
            BytecodeBlock[] entries = predecessors[header].Where(block => !loop.Contains(block)).ToArray();
            if (entries.Length != 1) continue;
            BytecodeBlock preheader = entries[0];
            if (preheader.Instructions.Count == 0 || preheader.Instructions[^1].Op != Op.Br
                || preheader.Instructions[^1].Operands[0].Block != header) continue;
            if (loop.Any(block => block.Instructions.Any(ip => Ops.MayCall(ip.Op)))) continue;

            // An outer counter can be constant for the inner loop. Its value must already exist
            // on every path to the preheader, even when the inner body never executes.
            stableSlots.Clear();
            foreach ((int slot, Local local) in locals)
                if (!local.Writes.Any(loop.Contains) && local.Writes.Any(block => flow.Dominates(block, preheader)))
                    stableSlots.Add(slot, local.Type);

            var definitions = new Dictionary<int, CommonExpressions.Location>();
            foreach (BytecodeBlock block in function.Blocks)
                for (int i = 0; i < block.Instructions.Count; i++)
                    if (block.Instructions[i] is { HasResult: true, ResultIsSlot: false } ip)
                        definitions[ip.Result] = new(block, i, ip);
            var moved = new HashSet<int>();
            var beforeBranch = new CommonExpressions.Location(preheader, preheader.Instructions.Count - 1, preheader.Instructions[^1]);
            bool Stable(BytecodeOperand operand) => operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal or OperandKind.Parameter
                || operand.Kind == OperandKind.Slot && stableSlots.TryGetValue(operand.Index, out BytecodeType type)
                    && operand.Width == type.Width && operand.IsFloat == type.IsFloat
                || operand.Kind == OperandKind.Register && (moved.Contains(operand.Index)
                    || definitions.TryGetValue(operand.Index, out var definition) && !loop.Contains(definition.Block)
                        && definition.Instruction.Op != Op.Alloca && flow.Before(definition, beforeBranch));

            bool again;
            do
            {
                again = false;
                foreach (BytecodeBlock block in function.Blocks.Where(loop.Contains))
                    for (int i = 0; i < block.Instructions.Count; i++)
                    {
                        BytecodeInstruction ip = block.Instructions[i];
                        if (!ip.HasResult || ip.ResultIsSlot || !CommonExpressions.Pure(ip)
                            || ip.Operands.Count is < 1 or > 2 || !ip.Operands.All(Stable)) continue;
                        block.Instructions.RemoveAt(i--);
                        preheader.Instructions.Insert(preheader.Instructions.Count - 1, ip);
                        moved.Add(ip.Result);
                        changed++;
                        again = true;
                    }
            } while (again);
        }
        return changed;
    }

    // Ignore locals with a promoted write. Only ordinary stores are considered when
    // proving a write dominates the preheader of a possibly empty inner loop.
    private static Dictionary<int, Local> CollectWrites(BytecodeFunction function)
    {
        Dictionary<int, int> slots = NumericLocals.Find(function);
        var locals = new Dictionary<int, Local>();
        if (slots.Count == 0) return locals;
        foreach (BytecodeInstruction ip in function.Blocks[0].Instructions)
        {
            if (ip.Op != Op.Alloca) break;
            if (slots.TryGetValue(ip.Result, out int slot)) locals.Add(slot, new Local(ip.Type));
        }

        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (ip.HasResult && ip.ResultIsSlot) locals.Remove(ip.Result);
                if (ip.Op == Op.Store && ip.Operands.Count == 2 && ip.Operands[1] is { Kind: OperandKind.Register } to
                    && slots.TryGetValue(to.Index, out int slot) && locals.TryGetValue(slot, out Local? local))
                    local.Writes.Add(block);
            }
        return locals;
    }
}
