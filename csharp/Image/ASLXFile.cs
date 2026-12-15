#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Image;

/// <summary>The numbers of the format (<c>Docs/ASLX.md</c>): magic, version, flags, section ids, tags and caps.</summary>
public static class ASLXFormat
{
    /// <summary>The first eight bytes of every file.</summary>
    public static ReadOnlySpan<byte> Magic => [0x41, 0x53, 0x4C, 0x58, 0x0D, 0x0A, 0x1A, 0x0A];

    /// <summary>The format version this runtime writes and reads.</summary>
    public const ushort Version = 2;

    /// <summary>The compiler version: the same text in every implementation of ASL, part of every source hash.</summary>
    public const string CompilerVersion = "asl 1";

    /// <summary>The header's size in bytes.</summary>
    public const int HeaderSize = 80;

    /// <summary>A DEBUG section is present.</summary>
    public const ushort FlagDebug = 1;

    /// <summary>Names only a debugger reads were left out.</summary>
    public const ushort FlagStripped = 2;

    /// <summary>Compiled without the standard library.</summary>
    public const ushort FlagNoStandardLibrary = 4;

    internal const ushort KnownFlags = FlagDebug | FlagStripped | FlagNoStandardLibrary;

    internal const uint SectionMeta = 1, SectionStrings = 2, SectionTypeRefs = 3, SectionImports = 4, SectionTypes = 5,
        SectionCode = 6, SectionExports = 7, SectionDynamic = 8, SectionBudget = 9, SectionDebug = 10;

    /// <summary>The most functions one file may hold.</summary>
    public const int MostFunctions = 65_536;

    /// <summary>The most instructions one function may hold.</summary>
    public const int MostInstructions = 1_000_000;

    /// <summary>The most registers (and slots) one function may use.</summary>
    public const int MostRegisters = 65_536;

    /// <summary>The most operands one instruction may have.</summary>
    public const int MostOperands = 255;

    /// <summary>The most symbols, and the most types, one file may hold.</summary>
    public const int MostEntries = 2_000_000;

    /// <summary>The most bytes the strings may take together.</summary>
    public const int MostStringBytes = 16 << 20;
}

/// <summary>A type of the TYPEREFS table.</summary>
internal sealed class ASLXTypeRef
{
    public const byte Object = 12, Aggregate = 13, Parameter = 14, Array = 15, Tuple = 16, Nullable = 17, Literal = 18,
        Union = 19, Record = 20;

    public byte Tag;
    public int Symbol = -1;
    public int[] Types = [];
    public int Element = -1;
    public int Second = -1;
    public int Rank;
    public byte LiteralKind;
    public string Text = string.Empty;
    public string LiteralString = string.Empty;
    public long LiteralInteger;
    public double LiteralReal;
    public bool LiteralBool;
}

/// <summary>An import: a symbol of the host's standard library, by name.</summary>
internal sealed class ASLXImport
{
    public const byte Module = 1, Type = 2, NestedType = 3, Field = 4, Method = 5, EnumMember = 6, Parameter = 7, TypeParameter = 8;

    public byte Kind;
    public int Parent = -1;
    public string ModulePath = string.Empty;
    public string Name = string.Empty;
    public string Signature = string.Empty;
    public int Arity;
    public byte SymbolKind;
    public byte Flags;
    public int Nth;
}

/// <summary>An extern method the program can call.</summary>
internal sealed class ASLXNative
{
    public int Symbol;
    public string Name = string.Empty;
    public string Signature = string.Empty;
}

/// <summary>A definition: a symbol the file makes.</summary>
internal sealed class ASLXDefinition
{
    public const byte ModuleKind = 1, TypeKind = 2, TypeParameterKind = 3, FieldKind = 4, EnumMemberKind = 5, ParameterKind = 6,
        MethodKind = 7;

    public byte Kind;
    public string Name = string.Empty;
    public int Container = -1;
    public int Modifiers;
    public int File;

    // type
    public byte AggregateKind;
    public int OwnArity;
    public int InheritedTypeParameters;
    public byte TypeFlags;
    public int InstantiatedFrom = -1;
    public int[] TypeArguments = [];
    public int[] TypeParameters = [];
    public int ConstructedSelf = -1;
    public int BaseType = -1;
    public int[] Interfaces = [];
    public int BackingType = -1;
    public int[] Members = [];
    public string[] Attributes = [];

    // type parameter, parameter
    public int Ordinal;
    public int BaseConstraint = -1;
    public int[] InterfaceConstraints = [];

    // field, parameter
    public int Type = -1;
    public byte FieldFlags;
    public long SlotIndex = -1;

    // enum member
    public long Value;

    // parameter
    public byte Mode;
    public byte ParameterFlags;
    public byte Group;
    public string GroupLabel = string.Empty;
    public string LocalName = string.Empty;
    public int GroupProps = -1;
    public byte DefaultKind;
    public byte DefaultLiteral;
    public string DefaultText = string.Empty;

