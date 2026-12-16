#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

/// <summary>Eliminates dead scalar computations and stores to unaliased numeric locals.</summary>
internal static class DeadCode
{
    public static int Run(BytecodeFunction function)
    {
        int count = function.Blocks.Count;
        if (count == 0) return 0;

        // Use an alloca's register number for the value held in its slot. After the alias
        // check, that register cannot be used as an address except by a direct load or store.
        Dictionary<int, int> slots = NumericLocals.Find(function);
        var addresses = new Dictionary<int, int>(slots.Count);
        foreach ((int address, int slot) in slots) addresses.Add(slot, address);

        var before = new HashSet<int>[count];
        var predecessors = new List<int>?[count];
        var pending = new Stack<int>(count);
        var queued = new bool[count];
        var dead = new bool[count][];
        long budget = 0;
        for (int b = 0; b < count; b++)
        {
            List<BytecodeInstruction> code = function.Blocks[b].Instructions;
            before[b] = [];
            pending.Push(b);
            queued[b] = true;
            dead[b] = new bool[code.Count];
            budget += 64L * code.Count;
            foreach (BytecodeInstruction ip in code)
            {
                foreach (BytecodeOperand input in ip.Operands)
                    if (input.Block is { } target) (predecessors[target.Index] ??= []).Add(b);
                foreach (BytecodeBlock target in ip.CaseTargets) (predecessors[target.Index] ??= []).Add(b);
                if (ip.Unwind is { } handler) (predecessors[handler.Index] ??= []).Add(b);
            }
        }

        // Propagate only the inputs of instructions that survive. This also removes chains
        // of assignments whose final value is unused, even when they cross a back edge.
        var live = new HashSet<int>();
        void Include(BytecodeBlock target)
        {
            HashSet<int> needed = before[target.Index];
            budget -= needed.Count;
            live.UnionWith(needed);
        }

        while (pending.TryPop(out int b))
        {
            queued[b] = false;
            live.Clear();
            List<BytecodeInstruction> code = function.Blocks[b].Instructions;
            for (int i = code.Count - 1; i >= 0; i--)
            {
                BytecodeInstruction ip = code[i];
                // Bound analysis of dense control flow. No edits have been made yet.
                if (--budget < 0) return 0;
                dead[b][i] = Discard(ip, live, slots, addresses);
                if (dead[b][i]) continue;

                foreach (BytecodeOperand input in ip.Operands)
                {
                    if (input.Kind == OperandKind.Register)
                    {
                        // The destination of a store defines the local without reading it.
                        if (ip.Op != Op.Store || !slots.ContainsKey(input.Index)) live.Add(input.Index);
                    }
                    else if (input.Kind == OperandKind.Slot && addresses.TryGetValue(input.Index, out int address))
                        live.Add(address);
                    else if (input.Block is { } target) Include(target);
                }
                foreach (BytecodeBlock target in ip.CaseTargets) Include(target);
                // On a fault, the handler still sees the value from before this write.
                if (ip.Unwind is { } handler) Include(handler);
            }

            // Live-in sets grow monotonically. A changed one can only affect its predecessors.
            if (before[b].Count == live.Count) continue;
            (before[b], live) = (live, before[b]);
            if (predecessors[b] is not { } incoming) continue;
            foreach (int source in incoming)
            {
                if (queued[source]) continue;
                pending.Push(source);
                queued[source] = true;
            }
        }

        int changed = 0;
        for (int b = 0; b < count; b++)
        {
            int i = 0;
            changed += function.Blocks[b].Instructions.RemoveAll(_ => dead[b][i++]);
        }
        return changed + RemoveEmptySlots(function, slots);
    }

    // A removed store may leave only the declaration. Keep all address registers stable
    // and remap direct slot operands together. Multiword layouts are left intact.
    private static int RemoveEmptySlots(BytecodeFunction function, Dictionary<int, int> slots)
    {
        if (slots.Count == 0) return 0;
        var entry = function.Blocks[0].Instructions;
        int count = 0;
        foreach (var ip in entry)
        {
            if (ip.Op != Op.Alloca) break;
            if (ip.IntConstant > 1) return 0;
            count++;
        }

        var map = new int[count];
        foreach (int index in slots.Values) map[index] = -1;
        foreach (var block in function.Blocks)
            foreach (var ip in block.Instructions)
            {
                if (ip.HasResult && ip.ResultIsSlot) map[ip.Result] = 0;
                foreach (var input in ip.Operands)
                {
                    if (input.Kind == OperandKind.Slot) map[input.Index] = 0;
                    else if (input.Kind == OperandKind.Register && slots.TryGetValue(input.Index, out int index)) map[index] = 0;
                }
            }

        int kept = 0;
        for (int i = 0; i < count; i++)
            if (map[i] >= 0) map[i] = kept++;
        if (kept == count) return 0;

        int at = 0;
        entry.RemoveAll(_ => at < count && map[at++] < 0);
        foreach (var block in function.Blocks)
            foreach (var ip in block.Instructions)
            {
                if (ip.HasResult && ip.ResultIsSlot) ip.Result = map[ip.Result];
                for (int i = 0; i < ip.Operands.Count; i++)
                    if (ip.Operands[i] is { Kind: OperandKind.Slot } input)
                        ip.Operands[i] = BytecodeOperand.Slot(map[input.Index], input.Width, input.IsFloat);
            }
        function.InvalidateSlotLimit();
        return count - kept;
    }

    // Kill the definition even when the instruction itself must run. Only an explicit
    // whitelist may disappear. Unused calls, checked loads and divisions can still fault.
    private static bool Discard(BytecodeInstruction ip, HashSet<int> live,
        Dictionary<int, int> slots, Dictionary<int, int> addresses)
    {
        if (ip.Op == Op.Store && ip.Operands.Count == 2
            && ip.Operands[1] is { Kind: OperandKind.Register } to && slots.ContainsKey(to.Index))
            return !live.Remove(to.Index) && ip.Unwind is null;

        if (!ip.HasResult) return false;
        int result = ip.Result;
        if (ip.ResultIsSlot && !addresses.TryGetValue(ip.Result, out result)) return false;
        if (live.Remove(result) || ip.Unwind is not null) return false;

        return ip.Op is Op.ConstInt or Op.ConstFloat or Op.ConstBool or Op.ConstNull
            || CommonExpressions.Pure(ip)
            || ip.Op is Op.Div or Op.Rem && ip.Type.IsInteger
                && ip.Operands is [_, { Kind: OperandKind.Immediate, Constant: not 0 }]
            || ip.Op == Op.Load && ip.Operands.Count == 1
                && ip.Operands[0] is { Kind: OperandKind.Register } from && slots.ContainsKey(from.Index);
    }
}
