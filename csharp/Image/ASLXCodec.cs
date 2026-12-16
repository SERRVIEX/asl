#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text;

namespace ASL.Image;

/// <summary>Why a file cannot be loaded: what was wrong, as precisely as the reader, verifier or linker knew it.</summary>
public sealed class ASLXException : Exception
{
    /// <summary>Every problem found (the first is the message).</summary>
    public IReadOnlyList<string> Problems { get; }

    /// <summary>A load error.</summary>
    public ASLXException(IReadOnlyList<string> problems)
        : base(problems.Count == 0 ? "the file cannot be loaded" : problems.Count == 1 ? problems[0]
            : problems[0] + $" (and {problems.Count - 1} more)")
        => Problems = problems;

    /// <summary>A load error.</summary>
    public ASLXException(string problem)
        : this([problem])
    {
    }
}

/// <summary>Appends the format's numbers to a growing buffer.</summary>
internal sealed class ASLXWriterBuffer
{
    private byte[] _bytes = new byte[256];

    public int Length { get; private set; }

    public void Byte(byte value)
    {
        Grow(1);
        _bytes[Length++] = value;
    }

    public void U16(ushort value)
    {
        Grow(2);
        BinaryPrimitives.WriteUInt16LittleEndian(_bytes.AsSpan(Length), value);
        Length += 2;
    }

    public void U32(uint value)
    {
        Grow(4);
        BinaryPrimitives.WriteUInt32LittleEndian(_bytes.AsSpan(Length), value);
        Length += 4;
    }

    public void UVar(ulong value)
    {
        while (value >= 0x80)
        {
            Byte((byte)(value | 0x80));
            value >>= 7;
        }

        Byte((byte)value);
    }

    public void UVar(int value) => UVar((ulong)(uint)value);

    public void SVar(long value) => UVar((ulong)((value << 1) ^ (value >> 63)));

    public void F64(double value)
    {
        Grow(8);
        BinaryPrimitives.WriteInt64LittleEndian(_bytes.AsSpan(Length), BitConverter.DoubleToInt64Bits(value));
        Length += 8;
    }

    /// <summary>An optional index: 0 for none, else the index plus one.</summary>
    public void Ref(int index) => UVar(index < 0 ? 0 : index + 1);

    public void Bytes(ReadOnlySpan<byte> bytes)
    {
        Grow(bytes.Length);
        bytes.CopyTo(_bytes.AsSpan(Length));
        Length += bytes.Length;
    }

    public ReadOnlySpan<byte> Written => _bytes.AsSpan(0, Length);

    private void Grow(int more)
    {
        if (Length + more <= _bytes.Length) return;
        Array.Resize(ref _bytes, Math.Max(_bytes.Length * 2, Length + more));
    }
}

/// <summary>Reads the format's numbers from a section, every read checked against its end.</summary>
internal ref struct ASLXReaderSpan
{
    private readonly ReadOnlySpan<byte> _bytes;
    private readonly string _section;
    private int _at;

    public ASLXReaderSpan(ReadOnlySpan<byte> bytes, string section)
    {
        _bytes = bytes;
        _section = section;
        _at = 0;
    }

    public readonly int Position => _at;

    public readonly int Left => _bytes.Length - _at;

    public readonly bool AtEnd => _at == _bytes.Length;

    public readonly ASLXException Bad(string what) => new($"{_section}: {what} (at byte {_at})");

    public byte Byte()
    {
        if (_at >= _bytes.Length) throw Bad("ends early");
        return _bytes[_at++];
    }

    public ushort U16()
    {
        if (Left < 2) throw Bad("ends early");
        ushort value = BinaryPrimitives.ReadUInt16LittleEndian(_bytes[_at..]);
        _at += 2;
        return value;
    }

    public ulong UVar64()
    {
        ulong value = 0;
        for (int shift = 0; ; shift += 7)
        {
            if (shift >= 70) throw Bad("a number is too long");
            byte b = Byte();
            if (shift == 63 && b > 1) throw Bad("a number does not fit 64 bits");
            value |= (ulong)(b & 0x7F) << shift;
            if ((b & 0x80) == 0)
            {
                if (b == 0 && shift > 0) throw Bad("a number is written overlong");
                return value;
            }
        }
    }

    /// <summary>A non-negative 32-bit number.</summary>
    public int UVar()
    {
        ulong value = UVar64();
        if (value > int.MaxValue) throw Bad("a number is too large");
        return (int)value;
    }

    public long SVar()
    {
        ulong value = UVar64();
        return (long)(value >> 1) ^ -(long)(value & 1);
    }

    public double F64()
    {
        if (Left < 8) throw Bad("ends early");
        long bits = BinaryPrimitives.ReadInt64LittleEndian(_bytes[_at..]);
        _at += 8;
        return BitConverter.Int64BitsToDouble(bits);
    }

    /// <summary>An optional index: -1 for none.</summary>
    public int Ref() => UVar() - 1;

    /// <summary>A count, no larger than the bytes left (each element takes at least <paramref name="least"/>).</summary>
    public int Count(int least = 1)
    {
        int count = UVar();
        if ((long)count * least > Left) throw Bad($"a count of {count} is more than the bytes left");
        return count;
    }

    public ReadOnlySpan<byte> Take(int length)
    {
        if (length > Left) throw Bad("ends early");
        ReadOnlySpan<byte> taken = _bytes.Slice(_at, length);
        _at += length;
        return taken;
    }

    public readonly void End()
    {
        if (!AtEnd) throw Bad($"{Left} bytes are left over");
    }
}

