#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Bytecode;

/// <summary>Shares frame words between numeric temporaries with disjoint lifetimes.</summary>
/// <remarks>
/// References and addresses retain their own words: an interior address can keep using an object
/// after the last explicit read of its reference, and the collector's root map is per function.
/// Values used outside their defining block also retain their words, including exception edges.
/// The remaining temporaries are dead at every block exit, so all blocks can share the same scratch
/// words without changing the portable bytecode's single-definition register numbers.
/// </remarks>
internal static class ForgeRegisters
{
    internal static int[] Allocate(BytecodeFunction function, IReadOnlyDictionary<int, BytecodeType> types,
        out int words, ForgeStringJoins? joins = null)
    {
        int count = function.RegisterCount;
        var definitions = new int[count];
        var starts = new int[count];
        var ends = new int[count];
        var reusable = new bool[count];
        var locals = new bool[count];
        var read = new bool[count];
        Array.Fill(definitions, -1);

        for (int b = 0; b < function.Blocks.Count; b++)
        {
            BytecodeInstruction[] code = CodeOf(function.Blocks[b], joins);
            for (int at = 0; at < code.Length; at++)
            {
                BytecodeInstruction ip = code[at];
                if (!ip.HasResult || ip.ResultIsSlot) continue;
                int register = ip.Result;
                definitions[register] = b;
                locals[register] = ip.Op == Op.Alloca;
                starts[register] = ends[register] = at;
                reusable[register] = types.TryGetValue(register, out BytecodeType type) && type.IsNumeric
                    && ip.Op is not (Op.Alloca or Op.FieldAddr or Op.ArrayAddr or Op.StaticAddr);
            }
        }

        for (int b = 0; b < function.Blocks.Count; b++)
        {
            BytecodeInstruction[] code = CodeOf(function.Blocks[b], joins);
            for (int at = 0; at < code.Length; at++)
            {
                foreach (BytecodeOperand operand in code[at].Args)
                {
                    if (operand.Kind != OperandKind.Register) continue;
                    int register = operand.Index;
                    read[register] = true;
                    if (definitions[register] != b || at < starts[register]) reusable[register] = false;
                    else ends[register] = Math.Max(ends[register], at);
                }
            }
        }

        var result = new int[count];
        Array.Fill(result, -1);
        int reserved = 0;
        for (int register = 0; register < count; register++)
        {
            // Optimization keeps stable register numbers while deleting definitions. Those holes
            // have no value to store; reserving them makes a heavily optimized frame needlessly big.
            if (definitions[register] >= 0 && !reusable[register] && (!locals[register] || read[register]))
                result[register] = reserved++;
        }

        int scratch = 0;
        var active = new PriorityQueue<int, int>();
        var free = new Stack<int>();
        for (int b = 0; b < function.Blocks.Count; b++)
        {
            active.Clear();
            free.Clear();
            int used = 0;
            BytecodeInstruction[] code = CodeOf(function.Blocks[b], joins);
            for (int at = 0; at < code.Length; at++)
            {
                BytecodeInstruction ip = code[at];
                if (!ip.HasResult || ip.ResultIsSlot || !reusable[ip.Result]) continue;
                // Keep inputs distinct from outputs at the same instruction: some lowered operations
                // emit more than one handler and still need an argument after writing their result.
                while (active.TryPeek(out int word, out int last) && last < at)
                {
                    active.Dequeue();
                    free.Push(word);
                }

                int assigned = free.Count > 0 ? free.Pop() : used++;
                result[ip.Result] = reserved + assigned;
                active.Enqueue(assigned, ends[ip.Result]);
            }

            scratch = Math.Max(scratch, used);
        }

        words = reserved + scratch;
        return result;
    }

    private static BytecodeInstruction[] CodeOf(BytecodeBlock block, ForgeStringJoins? joins)
    {
        if (block is { Code.Length: 0, Instructions.Count: > 0 }) block.Freeze();
        return joins?.CodeOf(block) ?? block.Code;
    }
}
