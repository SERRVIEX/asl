#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>
/// Combines single-use string expressions before frame allocation, so a numeric temporary
/// stays live until the join that formats it. Portable bytecode and shared blocks stay intact.
/// </summary>
internal sealed class ForgeStringJoins
{
    // One bit per operand. Longer expressions use several bounded joins.
    private const int MaxPieces = 32;

    private readonly Dictionary<BytecodeBlock, BytecodeInstruction[]> _blocks = [];
    private readonly Dictionary<BytecodeInstruction, uint> _integers = [];

    internal ForgeStringJoins(BytecodeFunction function)
    {
        var reads = new int[function.RegisterCount];
        foreach (BytecodeBlock block in function.Blocks)
        {
            foreach (BytecodeInstruction ip in block.Code)
            {
                foreach (BytecodeOperand operand in ip.Args)
                {
                    if (operand.Kind == OperandKind.Register) reads[operand.Index]++;
                }
            }
        }

        var sources = new Dictionary<int, int>();
        foreach (BytecodeBlock block in function.Blocks)
        {
            BytecodeInstruction[] code = block.Code;
            BytecodeInstruction?[]? edited = null;
            int start = 0;
            for (int i = 0; i < code.Length; i++)
            {
                BytecodeInstruction ip = code[i];
                if (i + 1 < code.Length && CanDelayThrough(ip))
                {
                    if (ip.Op is (Op.StringConcat or Op.StringOf) && reads[ip.Result] == 1)
                    {
                        sources.Add(ip.Result, i);
                    }
                    continue;
                }

                // The final operation may itself store into a local, including an input of the join.
                if (sources.Count != 0)
                {
                    for (int at = i; at > start; at--)
                    {
                        if (code[at] is not { Op: Op.StringConcat, Unwind: null, Args.Length: 2 }) continue;
                        if (edited != null && edited[at] == null) continue;
                        Fold(code, at, sources, ref edited);
                    }
                    sources.Clear();
                }
                start = i + 1;
            }
            if (edited != null) _blocks.Add(block, Array.FindAll(edited, ip => ip != null)!);
        }
    }

    internal BytecodeInstruction[] CodeOf(BytecodeBlock block) => _blocks.GetValueOrDefault(block, block.Code);

    internal bool TryGetIntegers(BytecodeInstruction ip, out uint mask) => _integers.TryGetValue(ip, out mask);

    // Slot reads can move past register-only arithmetic, but never across writes, calls,
    // user-defined conversions or exception edges. Enum and char formatting stay explicit.
    private static bool CanDelayThrough(BytecodeInstruction ip)
        => ip.HasResult && !ip.ResultIsSlot && ip.Unwind == null && ip.Op switch
        {
            Op.ConstInt or Op.ConstBool or Op.ConstFloat or Op.ConstString or Op.ConstNull
                or Op.Add or Op.Sub or Op.Mul or Op.Neg or Op.And or Op.Or or Op.Xor
                or Op.Not or Op.Shl or Op.Shr or Op.Ushr => true,
            Op.Div or Op.Rem => ip.Args is [_, { Kind: OperandKind.Immediate, Constant: > 0 }],
            Op.StringConcat => ip.Args.Length == 2,
            Op.StringOf => ip.Args.Length == 1 && (ip.Type.Kind, ip.DeclaredType?.Kind) is
                (BytecodeTypeKind.I8, TypeKind.Byte) or (BytecodeTypeKind.I32, TypeKind.Int)
                or (BytecodeTypeKind.I64, TypeKind.Long),
            _ => false,
        };

    private void Fold(BytecodeInstruction[] code, int at, Dictionary<int, int> sources,
        ref BytecodeInstruction?[]? edited)
    {
        BytecodeInstruction result = code[at];
        if (!CanExpand(result.Args[0]) && !CanExpand(result.Args[1])) return;

        var join = new BytecodeInstruction
        {
            Op = Op.StringConcat,
            Type = result.Type,
            Result = result.Result,
            ResultIsSlot = result.ResultIsSlot,
            ResultSlotWidth = result.ResultSlotWidth,
            ResultSlotIsFloat = result.ResultSlotIsFloat,
            Span = result.Span,
        };
        var output = edited ??= (BytecodeInstruction?[])code.Clone();
        uint integers = 0;
        int remaining = MaxPieces - 2;
        Append(result.Args[0]);
        Append(result.Args[1]);
        join.Freeze();
        output[at] = join;
        _integers.Add(join, integers);

        bool CanExpand(BytecodeOperand value) =>
            value.Kind == OperandKind.Register && sources.ContainsKey(value.Index);

        void Append(BytecodeOperand value)
        {
            if (value.Kind == OperandKind.Register && sources.TryGetValue(value.Index, out int index))
            {
                BytecodeInstruction source = code[index];
                if (source.Op == Op.StringOf)
                {
                    output[index] = null;
                    integers |= 1u << join.Operands.Count;
                    join.Operands.Add(source.Args[0]);
                    return;
                }
                if (remaining > 0)
                {
                    remaining--;
                    output[index] = null;
                    Append(source.Args[0]);
                    Append(source.Args[1]);
                    return;
                }
            }
            join.Operands.Add(value);
        }
    }
}