/// <summary>Writes an <see cref="ASLXFile"/> as bytes and reads one back: the format, and nothing about what it means.</summary>
internal static class ASLXCodec
{
    private sealed class Strings
    {
        public readonly List<string> Order = [];
        private readonly Dictionary<string, int> _index = new(StringComparer.Ordinal);

        public int Of(string text)
        {
            if (!_index.TryGetValue(text, out int index))
            {
                index = Order.Count;
                Order.Add(text);
                _index[text] = index;
            }

            return index;
        }
    }

    /// <summary>The file's bytes.</summary>
    public static byte[] Write(ASLXFile file)
    {
        var strings = new Strings();
        var sections = new List<(uint Id, ASLXWriterBuffer Bytes)>();
        ASLXWriterBuffer Section(uint id)
        {
            var buffer = new ASLXWriterBuffer();
            sections.Add((id, buffer));
            return buffer;
        }

        void Str(ASLXWriterBuffer w, string text) => w.UVar(strings.Of(text));
        void Strs(ASLXWriterBuffer w, string[] texts)
        {
            w.UVar(texts.Length);
            foreach (string text in texts) Str(w, text);
        }

        void Ints(ASLXWriterBuffer w, int[] values)
        {
            w.UVar(values.Length);
            foreach (int value in values) w.UVar(value);
        }

        void BcType(ASLXWriterBuffer w, ASLXBytecodeType type)
        {
            w.Byte(type.Kind);
            if (type.Kind is 7 or 8) w.Ref(type.Aggregate);
        }

        // META
        ASLXWriterBuffer meta = Section(ASLXFormat.SectionMeta);
        Str(meta, file.CompilerVersion);
        Str(meta, file.ModuleName);
        Strs(meta, file.Files);
        Strs(meta, file.APIFiles);
        Strs(meta, file.LibraryFiles);

        // STRINGS: filled last, once every other section has named its strings
        ASLXWriterBuffer stringSection = Section(ASLXFormat.SectionStrings);

        // TYPEREFS
        ASLXWriterBuffer types = Section(ASLXFormat.SectionTypeRefs);
        types.UVar(file.Types.Count);
        foreach (ASLXTypeRef type in file.Types)
        {
            types.Byte(type.Tag);
            switch (type.Tag)
            {
                case ASLXTypeRef.Aggregate: types.UVar(type.Symbol); Ints(types, type.Types); break;
                case ASLXTypeRef.Parameter: types.UVar(type.Symbol); break;
                case ASLXTypeRef.Array: types.UVar(type.Element); types.UVar(type.Rank); break;
                case ASLXTypeRef.Tuple or ASLXTypeRef.Union: Ints(types, type.Types); break;
                case ASLXTypeRef.Nullable: types.UVar(type.Element); break;
                case ASLXTypeRef.Record: types.UVar(type.Element); types.UVar(type.Second); break;
                case ASLXTypeRef.Literal:
                    types.UVar(type.Element);
                    types.Byte(type.LiteralKind);
                    switch (type.LiteralKind)
                    {
                        case 0: Str(types, type.LiteralString); break;
                        case 1: types.SVar(type.LiteralInteger); break;
                        case 2: types.F64(type.LiteralReal); break;
                        default: types.Byte(type.LiteralBool ? (byte)1 : (byte)0); break;
                    }

                    Str(types, type.Text);
                    break;
            }
        }

        // IMPORTS
        ASLXWriterBuffer imports = Section(ASLXFormat.SectionImports);
        imports.UVar(file.Imports.Count);
        foreach (ASLXImport import in file.Imports)
        {
            imports.Byte(import.Kind);
            switch (import.Kind)
            {
                case ASLXImport.Module: Str(imports, import.Name); break;
                case ASLXImport.Type: Str(imports, import.ModulePath); Str(imports, import.Name); imports.UVar(import.Arity); break;
                case ASLXImport.NestedType: imports.UVar(import.Parent); Str(imports, import.Name); imports.UVar(import.Arity); break;
                case ASLXImport.Field or ASLXImport.EnumMember: imports.UVar(import.Parent); Str(imports, import.Name); break;
                case ASLXImport.Method:
                    imports.UVar(import.Parent);
                    imports.Byte(import.SymbolKind);
                    Str(imports, import.Name);
                    Str(imports, import.Signature);
                    imports.Byte(import.Flags);
                    imports.UVar(import.Nth);
                    break;
                default: imports.UVar(import.Parent); imports.UVar(import.Arity); break;
            }
        }

        imports.UVar(file.Natives.Count);
        foreach (ASLXNative native in file.Natives)
        {
            imports.UVar(native.Symbol);
            Str(imports, native.Name);
            Str(imports, native.Signature);
        }

        // TYPES (the definitions)
        ASLXWriterBuffer defs = Section(ASLXFormat.SectionTypes);
        defs.UVar(file.Definitions.Count);
        foreach (ASLXDefinition d in file.Definitions)
        {
            defs.Byte(d.Kind);
            Str(defs, d.Name);
            defs.Ref(d.Container);
            defs.UVar(d.Modifiers);
            defs.UVar(d.File);
            switch (d.Kind)
            {
                case ASLXDefinition.TypeKind:
                    defs.Byte(d.AggregateKind);
                    defs.UVar(d.OwnArity);
                    defs.UVar(d.InheritedTypeParameters);
                    defs.Byte(d.TypeFlags);
                    defs.Ref(d.InstantiatedFrom);
                    Ints(defs, d.TypeArguments);
                    Ints(defs, d.TypeParameters);
                    defs.Ref(d.ConstructedSelf);
                    defs.Ref(d.BaseType);
                    Ints(defs, d.Interfaces);
                    defs.Ref(d.BackingType);
                    Ints(defs, d.Members);
                    Strs(defs, d.Attributes);
                    break;
                case ASLXDefinition.TypeParameterKind:
                    defs.UVar(d.Ordinal);
                    defs.Ref(d.BaseConstraint);
                    Ints(defs, d.InterfaceConstraints);
                    break;
                case ASLXDefinition.FieldKind:
                    defs.UVar(d.Type);
                    defs.Byte(d.FieldFlags);
                    defs.SVar(d.SlotIndex);
                    break;
                case ASLXDefinition.EnumMemberKind:
                    defs.SVar(d.Value);
                    break;
                case ASLXDefinition.ParameterKind:
                    defs.UVar(d.Type);
                    defs.UVar(d.Ordinal);
                    defs.Byte(d.Mode);
                    defs.Byte(d.ParameterFlags);
                    defs.Byte(d.Group);
                    Str(defs, d.GroupLabel);
                    Str(defs, d.LocalName);
                    defs.Ref(d.GroupProps);
                    defs.Byte(d.DefaultKind);
                    if (d.DefaultKind is 1 or 2)
                    {
                        defs.Byte(d.DefaultLiteral);
                        Str(defs, d.DefaultText);
                    }

                    break;
                case ASLXDefinition.MethodKind:
                    defs.Byte(d.SymbolKind);
                    defs.UVar(d.Intrinsic);
                    defs.U16(d.MethodFlags);
                    defs.Ref(d.InstantiatedFrom);
                    Ints(defs, d.TypeArguments);
                    defs.UVar(d.Operator);
                    Ints(defs, d.TypeParameters);
                    Ints(defs, d.Parameters);
                    defs.UVar(d.ReturnType);
                    defs.SVar(d.MethodIndex);
                    break;
            }
        }

        // CODE
        ASLXWriterBuffer code = Section(ASLXFormat.SectionCode);
        code.UVar(file.Functions.Count);
        foreach (ASLXFunction function in file.Functions)
        {
            code.Ref(function.Symbol);
            Str(code, function.Name);
            BcType(code, function.ReturnType);
            code.UVar(function.ParameterTypes.Length);
            foreach (ASLXBytecodeType parameter in function.ParameterTypes) BcType(code, parameter);
            code.UVar(function.RegisterCount);
            code.UVar(function.Blocks.Length);
            foreach (ASLXInstruction[] block in function.Blocks)
            {
                code.UVar(block.Length);
                foreach (ASLXInstruction ip in block)
                {
                    code.Byte(ip.Op);
                    code.Byte(ip.Flags);
                    if ((ip.Flags & ASLXInstruction.HasResult) != 0) code.UVar(ip.Result);
                    if ((ip.Flags & ASLXInstruction.ResultIsSlot) != 0) code.UVar(ip.ResultSlotWidth);
                    BcType(code, ip.Type);
                    if ((ip.Flags & ASLXInstruction.HasDeclaredType) != 0) code.UVar(ip.DeclaredType);
                    if ((ip.Flags & ASLXInstruction.HasSymbol) != 0) code.UVar(ip.Symbol);
                    if ((ip.Flags & ASLXInstruction.HasUnwind) != 0) code.UVar(ip.Unwind);
                    code.UVar(ip.Operands.Length);
                    foreach (ASLXOperand operand in ip.Operands)
                    {
                        code.Byte(operand.Kind);
                        switch (operand.Kind)
                        {
                            case ASLXOperand.Integer: code.SVar(operand.Constant); break;
                            case ASLXOperand.Real: code.F64(BitConverter.Int64BitsToDouble(operand.Constant)); break;
                            case ASLXOperand.Slot:
                                code.UVar(operand.Index);
                                code.Byte(operand.Width);
                                code.Byte(operand.IsFloat ? (byte)1 : (byte)0);
                                break;
                            case ASLXOperand.None: break;
                            default: code.UVar(operand.Index); break;
                        }
                    }

                    if ((ip.Flags & ASLXInstruction.HasExtras) != 0)
                    {
                        code.Byte(ip.Extras);
                        if ((ip.Extras & ASLXInstruction.ExtraInteger) != 0) code.SVar(ip.Integer);
                        if ((ip.Extras & ASLXInstruction.ExtraReal) != 0) code.F64(ip.Real);
                        if ((ip.Extras & ASLXInstruction.ExtraText) != 0) Str(code, ip.Text);
                        if ((ip.Extras & ASLXInstruction.ExtraSecondType) != 0) BcType(code, ip.SecondType);
                        if ((ip.Extras & ASLXInstruction.ExtraCases) != 0)
                        {
                            code.UVar(ip.CaseValues.Length);
                            for (int i = 0; i < ip.CaseValues.Length; i++)
                            {
                                code.SVar(ip.CaseValues[i]);
                                code.UVar(ip.CaseBlocks[i]);
                            }
                        }

                        if ((ip.Extras & ASLXInstruction.ExtraMember) != 0) Str(code, ip.Member);
                    }
                }
            }
        }

        // EXPORTS
        ASLXWriterBuffer exports = Section(ASLXFormat.SectionExports);
        exports.UVar(file.Exports.Count);
        foreach (ASLXExport export in file.Exports)
        {
            exports.UVar(export.Function);
            exports.Byte(export.Kind);
            Str(exports, export.Name);
        }

        Ints(exports, file.StaticInitializers);
        Ints(exports, file.GenericStaticInitializers);

        // DYNAMIC
        ASLXWriterBuffer dynamic = Section(ASLXFormat.SectionDynamic);
        Ints(dynamic, file.ConstructedBases);
        Ints(dynamic, file.DynamicDelegates);
        dynamic.UVar(file.DynamicParameters.Count);
        foreach ((int method, int[] parameters) in file.DynamicParameters) { dynamic.UVar(method); Ints(dynamic, parameters); }
        dynamic.UVar(file.DynamicFunctions.Count);
        foreach ((int method, int[] overloads) in file.DynamicFunctions) { dynamic.UVar(method); Ints(dynamic, overloads); }
        dynamic.UVar(file.DynamicMethods.Count);
        foreach ((int type, string name, int[] overloads) in file.DynamicMethods) { dynamic.UVar(type); Str(dynamic, name); Ints(dynamic, overloads); }
        dynamic.UVar(file.DynamicArrayMethods.Count);
        foreach ((string name, int[] overloads) in file.DynamicArrayMethods) { Str(dynamic, name); Ints(dynamic, overloads); }
        dynamic.UVar(file.DynamicTypeMethods.Count);
        foreach ((string name, int[] overloads) in file.DynamicTypeMethods) { Str(dynamic, name); Ints(dynamic, overloads); }
        dynamic.UVar(file.StaticSites);

        // DEBUG (its strings named before the table is written, the budget counts the table)
        ASLXWriterBuffer? debug = null;
        if (file.Debug is { } lines)
        {
            debug = new ASLXWriterBuffer();
            foreach (ASLXFunctionDebug function in lines)
            {
                debug.UVar(function.File);
                debug.UVar(function.Instructions.Length);
                int last = 0;
                for (int i = 0; i < function.Instructions.Length; i++)
                {
                    debug.UVar(function.Instructions[i] - last);
                    last = function.Instructions[i];
                    debug.UVar(function.Lines[i]);
                    debug.UVar(function.Columns[i]);
                }

                Strs(debug, function.ParameterNames);
                Strs(debug, function.BlockNames);
            }
        }

        // BUDGET (its string bytes are the table's, every string now named)
        long stringBytes = 0;
        foreach (string text in strings.Order) stringBytes += WTF8.Encode(text).Length;
        file.Budget.StringBytes = stringBytes;
        ASLXWriterBuffer budget = Section(ASLXFormat.SectionBudget);
        budget.UVar((ulong)file.Budget.Functions);
        budget.UVar((ulong)file.Budget.Instructions);
        budget.UVar((ulong)file.Budget.MostRegisters);
        budget.UVar((ulong)file.Budget.MostSlots);
        budget.UVar((ulong)file.Budget.StaticWords);
        budget.UVar((ulong)file.Budget.StringBytes);

        if (debug != null) sections.Add((ASLXFormat.SectionDebug, debug));

        // STRINGS, now that every one is named
        stringSection.UVar(strings.Order.Count);
        foreach (string text in strings.Order)
        {
            byte[] utf8 = WTF8.Encode(text);
            stringSection.UVar(utf8.Length);
            stringSection.Bytes(utf8);
        }

        var body = new ASLXWriterBuffer();
        int offset = ASLXFormat.HeaderSize + (sections.Count * 12);
        foreach ((uint id, ASLXWriterBuffer bytes) in sections)
        {
            body.U32(id);
            body.U32((uint)offset);
            body.U32((uint)bytes.Length);
            offset += bytes.Length;
        }

        foreach ((_, ASLXWriterBuffer bytes) in sections) body.Bytes(bytes.Written);

        var whole = new byte[ASLXFormat.HeaderSize + body.Length];
        ASLXFormat.Magic.CopyTo(whole);
        BinaryPrimitives.WriteUInt16LittleEndian(whole.AsSpan(8), file.Version);
        BinaryPrimitives.WriteUInt16LittleEndian(whole.AsSpan(10), file.Flags);
        BinaryPrimitives.WriteUInt32LittleEndian(whole.AsSpan(12), (uint)sections.Count);
        file.SourceHash.AsSpan(0, 32).CopyTo(whole.AsSpan(16));
        body.Written.CopyTo(whole.AsSpan(ASLXFormat.HeaderSize));
        ContentHash(whole, whole.AsSpan(48, 32));
        return whole;
    }

