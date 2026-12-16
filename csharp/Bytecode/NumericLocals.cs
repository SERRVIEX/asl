#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Bytecode;

/// <summary>Maps a local's address register to its slot when all accesses are visible and scalar.</summary>
internal static class NumericLocals
{
    public static Dictionary<int, int> Find(BytecodeFunction function) => Find(function, references: false);

    // Reference analysis shares the escape checks. Its slots must stay out of numeric DSE and LICM.
    public static Dictionary<int, int> FindReferences(BytecodeFunction function) => Find(function, references: true);

    private static Dictionary<int, int> Find(BytecodeFunction function, bool references)
    {
        var slots = new Dictionary<int, int>();
        if (function.Blocks.Count == 0) return slots;

        var locals = new Dictionary<int, (int Address, BytecodeType Type)>();
        int slot = 0;
        foreach (BytecodeInstruction ip in function.Blocks[0].Instructions)
        {
            if (ip.Op != Op.Alloca) break;
            if (ip.HasResult && ip.IntConstant <= 1 && (references ? ip.Type.IsManagedPointer : ip.Type.IsNumeric))
            {
                slots.Add(ip.Result, slot);
                locals.Add(slot, (ip.Result, ip.Type));
            }
            slot += (int)Math.Max(ip.IntConstant, 1);
        }
        if (slots.Count == 0) return slots;

        // A pass may be revisiting code after slot promotion. Validate both the original
        // address uses and the reads and writes folded directly into other instructions.
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (ip.HasResult && ip.ResultIsSlot && locals.TryGetValue(ip.Result, out var target))
                {
                    BytecodeType result = Ops.IsComparison(ip.Op) ? BytecodeType.Bool : ip.Type;
                    if (target.Type != result || target.Type.Width != (ip.ResultSlotWidth == 0 ? 8 : ip.ResultSlotWidth)
                        || target.Type.IsFloat != ip.ResultSlotIsFloat)
                        slots.Remove(target.Address);
                }

                for (int i = 0; i < ip.Operands.Count; i++)
                {
                    BytecodeOperand input = ip.Operands[i];
                    if (input.Kind == OperandKind.Slot && locals.TryGetValue(input.Index, out var source))
                    {
                        if (source.Type.Width != input.Width || source.Type.IsFloat != input.IsFloat)
                            slots.Remove(source.Address);
                    }
                    else if (input.Kind == OperandKind.Register && slots.TryGetValue(input.Index, out int index))
                    {
                        // Ref arguments and escaped addresses can leave readers outside this function.
                        if (ip.Type == locals[index].Type && (ip.Op == Op.Load && i == 0 && ip.Operands.Count == 1
                            || ip.Op == Op.Store && i == 1 && ip.Operands.Count == 2)) continue;
                        slots.Remove(input.Index);
                    }
                }
            }
        return slots;
    }
}
