#nullable enable
using System;

namespace ASL.Bytecode;

using System.Globalization;
using System.Text;

/// <summary>The bytecode's textual form.</summary>
/// <remarks>
/// Round-tripping it is not a goal; being readable is. A code-generation bug should be visible in a
/// diff, not in a hex dump — which is also why an arithmetic opcode carries its type in the mnemonic:
/// a reader should never have to look at an operand to know what an instruction does.
/// </remarks>
public static class BytecodePrinter
{
    /// <summary>Prints a whole module.</summary>
    /// <param name="module">The module.</param>
    /// <returns>Its text.</returns>
    public static string Print(BytecodeModule module)
    {
        ArgumentNullException.ThrowIfNull(module);

        var text = new StringBuilder();
        text.Append("module ").Append(module.Name).AppendLine();

        foreach (BytecodeFunction function in module.Functions)
        {
            text.AppendLine();
            Print(text, function);
        }

        return text.ToString();
    }

    /// <summary>Prints one function.</summary>
    /// <param name="function">The function.</param>
    /// <returns>Its text.</returns>
    public static string Print(BytecodeFunction function)
    {
        var text = new StringBuilder();
        Print(text, function);
        return text.ToString();
    }

    private static void Print(StringBuilder text, BytecodeFunction function)
    {
        ArgumentNullException.ThrowIfNull(function);

        text.Append("func ").Append(function.Name).Append('(');
        for (int i = 0; i < function.ParameterTypes.Count; i++)
        {
            if (i > 0)
            {
                text.Append(", ");
            }

            text.Append(function.ParameterTypes[i]);
            if (i < function.ParameterNames.Count)
            {
                text.Append(' ').Append(function.ParameterNames[i]);
            }
        }

        text.Append(") -> ").Append(function.ReturnType).AppendLine();

        foreach (BytecodeBlock block in function.Blocks)
        {
            text.Append(block.Name).AppendLine(":");
            foreach (BytecodeInstruction instruction in block.Instructions)
            {
                Print(text, instruction);
            }
        }
    }

    private static void Print(StringBuilder text, BytecodeInstruction instruction)
    {
        text.Append("  ");

        if (instruction.HasResult)
        {
            text.Append(instruction.ResultIsSlot ? '$' : '%')
                .Append(instruction.Result.ToString(CultureInfo.InvariantCulture))
                .Append(" = ");
        }

        text.Append(Mnemonic(instruction));

        switch (instruction.Op)
        {
            case Op.ConstInt:
                text.Append(' ').Append(instruction.IntConstant.ToString(CultureInfo.InvariantCulture));
                break;

            case Op.ConstFloat:
                text.Append(' ').Append(instruction.FloatConstant.ToString("G", CultureInfo.InvariantCulture));
                break;

            case Op.ConstBool:
                text.Append(instruction.IntConstant != 0 ? " true" : " false");
                break;

            case Op.ConstString:
                text.Append(" \"").Append(instruction.TextConstant).Append('"');
                break;

            case Op.ConstNull:
                break;

            case Op.Alloca:
                text.Append(' ').Append(instruction.Type);
                break;

            default:
                PrintOperands(text, instruction);
                break;
        }

        if (instruction.Op == Op.Switch)
        {
            for (int i = 0; i < instruction.CaseValues.Count && i < instruction.CaseTargets.Count; i++)
            {
                text.Append(i == 0 ? " [" : ", ")
                    .Append(instruction.CaseValues[i].ToString(CultureInfo.InvariantCulture))
                    .Append(" -> ")
                    .Append(instruction.CaseTargets[i].Name);
            }

            if (instruction.CaseValues.Count > 0)
            {
                text.Append(']');
            }
        }

        if (instruction.Unwind is { } unwind && instruction.Op != Op.Invoke)
        {
            text.Append("    ; unwind ").Append(unwind.Name);
        }

        text.AppendLine();
    }

    private static void PrintOperands(StringBuilder text, BytecodeInstruction instruction)
    {
        bool typed = instruction.Op is Op.Load or Op.Store or Op.FieldLoad or Op.FieldStore
            or Op.StaticLoad or Op.StaticStore or Op.ArrayLoad or Op.ArrayStore;

        if (typed)
        {
            text.Append(' ').Append(instruction.Type);
        }

        if (instruction.Symbol is { } symbol)
        {
            text.Append(typed ? ", " : " ").Append(symbol.QualifiedName);
            typed = true;
        }

        for (int i = 0; i < instruction.Operands.Count; i++)
        {
            text.Append(i == 0 && !typed ? " " : ", ").Append(instruction.Operands[i]);
        }
    }

    /// <summary>The opcode's name, with the type it operates on where that is not obvious.</summary>
    private static string Mnemonic(BytecodeInstruction instruction)
    {
        string name = Ops.NameOf(instruction.Op);

        if (instruction.Op == Op.Conv)
        {
            return $"{name}.{instruction.SecondType}.to.{instruction.Type}";
        }

        return TakesTypeSuffix(instruction.Op) ? $"{name}.{instruction.Type}" : name;
    }

    private static bool TakesTypeSuffix(Op op) => op is Op.StringOf
        or Op.Add or Op.Sub or Op.Mul or Op.Div or Op.Rem or Op.Neg
        or Op.And or Op.Or or Op.Xor or Op.Shl or Op.Shr or Op.Ushr or Op.Not
        or Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe or Op.CmpGt or Op.CmpGe
        or Op.ConstInt or Op.ConstFloat;
}