    /// <summary>The content hash: SHA-256 over the header before it (magic, version, flags, section count, source hash)
    /// and everything after the header, so no byte outside the hash itself changes unnoticed.</summary>
    internal static void ContentHash(ReadOnlySpan<byte> bytes, Span<byte> into)
    {
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        hash.AppendData(bytes[..48]);
        hash.AppendData(bytes[ASLXFormat.HeaderSize..]);
        hash.GetHashAndReset(into);
    }

    /// <summary>Decodes one record, shared by the full verifier reader and compact runtime catalog.</summary>
    internal static ASLXTypeRef ReadType(ref ASLXReaderSpan r, string[] table)
    {
        var type = new ASLXTypeRef { Tag = r.Byte() };
        switch (type.Tag)
        {
            case <= ASLXTypeRef.Object: break;
            case ASLXTypeRef.Aggregate: type.Symbol = r.UVar(); type.Types = ReadInts(ref r); break;
            case ASLXTypeRef.Parameter: type.Symbol = r.UVar(); break;
            case ASLXTypeRef.Array: type.Element = r.UVar(); type.Rank = r.UVar(); break;
            case ASLXTypeRef.Tuple or ASLXTypeRef.Union: type.Types = ReadInts(ref r); break;
            case ASLXTypeRef.Nullable: type.Element = r.UVar(); break;
            case ASLXTypeRef.Record: type.Element = r.UVar(); type.Second = r.UVar(); break;
            case ASLXTypeRef.Literal:
                type.Element = r.UVar();
                type.LiteralKind = r.Byte();
                switch (type.LiteralKind)
                {
                    case 0: type.LiteralString = ReadString(ref r, table); break;
                    case 1: type.LiteralInteger = r.SVar(); break;
                    case 2: type.LiteralReal = r.F64(); break;
                    case 3:
                        byte b = r.Byte();
                        if (b > 1) throw r.Bad("a bool literal is neither 0 nor 1");
                        type.LiteralBool = b == 1;
                        break;
                    default: throw r.Bad($"literal kind {type.LiteralKind} does not exist");
                }

                type.Text = ReadString(ref r, table);
                break;
            default: throw r.Bad($"type tag {type.Tag} does not exist");
        }

        return type;
    }

