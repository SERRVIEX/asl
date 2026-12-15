#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using ASL.Bytecode;

namespace ASL.Image;

/// <summary>
/// What each opcode's instructions look like, as Forge reads them: whether there is a result (none, a register, a
/// slot), what the symbol is (none, a type, a field, a method), how many operands and of which kinds (a value: register,
/// parameter, slot, constant or none; a block; a symbol), and which extras it carries. Made from every shape the
/// compiler produced over the whole test suite (<c>ASLX_RECORD_SHAPES=path</c> records them), each operand that holds
/// a value open to any kind of value. An opcode the table does not have is not one Forge runs.
/// </summary>
internal static class ASLXShapes
{
    private static readonly string? RecordTo = Environment.GetEnvironmentVariable("ASLX_RECORD_SHAPES");
    private static readonly HashSet<string> Recorded = [];

    // Data any instruction may carry: a number or a text it does not read does nothing
    private const byte AnyExtras = ASLXInstruction.ExtraInteger | ASLXInstruction.ExtraReal | ASLXInstruction.ExtraText;

    /// <summary>One opcode's shape.</summary>
    /// <param name="Results">Bit 0 no result, bit 1 a register, bit 3 a slot (one bit per value of the result flags);
    /// an instruction that may write a register may write a slot.</param>
    /// <param name="Symbols">The symbol it may name: '-' none, 't' a type, 'x' a field, 'm' a method.</param>
    /// <param name="Fixed">The first operands, each the kinds it may be: 'v' a value, 'b' a block.</param>
    /// <param name="Tail">The kinds every operand after them may be.</param>
    /// <param name="Least">The fewest operands.</param>
    /// <param name="Most">The most (255: no bound but the format's).</param>
    /// <param name="Extras">The extras beyond <see cref="AnyExtras"/> it may carry.</param>
    private sealed record Shape(int Results, string Symbols, string[] Fixed, string Tail, int Least, int Most, int Extras);