    // method
    public byte SymbolKind;
    public int Intrinsic;
    public ushort MethodFlags;
    public int Operator;
    public int[] Parameters = [];
    public int ReturnType = -1;
    public long MethodIndex = -1;
}

/// <summary>A bytecode type: a kind, and the aggregate of a pointer or struct.</summary>
internal struct ASLXBytecodeType
{
    public byte Kind;
    public int Aggregate;
}

/// <summary>One operand.</summary>
internal struct ASLXOperand
{
    public const byte None = 0, Register = 1, Parameter = 2, Block = 3, Symbol = 4, Slot = 5, Integer = 6, Real = 7;

    public byte Kind;
    public int Index;
    public long Constant;
    public byte Width;
    public bool IsFloat;
}

/// <summary>One instruction.</summary>
internal sealed class ASLXInstruction
{
    public const byte HasResult = 1, ResultIsSlot = 2, ResultSlotIsFloat = 4, Dispatches = 8, HasUnwind = 16,
        HasDeclaredType = 32, HasSymbol = 64, HasExtras = 128;

    public const byte ExtraInteger = 1, ExtraReal = 2, ExtraText = 4, ExtraSecondType = 8, ExtraCases = 16, ExtraMember = 32;

    public byte Op;
    public byte Flags;
    public int Result = -1;
    public int ResultSlotWidth;
    public ASLXBytecodeType Type;
    public int DeclaredType = -1;
    public int Symbol = -1;
    public int Unwind = -1;
    public ASLXOperand[] Operands = [];
    public byte Extras;
    public long Integer;
    public double Real;
    public string Text = string.Empty;
    public string Member = string.Empty;
    public ASLXBytecodeType SecondType;
    public long[] CaseValues = [];
    public int[] CaseBlocks = [];
}

/// <summary>One function.</summary>
internal sealed class ASLXFunction
{
    public int Symbol = -1;
    public string Name = string.Empty;
    public ASLXBytecodeType ReturnType;
    public ASLXBytecodeType[] ParameterTypes = [];
    public int RegisterCount;
    public ASLXInstruction[][] Blocks = [];
}

/// <summary>An entry point.</summary>
internal sealed class ASLXExport
{
    public const byte ScriptBody = 1, Public = 2;

    public int Function;
    public byte Kind;
    public string Name = string.Empty;
}

/// <summary>One function's positions and names.</summary>
internal sealed class ASLXFunctionDebug
{
    public int File;
    public int[] Instructions = [];
    public int[] Lines = [];
    public int[] Columns = [];
    public string[] ParameterNames = [];
    public string[] BlockNames = [];
}

/// <summary>What the program needs, as the compiler counted it.</summary>
internal struct ASLXBudget
{
    public long Functions;
    public long Instructions;
    public long MostRegisters;
    public long MostSlots;
    public long StaticWords;
    public long StringBytes;
}

/// <summary>A file as tables of plain numbers and text, before any symbol is made: what is written, read and verified.</summary>
internal sealed class ASLXFile
{
    public ushort Version = ASLXFormat.Version;
    public ushort Flags;
    public byte[] SourceHash = new byte[32];

    public string CompilerVersion = ASLXFormat.CompilerVersion;
    public string ModuleName = string.Empty;
    public string[] Files = [];
    public string[] APIFiles = [];
    public string[] LibraryFiles = [];

    /// <summary>The strings as read (the writer makes its own table).</summary>
    public string[] Strings = [];

    public List<ASLXTypeRef> Types = [];
    public List<ASLXImport> Imports = [];
    public List<ASLXNative> Natives = [];
    public List<ASLXDefinition> Definitions = [];
    public List<ASLXFunction> Functions = [];

    public List<ASLXExport> Exports = [];
    public int[] StaticInitializers = [];
    public int[] GenericStaticInitializers = [];

    public int[] ConstructedBases = [];
    public int[] DynamicDelegates = [];
    public List<(int Method, int[] Parameters)> DynamicParameters = [];
    public List<(int Method, int[] Overloads)> DynamicFunctions = [];
    public List<(int Type, string Name, int[] Overloads)> DynamicMethods = [];
    public List<(string Name, int[] Overloads)> DynamicArrayMethods = [];
    public List<(string Name, int[] Overloads)> DynamicTypeMethods = [];
    public int StaticSites;

    public ASLXBudget Budget;

    public List<ASLXFunctionDebug>? Debug;

    /// <summary>How many symbols there are: the imports, then the definitions.</summary>
    public int SymbolCount => Imports.Count + Definitions.Count;

    /// <summary>The file a definition's file number names, or null.</summary>
    public string? FileName(int file)
    {
        if (file <= 0) return null;
        int at = file - 1;
        if (at < Files.Length) return Files[at];
        at -= Files.Length;
        if (at < APIFiles.Length) return APIFiles[at];
        at -= APIFiles.Length;
        return at < LibraryFiles.Length ? LibraryFiles[at] : null;
    }

    /// <summary>How many file numbers there are (0 is none).</summary>
    public int FileCount => Files.Length + APIFiles.Length + LibraryFiles.Length;
}