    /// <summary>Decodes one definition without retaining unrelated definitions.</summary>
    internal static ASLXDefinition ReadDefinition(ref ASLXReaderSpan r, string[] table)
    {
        var d = new ASLXDefinition { Kind = r.Byte() };
        d.Name = ReadString(ref r, table);
        d.Container = r.Ref();
        d.Modifiers = r.UVar();
        d.File = r.UVar();
        switch (d.Kind)
        {
            case ASLXDefinition.ModuleKind: break;
            case ASLXDefinition.TypeKind:
                d.AggregateKind = r.Byte();
                d.OwnArity = r.UVar();
                d.InheritedTypeParameters = r.UVar();
                d.TypeFlags = r.Byte();
                d.InstantiatedFrom = r.Ref();
                d.TypeArguments = ReadInts(ref r);
                d.TypeParameters = ReadInts(ref r);
                d.ConstructedSelf = r.Ref();
                d.BaseType = r.Ref();
                d.Interfaces = ReadInts(ref r);
                d.BackingType = r.Ref();
                d.Members = ReadInts(ref r);
                d.Attributes = ReadStrings(ref r, table);
                break;
            case ASLXDefinition.TypeParameterKind:
                d.Ordinal = r.UVar();
                d.BaseConstraint = r.Ref();
                d.InterfaceConstraints = ReadInts(ref r);
                break;
            case ASLXDefinition.FieldKind:
                d.Type = r.UVar();
                d.FieldFlags = r.Byte();
                d.SlotIndex = r.SVar();
                break;
            case ASLXDefinition.EnumMemberKind:
                d.Value = r.SVar();
                break;
            case ASLXDefinition.ParameterKind:
                d.Type = r.UVar();
                d.Ordinal = r.UVar();
                d.Mode = r.Byte();
                d.ParameterFlags = r.Byte();
                d.Group = r.Byte();
                d.GroupLabel = ReadString(ref r, table);
                d.LocalName = ReadString(ref r, table);
                d.GroupProps = r.Ref();
                d.DefaultKind = r.Byte();
                if (d.DefaultKind > 3) throw r.Bad($"default kind {d.DefaultKind} does not exist");
                if (d.DefaultKind is 1 or 2)
                {
                    d.DefaultLiteral = r.Byte();
                    d.DefaultText = ReadString(ref r, table);
                }

                break;
            case ASLXDefinition.MethodKind:
                d.SymbolKind = r.Byte();
                d.Intrinsic = r.UVar();
                d.MethodFlags = r.U16();
                d.InstantiatedFrom = r.Ref();
                d.TypeArguments = ReadInts(ref r);
                d.Operator = r.UVar();
                d.TypeParameters = ReadInts(ref r);
                d.Parameters = ReadInts(ref r);
                d.ReturnType = r.UVar();
                d.MethodIndex = r.SVar();
                break;
            default: throw r.Bad($"definition kind {d.Kind} does not exist");
        }

        return d;
    }