    private static readonly Dictionary<Op, Shape> Table = new()
    {
        [Op.Add] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.AddReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Alloca] = new(2, "-", [], "", 0, 0, 1),
        [Op.And] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.ArrayAddr] = new(2, "-", ["v", "v"], "", 2, 2, 0),
        [Op.ArrayLen] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.ArrayLoad] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.ArrayNew] = new(10, "-t", ["v"], "", 1, 1, 8),
        [Op.ArrayStore] = new(1, "-", ["v", "v", "v"], "", 3, 3, 0),
        [Op.AsInst] = new(10, "-t", ["v"], "", 1, 1, 0),
        [Op.Box] = new(10, "-t", ["v"], "", 1, 1, 8),
        [Op.Br] = new(1, "-", ["b"], "", 1, 1, 0),
        [Op.BrEq] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrEqReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrGe] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrGeReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrGt] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrGtReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrIf] = new(1, "-", ["v", "b", "b"], "", 3, 3, 0),
        [Op.BrLe] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrLeReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrLt] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrLtReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrNe] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.BrNeReal] = new(1, "-", ["v", "v", "b", "b"], "", 4, 4, 0),
        [Op.Call] = new(11, "m", [], "v", 0, 255, 0),
        [Op.CallDelegate] = new(11, "-", ["v"], "v", 1, 255, 0),
        [Op.CallIface] = new(11, "m", ["v"], "v", 1, 255, 0),
        [Op.CallVirt] = new(11, "m", ["v"], "v", 1, 255, 0),
        [Op.Cast] = new(10, "-t", ["v"], "", 1, 1, 0),
        [Op.CmpEq] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpEqReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpGe] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpGeReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpGt] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpGtReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpLe] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpLeReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpLt] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpLtReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpNe] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.CmpNeReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.ConstInt] = new(2, "-", [], "", 0, 0, 3),
        [Op.ConstNull] = new(10, "-", [], "", 0, 0, 0),
        [Op.ConstString] = new(10, "-", [], "", 0, 0, 4),
        [Op.Conv] = new(10, "-", ["v"], "", 1, 1, 8),
        [Op.DelegateNew] = new(10, "m", [], "v", 0, 255, 1),
        [Op.Div] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.DivReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.DynamicBinary] = new(10, "-", ["v", "v"], "", 2, 2, 1),
        [Op.DynamicCall] = new(10, "-", ["v", "v"], "", 2, 2, 32),
        [Op.DynamicGet] = new(10, "-", ["v"], "", 1, 1, 32),
        [Op.DynamicIndexGet] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.DynamicIndexSet] = new(1, "-", ["v", "v", "v"], "", 3, 3, 0),
        [Op.DynamicInvoke] = new(10, "-", ["v", "v"], "", 2, 2, 32),
        [Op.DynamicSet] = new(1, "-", ["v", "v"], "", 2, 2, 32),
        [Op.DynamicTruthy] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.FieldAddr] = new(2, "x", ["v"], "", 1, 1, 0),
        [Op.FieldLoad] = new(10, "x", ["v"], "", 1, 1, 0),
        [Op.FieldStore] = new(1, "x", ["v", "v"], "", 2, 2, 0),
        [Op.Invoke] = new(3, "m", ["bv", "bv"], "bv", 2, 255, 0),
        [Op.IsInst] = new(10, "-t", ["v"], "", 1, 1, 0),
        [Op.IteratorClose] = new(1, "-", ["v"], "", 1, 1, 0),
        [Op.LandingPad] = new(2, "-", [], "", 0, 0, 0),
        [Op.Load] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.Mul] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.MulReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Neg] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.NegReal] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.New] = new(10, "t", [], "", 0, 0, 0),
        [Op.Not] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.ObjectSpread] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.Or] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Rem] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.RemReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Resume] = new(1, "-", ["v"], "", 1, 1, 0),
        [Op.Ret] = new(1, "-", [], "v", 0, 255, 0),
        [Op.Shl] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Shr] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StaticAddr] = new(2, "x", [], "", 0, 0, 0),
        [Op.StaticLoad] = new(10, "x", [], "", 0, 0, 0),
        [Op.StaticStore] = new(1, "x", ["v"], "", 1, 1, 0),
        [Op.Store] = new(1, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StrEq] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StrNe] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.DelegateEq] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.DelegateNe] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StringConcat] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StringIndex] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.StringLen] = new(10, "-", ["v"], "", 1, 1, 0),
        [Op.StringOf] = new(2, "-", ["v"], "", 1, 1, 0),
        [Op.StringToChars] = new(2, "-", ["v"], "", 1, 1, 0),
        [Op.StructStore] = new(1, "t", ["v", "v"], "", 2, 2, 1),
        [Op.Sub] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.SubReal] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Switch] = new(1, "-", ["v", "b"], "", 2, 2, 16),
        [Op.Throw] = new(1, "-", ["v"], "", 1, 1, 0),
        [Op.ThrowTo] = new(1, "-", ["v", "b"], "", 2, 2, 0),
        [Op.TypeHandle] = new(10, "-t", [], "", 0, 0, 4),
        [Op.Unbox] = new(10, "-t", ["v"], "", 1, 1, 1),
        [Op.Ushr] = new(2, "-", ["v", "v"], "", 2, 2, 0),
        [Op.Xor] = new(10, "-", ["v", "v"], "", 2, 2, 0),
        [Op.ConstBool] = new(2, "-", [], "", 0, 0, 3),
        [Op.ConstFloat] = new(2, "-", [], "", 0, 0, 3),
        [Op.CharsToString] = new(2, "-", ["v"], "", 1, 1, 0),
        [Op.Unreachable] = new(1, "-", [], "", 0, 0, 0),
    };

    // The extras these must carry: the name a dynamic site asks for, a switch's cases
    private static byte Required(Op op) => op switch
    {
        Op.DynamicGet or Op.DynamicSet or Op.DynamicCall or Op.DynamicInvoke => ASLXInstruction.ExtraMember,
        Op.Switch => ASLXInstruction.ExtraCases,
        _ => 0,
    };

    /// <summary>Why an instruction does not have its opcode's shape, or null when it does.</summary>
    public static string? Check(ASLXInstruction ip, ASLXVerifier.Kind[] kinds)
    {
        if (RecordTo is not null) Note(Describe(ip, kinds));
        if (!Table.TryGetValue((Op)ip.Op, out Shape? shape)) return "not an instruction this runtime runs";
        int result = 1 << (ip.Flags & 3);
        int results = shape.Results | ((shape.Results & 2) != 0 ? 8 : 0);
        if ((results & result) == 0) return (ip.Flags & 1) == 0 ? "it needs a result" : "it has a result it may not";
        char symbol = ip.Symbol < 0 ? '-' : ip.Symbol < kinds.Length ? SymbolLetter(kinds[ip.Symbol]) : '?';
        if (!shape.Symbols.Contains(symbol)) return symbol == '-' ? "it names no symbol" : "it names a symbol it may not";
        int count = ip.Operands.Length;
        if (count < shape.Least || count > shape.Most) return $"it has {count} operands";
        for (int i = 0; i < count; i++)
        {
            string allowed = i < shape.Fixed.Length ? shape.Fixed[i] : shape.Tail;
            char kind = ip.Operands[i].Kind switch
            {
                ASLXOperand.Block => 'b',
                ASLXOperand.Symbol => 's',
                _ => 'v',
            };
            if (!allowed.Contains(kind)) return $"operand {i} is a {(kind == 'b' ? "block" : kind == 's' ? "symbol" : "value")}";
        }

        byte extras = ip.Extras;
        if ((extras & ~(AnyExtras | shape.Extras)) != 0) return "it carries what it may not";
        byte required = Required((Op)ip.Op);
        if ((extras & required) != required) return "it lacks what it must carry";
        return null;
    }

    // u module, t type, q type parameter, x field, e enum member, a parameter, m method
    internal static char SymbolLetter(ASLXVerifier.Kind kind) => kind switch
    {
        ASLXVerifier.Kind.Module => 'u',
        ASLXVerifier.Kind.Type => 't',
        ASLXVerifier.Kind.TypeParameter => 'q',
        ASLXVerifier.Kind.Field => 'x',
        ASLXVerifier.Kind.EnumMember => 'e',
        ASLXVerifier.Kind.Parameter => 'a',
        ASLXVerifier.Kind.Method => 'm',
        _ => '?',
    };

    /// <summary>Notes something while shapes are recorded (then true: let it pass); false otherwise.</summary>
    internal static bool Note(string line)
    {
        if (RecordTo is not { } path) return false;
        lock (Recorded)
        {
            if (Recorded.Add(line)) File.AppendAllText(path, line + "\n");
        }

        return true;
    }

    private static string Describe(ASLXInstruction ip, ASLXVerifier.Kind[] kinds)
    {
        static char Letter(ASLXOperand o, ASLXVerifier.Kind[] kinds) => o.Kind switch
        {
            ASLXOperand.Register => 'r',
            ASLXOperand.Parameter => 'p',
            ASLXOperand.Block => 'b',
            ASLXOperand.Symbol => o.Index < kinds.Length ? SymbolLetter(kinds[o.Index]) : '?',
            ASLXOperand.None => 'n',
            ASLXOperand.Slot => 's',
            ASLXOperand.Integer => 'i',
            ASLXOperand.Real => 'f',
            _ => '?',
        };

        string symbol = ip.Symbol < 0 ? "-" : ip.Symbol < kinds.Length ? SymbolLetter(kinds[ip.Symbol]).ToString() : "?";
        return $"{(Op)ip.Op}\t{ip.Flags & 3}\t{symbol}\t{ip.Type.Kind}\t{new string([.. ip.Operands.Select(o => Letter(o, kinds))])}\t{ip.Extras}";
    }
}
