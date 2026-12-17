#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// The objects of the library's data classes (<c>TomlTable</c>, <c>TomlArray</c>, <c>XmlElement</c>) as native code
/// makes and reads them: a class found by its name, its fields by theirs, its arrays grown in place.
/// </summary>
internal static unsafe class ForgeData
{
    private static readonly ConditionalWeakTable<TypeSymbol, Shape> Shapes = new();

    /// <summary>A class's fields: where each is, and what its arrays hold.</summary>
    internal sealed class Shape
    {
        private readonly Dictionary<string, int> _fields = new(StringComparer.Ordinal);
        private readonly Dictionary<string, ASLType> _elements = new(StringComparer.Ordinal);

        public TypeSymbol Type { get; }

        public int Words { get; }

        /// <summary>The word a field is at in an object (its header the first).</summary>
        public int this[string field] => _fields[field];

        public Shape(TypeSymbol type)
        {
            Type = type;
            RuntimeLayout layout = RuntimeLayout.Of(type);
            Words = layout.Size - 1;
            foreach ((FieldSymbol field, int index) in layout.Indices)
            {
                _fields[field.Name] = layout.Words[index];
                if (field.Type is ArrayType array) _elements[field.Name] = array.Element;
            }
        }

        /// <summary>What an array field holds.</summary>
        public ASLType Element(string field) => _elements[field];

        /// <summary>Whether a value is an object of this class.</summary>
        public bool Holds(ulong* value)
            => value != null && Sweeper.KindOf(*value) == Sweeper.KindObject && (int)(*value & 0xFFFFFFFF) == ForgeTypes.Id(Type);

        /// <summary>A new object of it, its fields zero.</summary>
        public ulong* New(ulong* f) => Sweeper.Allocate(f, 1 + Words, Sweeper.Header(Sweeper.KindObject, (ulong)ForgeTypes.Id(Type)));
    }

    /// <summary>A library class by its qualified name (<c>System.TomlTable</c>), as the running code knows it.</summary>
    internal static Shape ShapeOf(ulong* f, string name)
    {
        int module = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
        TypeSymbol type = ForgeExceptions.Class(module, name) ?? throw new InvalidOperationException($"the library's {name} is not loaded");
        return Shapes.GetValue(type, made => new Shape(made));
    }

    /// <summary>An array of a field's element type, as <c>new T[length]</c> makes it.</summary>
    internal static ulong* NewArray(ulong* f, Shape shape, string field, long length) => ForgeJSONObjects.NewArray(f, shape.Element(field), length);

    /// <summary>An array of references' length.</summary>
    internal static long Length(ulong* array) => array == null ? 0 : (long)array[1];

    /// <summary>An array of references' item.</summary>
    internal static ulong Item(ulong* array, long index) => array[2 + index];

    /// <summary>Sets an array of references' item.</summary>
    internal static void SetItem(ulong* array, long index, ulong value) => array[2 + index] = value;

    /// <summary>
    /// Room for one more in an object's array field counted by an int field: the array copied into one twice as long when
    /// it is full. The object must be held (or reachable) across the call.
    /// </summary>
    internal static ulong* Room(ulong* f, ulong* owner, Shape shape, string field, string count)
    {
        var array = (ulong*)owner[shape[field]];
        long used = (int)owner[shape[count]];
        if (array != null && used < Length(array)) return array;
        ulong* grown = NewArray(f, shape, field, Math.Max(4, used * 2));
        array = (ulong*)owner[shape[field]];
        for (long i = 0; i < used; i++) SetItem(grown, i, Item(array, i));
        owner[shape[field]] = (ulong)grown;
        return grown;
    }

    /// <summary>Takes an item out of an object's array field counted by an int field, closing the gap.</summary>
    internal static void Cut(ulong* owner, Shape shape, string field, string count, long index)
    {
        var array = (ulong*)owner[shape[field]];
        long used = (int)owner[shape[count]];
        for (long i = index; i < used - 1; i++) SetItem(array, i, Item(array, i + 1));
        SetItem(array, used - 1, 0);
        owner[shape[count]] = (ulong)(long)(int)(used - 1);
    }

    /// <summary>Sets an int field.</summary>
    internal static void SetInt(ulong* owner, int word, long value) => owner[word] = unchecked((ulong)(long)(int)value);

    /// <summary>A text, null kept null.</summary>
    internal static string? Text(ulong* value) => ForgeStrings.IsString(value) ? ForgeStrings.Span(value).ToString() : null;

    /// <summary>Whether a string holds exactly this text.</summary>
    internal static bool Same(ulong* value, string text) => ForgeStrings.IsString(value) && ForgeStrings.Span(value).SequenceEqual(text);

    /// <summary>What a box holds; <see cref="BytecodeTypeKind.Void"/> when it is not one of a number or a bool.</summary>
    internal static BytecodeTypeKind Boxed(ulong* value)
    {
        if (value == null || Sweeper.KindOf(*value) != Sweeper.KindBox) return BytecodeTypeKind.Void;
        uint info = (uint)(*value & 0xFFFFFFFF);
        if (info == (uint)ForgeCasts.CharTag || (info & ForgeCasts.BoxTag) != ForgeCasts.BoxTag) return BytecodeTypeKind.Void;
        return (BytecodeTypeKind)(info & 0xFF);
    }

    /// <summary>A boxed number read as a double.</summary>
    internal static double Real(ulong* box, BytecodeTypeKind kind) => kind switch
    {
        BytecodeTypeKind.F64 => BitConverter.Int64BitsToDouble((long)box[1]),
        BytecodeTypeKind.F32 => BitConverter.Int32BitsToSingle((int)box[1]),
        BytecodeTypeKind.I32 => (int)box[1],
        BytecodeTypeKind.I8 => (byte)box[1],
        _ => (long)box[1],
    };

    /// <summary>Whether a box holds a whole number (an int, a long, a byte), and which.</summary>
    internal static bool Whole(BytecodeTypeKind kind) => kind is BytecodeTypeKind.I32 or BytecodeTypeKind.I64 or BytecodeTypeKind.I8;

    /// <summary>A boxed whole number.</summary>
    internal static long Integer(ulong* box, BytecodeTypeKind kind) => kind switch
    {
        BytecodeTypeKind.I32 => (int)box[1],
        BytecodeTypeKind.I8 => (byte)box[1],
        _ => (long)box[1],
    };

    /// <summary>Answers an instruction.</summary>
    internal static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, ulong value)
    {
        f[ip->A] = value;
        return ip + 1;
    }

    /// <summary>A string answer.</summary>
    internal static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, string value) => Answer(ip, f, (ulong)ForgeStrings.Make(f, value));

    /// <summary>The null-receiver fault.</summary>
    internal static ForgeInstruction* NoObject(ForgeInstruction* ip, ulong* f, string what)
        => ForgeExceptions.Raise(ip, f, "System.NullReferenceException", what + " was null");
}