    private static string ReadString(ref ASLXReaderSpan r, string[] table)
    {
        int index = r.UVar();
        if (index >= table.Length) throw r.Bad($"string {index} does not exist");
        return table[index];
    }

    private static string[] ReadStrings(ref ASLXReaderSpan r, string[] table)
    {
        int count = r.Count();
        if (count == 0) return [];
        var values = new string[count];
        for (int i = 0; i < count; i++) values[i] = ReadString(ref r, table);
        return values;
    }

    private static int[] ReadInts(ref ASLXReaderSpan r)
    {
        int count = r.Count();
        if (count == 0) return [];
        var values = new int[count];
        for (int i = 0; i < count; i++) values[i] = r.UVar();
        return values;
    }

    /// <summary>Reads a file's tables, checking the header, the hash, the directory, every count and every string index.</summary>
    /// <exception cref="ASLXException">It is not a well-formed file.</exception>
    public static ASLXFile Read(byte[] bytes, bool verifyHash = true, ASLXMetadataOffsets? metadataOffsets = null)
    {
        ArgumentNullException.ThrowIfNull(bytes);
        if (bytes.Length < ASLXFormat.HeaderSize) throw new ASLXException($"not an ASLX file: {bytes.Length} bytes is shorter than the header");
        if (!bytes.AsSpan(0, 8).SequenceEqual(ASLXFormat.Magic)) throw new ASLXException("not an ASLX file: the magic is wrong");
        var file = new ASLXFile
        {
            Version = BinaryPrimitives.ReadUInt16LittleEndian(bytes.AsSpan(8)),
            Flags = BinaryPrimitives.ReadUInt16LittleEndian(bytes.AsSpan(10)),
            SourceHash = bytes.AsSpan(16, 32).ToArray(),
        };
        if (file.Version != ASLXFormat.Version) throw new ASLXException($"format version {file.Version}: this runtime reads version {ASLXFormat.Version}");
        if ((file.Flags & ~ASLXFormat.KnownFlags) != 0) throw new ASLXException($"unknown flags 0x{file.Flags:x4}");
        if (verifyHash)
        {
            Span<byte> hash = stackalloc byte[32];
            ContentHash(bytes, hash);
            if (!hash.SequenceEqual(bytes.AsSpan(48, 32))) throw new ASLXException("the content hash does not match: the file is damaged");
        }

        uint sectionCount = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(12));
        if (sectionCount > 16 || ASLXFormat.HeaderSize + ((long)sectionCount * 12) > bytes.Length)
        {
            throw new ASLXException($"a directory of {sectionCount} sections does not fit the file");
        }

