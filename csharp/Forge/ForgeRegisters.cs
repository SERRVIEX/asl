#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Bytecode;

/// <summary>Each register's word after the registers' start (-1 for one with no word), how many words they take, and
/// which of those only ever hold a float.</summary>
internal readonly record struct ForgeRegisterWords(int[] Words, int Count, int FloatsAt, int Floats);

/// <summary>Shares frame words between numeric temporaries with disjoint lifetimes.</summary>
/// <remarks>
/// References and addresses retain their own words: an interior address can keep using an object
/// after the last explicit read of its reference, and the collector's root map is per function.
/// Values used outside their defining block also retain their words, including exception edges.
/// The remaining temporaries are dead at every block exit, so all blocks can share the same scratch
/// words without changing the portable bytecode's single-definition register numbers.
/// Whole numbers, floats and doubles each have words of their own: code compiled ahead of time keeps a word
/// that only ever holds a float as one.
/// </remarks>
internal static class ForgeRegisters
{
    internal static ForgeRegisterWords Allocate(BytecodeFunction function, IReadOnlyDictionary<int, BytecodeType> types,
        ForgeStringJoins? joins = null)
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

        Pool whole = new(), floats = new(), doubles = new();
        Pool[] pools = [whole, floats, doubles];
        foreach (BytecodeBlock block in function.Blocks)
        {
            foreach (Pool pool in pools) pool.Clear();
            BytecodeInstruction[] code = CodeOf(block, joins);
            for (int at = 0; at < code.Length; at++)
            {
                BytecodeInstruction ip = code[at];
                if (ip.HasResult && !ip.ResultIsSlot && reusable[ip.Result]) result[ip.Result] = PoolOf(ip.Result).Take(at, ends[ip.Result]);
            }
        }

        // The pools one after another, behind the registers with words of their own
        int words = reserved;
        foreach (Pool pool in pools)
        {
            pool.Start = words;
            words += pool.Size;
        }

        for (int register = 0; register < count; register++)
        {
            if (reusable[register]) result[register] += PoolOf(register).Start;
        }

        return new ForgeRegisterWords(result, words, floats.Start, floats.Size);

        Pool PoolOf(int register) => types[register].Kind switch
        {
            BytecodeTypeKind.F32 => floats,
            BytecodeTypeKind.F64 => doubles,
            _ => whole,
        };
    }

    /// <summary>The words temporaries of one kind share, over every block.</summary>
    private sealed class Pool
    {
        private readonly PriorityQueue<int, int> _active = new();
        private readonly Stack<int> _free = new();
        private int _used;

        internal int Start { get; set; }

        internal int Size { get; private set; }

        internal void Clear()
        {
            _active.Clear();
            _free.Clear();
            _used = 0;
        }

        /// <summary>A word for a value made at one instruction and last read at another.</summary>
        internal int Take(int at, int end)
        {
            // Keep inputs distinct from outputs at the same instruction: some lowered operations
            // emit more than one handler and still need an argument after writing their result.
            while (_active.TryPeek(out int word, out int last) && last < at)
            {
                _active.Dequeue();
                _free.Push(word);
            }

            int taken = _free.Count > 0 ? _free.Pop() : _used++;
            Size = Math.Max(Size, _used);
            _active.Enqueue(taken, end);
            return taken;
        }
    }

    private static BytecodeInstruction[] CodeOf(BytecodeBlock block, ForgeStringJoins? joins)
    {
        if (block is { Code.Length: 0, Instructions.Count: > 0 }) block.Freeze();
        return joins?.CodeOf(block) ?? block.Code;
    }
}