        var found = new Dictionary<uint, (int Offset, int Length)>();
        long expected = ASLXFormat.HeaderSize + (sectionCount * 12);
        uint lastId = 0;
        for (int i = 0; i < sectionCount; i++)
        {
            int at = ASLXFormat.HeaderSize + (i * 12);
            uint id = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(at));
            uint offset = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(at + 4));
            uint length = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(at + 8));
            if (id < ASLXFormat.SectionMeta || id > ASLXFormat.SectionDebug) throw new ASLXException($"unknown section {id}");
            if (id <= lastId) throw new ASLXException($"section {id} is out of order or repeated");
            if (offset != expected || offset + (long)length > bytes.Length) throw new ASLXException($"section {id} is not where the directory says");
            lastId = id;
            found[id] = ((int)offset, (int)length);
            expected = offset + (long)length;
        }

        if (expected != bytes.Length) throw new ASLXException($"{bytes.Length - expected} bytes after the last section");
        for (uint id = ASLXFormat.SectionMeta; id <= ASLXFormat.SectionBudget; id++)
        {
            if (!found.ContainsKey(id)) throw new ASLXException($"section {id} is missing");
        }

        bool hasDebug = (file.Flags & ASLXFormat.FlagDebug) != 0;
        if (found.ContainsKey(ASLXFormat.SectionDebug) != hasDebug) throw new ASLXException("the DEBUG section and the DEBUG flag disagree");

        ASLXReaderSpan Section(uint id, string name)
        {
            (int offset, int length) = found[id];
            return new ASLXReaderSpan(bytes.AsSpan(offset, length), name);
        }

        // STRINGS first: every other section names them
        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionStrings, "STRINGS");
            int count = r.Count();
            if (count > ASLXFormat.MostEntries) throw r.Bad("too many strings");
            var strings = new string[count];
            long total = 0;
            for (int i = 0; i < count; i++)
            {
                int length = r.UVar();
                total += length;
                if (total > ASLXFormat.MostStringBytes) throw r.Bad("the strings are larger than allowed");
                ReadOnlySpan<byte> text = r.Take(length);
                strings[i] = WTF8.Decode(text) ?? throw r.Bad($"string {i} is not WTF-8");
            }

            r.End();
            file.Strings = strings;
        }

        string[] table = file.Strings;
        string Str(ref ASLXReaderSpan r)
        {
            int index = r.UVar();
            if (index >= table.Length) throw r.Bad($"string {index} does not exist");
            return table[index];
        }

        string[] Strs(ref ASLXReaderSpan r)
        {
            int count = r.Count();
            if (count == 0) return [];
            var texts = new string[count];
            for (int i = 0; i < count; i++) texts[i] = Str(ref r);
            return texts;
        }

        int[] Ints(ref ASLXReaderSpan r)
        {
            int count = r.Count();
            if (count == 0) return [];
            var values = new int[count];
            for (int i = 0; i < count; i++) values[i] = r.UVar();
            return values;
        }

        ASLXBytecodeType BcType(ref ASLXReaderSpan r)
        {
            byte kind = r.Byte();
            if (kind > 8) throw r.Bad($"bytecode type kind {kind} does not exist");
            return new ASLXBytecodeType { Kind = kind, Aggregate = kind is 7 or 8 ? r.Ref() : -1 };
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionMeta, "META");
            file.CompilerVersion = Str(ref r);
            file.ModuleName = Str(ref r);
            file.Files = Strs(ref r);
            file.APIFiles = Strs(ref r);
            file.LibraryFiles = Strs(ref r);
            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionTypeRefs, "TYPEREFS");
            int count = r.Count();
            if (count > ASLXFormat.MostEntries) throw r.Bad("too many types");
            file.Types.EnsureCapacity(count);
            if (metadataOffsets is not null) metadataOffsets.Types = new int[count];
            for (int i = 0; i < count; i++)
            {
                if (metadataOffsets is not null)
                    metadataOffsets.Types[i] = found[ASLXFormat.SectionTypeRefs].Offset + r.Position;
                file.Types.Add(ReadType(ref r, table));
            }

            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionImports, "IMPORTS");
            int count = r.Count(2);
            if (count > ASLXFormat.MostEntries) throw r.Bad("too many imports");
            for (int i = 0; i < count; i++)
            {
                var import = new ASLXImport { Kind = r.Byte() };
                switch (import.Kind)
                {
                    case ASLXImport.Module: import.Name = Str(ref r); break;
                    case ASLXImport.Type: import.ModulePath = Str(ref r); import.Name = Str(ref r); import.Arity = r.UVar(); break;
                    case ASLXImport.NestedType: import.Parent = r.UVar(); import.Name = Str(ref r); import.Arity = r.UVar(); break;
                    case ASLXImport.Field or ASLXImport.EnumMember: import.Parent = r.UVar(); import.Name = Str(ref r); break;
                    case ASLXImport.Method:
                        import.Parent = r.UVar();
                        import.SymbolKind = r.Byte();
                        import.Name = Str(ref r);
                        import.Signature = Str(ref r);
                        import.Flags = r.Byte();
                        import.Nth = r.UVar();
                        break;
                    case ASLXImport.Parameter or ASLXImport.TypeParameter: import.Parent = r.UVar(); import.Arity = r.UVar(); break;
                    default: throw r.Bad($"import kind {import.Kind} does not exist");
                }

                file.Imports.Add(import);
            }

            int natives = r.Count(3);
            if (natives > ASLXFormat.MostEntries) throw r.Bad("too many natives");
            for (int i = 0; i < natives; i++)
            {
                file.Natives.Add(new ASLXNative { Symbol = r.UVar(), Name = Str(ref r), Signature = Str(ref r) });
            }

            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionTypes, "TYPES");
            int count = r.Count(5);
            if (count + file.Imports.Count > ASLXFormat.MostEntries) throw r.Bad("too many symbols");
            file.Definitions.EnsureCapacity(count);
            if (metadataOffsets is not null) metadataOffsets.Definitions = new int[count];
            for (int i = 0; i < count; i++)
            {
                if (metadataOffsets is not null)
                    metadataOffsets.Definitions[i] = found[ASLXFormat.SectionTypes].Offset + r.Position;
                file.Definitions.Add(ReadDefinition(ref r, table));
            }

            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionCode, "CODE");
            int count = r.Count(6);
            if (count > ASLXFormat.MostFunctions) throw r.Bad("too many functions");
            for (int f = 0; f < count; f++)
            {
                var function = new ASLXFunction { Symbol = r.Ref(), Name = Str(ref r), ReturnType = BcType(ref r) };
                int parameters = r.Count();
                function.ParameterTypes = new ASLXBytecodeType[parameters];
                for (int i = 0; i < parameters; i++) function.ParameterTypes[i] = BcType(ref r);
                function.RegisterCount = r.UVar();
                if (function.RegisterCount > ASLXFormat.MostRegisters) throw r.Bad($"{function.Name} uses too many registers");
                // Every block needs a length and at least one four-byte instruction.
                int blocks = r.Count(5);
                if (blocks > ASLXFormat.MostInstructions) throw r.Bad("too many blocks");
                function.Blocks = new ASLXInstruction[blocks][];
                long instructions = 0;
                for (int b = 0; b < blocks; b++)
                {
                    int length = r.Count(4);
                    instructions += length;
                    if (instructions > ASLXFormat.MostInstructions) throw r.Bad($"{function.Name} has too many instructions");
                    var block = new ASLXInstruction[length];
                    for (int i = 0; i < length; i++)
                    {
                        var ip = new ASLXInstruction { Op = r.Byte(), Flags = r.Byte() };
                        if ((ip.Flags & ASLXInstruction.HasResult) != 0) ip.Result = r.UVar();
                        if ((ip.Flags & ASLXInstruction.ResultIsSlot) != 0) ip.ResultSlotWidth = r.UVar();
                        ip.Type = BcType(ref r);
                        if ((ip.Flags & ASLXInstruction.HasDeclaredType) != 0) ip.DeclaredType = r.UVar();
                        if ((ip.Flags & ASLXInstruction.HasSymbol) != 0) ip.Symbol = r.UVar();
                        if ((ip.Flags & ASLXInstruction.HasUnwind) != 0) ip.Unwind = r.UVar();
                        int operands = r.Count(2);
                        if (operands > ASLXFormat.MostOperands) throw r.Bad("an instruction has too many operands");
                        ip.Operands = new ASLXOperand[operands];
                        for (int o = 0; o < operands; o++)
                        {
                            var operand = new ASLXOperand { Kind = r.Byte() };
                            switch (operand.Kind)
                            {
                                case ASLXOperand.Integer: operand.Constant = r.SVar(); break;
                                case ASLXOperand.Real: operand.Constant = BitConverter.DoubleToInt64Bits(r.F64()); break;
                                case ASLXOperand.Slot:
                                    operand.Index = r.UVar();
                                    operand.Width = r.Byte();
                                    byte isFloat = r.Byte();
                                    if (isFloat > 1) throw r.Bad("a slot's float flag is neither 0 nor 1");
                                    operand.IsFloat = isFloat == 1;
                                    break;
                                case ASLXOperand.Register or ASLXOperand.Parameter or ASLXOperand.Block or ASLXOperand.Symbol:
                                    operand.Index = r.UVar();
                                    break;
                                case ASLXOperand.None:
                                    break;
                                default: throw r.Bad($"operand kind {operand.Kind} does not exist");
                            }

                            ip.Operands[o] = operand;
                        }

                        if ((ip.Flags & ASLXInstruction.HasExtras) != 0)
                        {
                            ip.Extras = r.Byte();
                            if ((ip.Extras & ~63) != 0) throw r.Bad($"unknown extras 0x{ip.Extras:x2}");
                            if ((ip.Extras & ASLXInstruction.ExtraInteger) != 0) ip.Integer = r.SVar();
                            if ((ip.Extras & ASLXInstruction.ExtraReal) != 0) ip.Real = r.F64();
                            if ((ip.Extras & ASLXInstruction.ExtraText) != 0) ip.Text = Str(ref r);
                            if ((ip.Extras & ASLXInstruction.ExtraSecondType) != 0) ip.SecondType = BcType(ref r);
                            if ((ip.Extras & ASLXInstruction.ExtraCases) != 0)
                            {
                                int cases = r.Count(2);
                                ip.CaseValues = new long[cases];
                                ip.CaseBlocks = new int[cases];
                                for (int c = 0; c < cases; c++)
                                {
                                    ip.CaseValues[c] = r.SVar();
                                    ip.CaseBlocks[c] = r.UVar();
                                }
                            }

                            if ((ip.Extras & ASLXInstruction.ExtraMember) != 0) ip.Member = Str(ref r);
                        }

                        block[i] = ip;
                    }

                    function.Blocks[b] = block;
                }

                file.Functions.Add(function);
            }

            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionExports, "EXPORTS");
            int count = r.Count(3);
            for (int i = 0; i < count; i++)
            {
                file.Exports.Add(new ASLXExport { Function = r.UVar(), Kind = r.Byte(), Name = Str(ref r) });
            }

            file.StaticInitializers = Ints(ref r);
            file.GenericStaticInitializers = Ints(ref r);
            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionDynamic, "DYNAMIC");
            file.ConstructedBases = Ints(ref r);
            file.DynamicDelegates = Ints(ref r);
            int count = r.Count(2);
            for (int i = 0; i < count; i++) file.DynamicParameters.Add((r.UVar(), Ints(ref r)));
            count = r.Count(2);
            for (int i = 0; i < count; i++) file.DynamicFunctions.Add((r.UVar(), Ints(ref r)));
            count = r.Count(3);
            for (int i = 0; i < count; i++) file.DynamicMethods.Add((r.UVar(), Str(ref r), Ints(ref r)));
            count = r.Count(2);
            for (int i = 0; i < count; i++) file.DynamicArrayMethods.Add((Str(ref r), Ints(ref r)));
            count = r.Count(2);
            for (int i = 0; i < count; i++) file.DynamicTypeMethods.Add((Str(ref r), Ints(ref r)));
            file.StaticSites = r.UVar();
            r.End();
        }

        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionBudget, "BUDGET");
            file.Budget.Functions = (long)r.UVar64();
            file.Budget.Instructions = (long)r.UVar64();
            file.Budget.MostRegisters = (long)r.UVar64();
            file.Budget.MostSlots = (long)r.UVar64();
            file.Budget.StaticWords = (long)r.UVar64();
            file.Budget.StringBytes = (long)r.UVar64();
            r.End();
        }

        if (hasDebug)
        {
            ASLXReaderSpan r = Section(ASLXFormat.SectionDebug, "DEBUG");
            file.Debug = [];
            for (int f = 0; f < file.Functions.Count; f++)
            {
                var function = new ASLXFunctionDebug { File = r.UVar() };
                int count = r.Count(3);
                function.Instructions = new int[count];
                function.Lines = new int[count];
                function.Columns = new int[count];
                long at = 0;
                for (int i = 0; i < count; i++)
                {
                    at += r.UVar();
                    if (at > ASLXFormat.MostInstructions) throw r.Bad("a position is past every instruction");
                    function.Instructions[i] = (int)at;
                    function.Lines[i] = r.UVar();
                    function.Columns[i] = r.UVar();
                }

                function.ParameterNames = Strs(ref r);
                function.BlockNames = Strs(ref r);
                file.Debug.Add(function);
            }

            r.End();
        }

        return file;
    }
}

/// <summary>
/// WTF-8: UTF-8 that also carries a lone surrogate (an ASL string is UTF-16 and may hold one), as the three bytes its
/// code point would take. A pair is always one four-byte sequence; anything else (overlong forms, a pair written as
/// two surrogates, a truncated sequence) is not WTF-8.
/// </summary>
internal static class WTF8
{
    public static byte[] Encode(string text)
    {
        var bytes = new List<byte>(text.Length);
        for (int i = 0; i < text.Length; i++)
        {
            int c = text[i];
            if (char.IsHighSurrogate(text[i]) && i + 1 < text.Length && char.IsLowSurrogate(text[i + 1]))
            {
                c = char.ConvertToUtf32(text[i], text[i + 1]);
                i++;
            }

            if (c < 0x80)
            {
                bytes.Add((byte)c);
            }
            else if (c < 0x800)
            {
                bytes.Add((byte)(0xC0 | (c >> 6)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
            else if (c < 0x10000)
            {
                bytes.Add((byte)(0xE0 | (c >> 12)));
                bytes.Add((byte)(0x80 | ((c >> 6) & 0x3F)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
            else
            {
                bytes.Add((byte)(0xF0 | (c >> 18)));
                bytes.Add((byte)(0x80 | ((c >> 12) & 0x3F)));
                bytes.Add((byte)(0x80 | ((c >> 6) & 0x3F)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
        }

        return [.. bytes];
    }

    /// <summary>The text, or null when the bytes are not WTF-8.</summary>
    public static string? Decode(ReadOnlySpan<byte> bytes)
    {
        // Identifiers and paths dominate metadata. Decode ASCII straight into the result
        // string, without a temporary StringBuilder and character array for every entry.
        bool ascii = true;
        foreach (byte value in bytes)
        {
            if (value < 0x80) continue;
            ascii = false;
            break;
        }
        if (ascii) return Encoding.ASCII.GetString(bytes);

        var text = new StringBuilder(bytes.Length);
        bool afterHigh = false;
        for (int i = 0; i < bytes.Length;)
        {
            int b = bytes[i];
            int c, length;
            if (b < 0x80) { c = b; length = 1; }
            else if (b is >= 0xC2 and < 0xE0) { c = b & 0x1F; length = 2; }
            else if (b is >= 0xE0 and < 0xF0) { c = b & 0x0F; length = 3; }
            else if (b is >= 0xF0 and < 0xF5) { c = b & 0x07; length = 4; }
            else return null;
            if (i + length > bytes.Length) return null;
            for (int k = 1; k < length; k++)
            {
                if ((bytes[i + k] & 0xC0) != 0x80) return null;
                c = (c << 6) | (bytes[i + k] & 0x3F);
            }

            if ((length == 3 && c < 0x800) || (length == 4 && (c < 0x10000 || c > 0x10FFFF))) return null;
            bool high = c is >= 0xD800 and < 0xDC00, low = c is >= 0xDC00 and < 0xE000;

            // A pair is one four-byte sequence, never two surrogates
            if (low && afterHigh) return null;
            afterHigh = high;
            if (c < 0x10000) text.Append((char)c);
            else text.Append(char.ConvertFromUtf32(c));
            i += length;
        }

        return text.ToString();
    }
}
