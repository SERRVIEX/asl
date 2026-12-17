#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Runtime;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Semantics;

/// <summary>Where a type's fields sit in one instance, and where its statics sit.</summary>
/// <remarks>
/// <para>
/// A word a field, after the object's header; except a field that is a plain struct (<see cref="IsPlain"/>),
/// which is that struct's own values, there in the object, one after another: no header, and nothing that
/// points at them.
/// </para>
/// <para>
/// In memory a plain struct's values take what they need, as C#'s do (<see cref="Places"/>): a float four bytes, a
/// flag one. Kept in a function's frame each is a word (<see cref="Words"/>), as every local is.
/// </para>
/// <para>
/// Base class first, for the reason the byte layout has it that way: a base's indices must be valid
/// through a derived instance, or code compiled against the base reads the wrong field through a
/// derived one.
/// </para>
/// </remarks>
public sealed class RuntimeLayout
{
    private static readonly Dictionary<TypeSymbol, RuntimeLayout> Cache = [];

    // The types being laid out, each a field of the one before
    private static readonly HashSet<TypeSymbol> Laying = [];

    /// <summary>How wide each field is, in index order.</summary>
    public FieldShape[] Shapes { get; }

    /// <summary>
    /// The struct each field holds, in index order, or null where it holds anything else.
    /// </summary>
    /// <remarks>
    /// A struct field holds a struct from the moment its object exists, the same way a declared
    /// struct local does — that is what a value type means. Without it the first field access on one
    /// is a read through nothing rather than a zero.
    /// </remarks>
    public TypeSymbol?[] StructFields { get; }

    /// <summary>Which fields hold a reference (an object, an array, a string), field by field.</summary>
    /// <remarks>
    /// Width alone cannot say: a <c>long</c> and a reference are both eight bytes. A collector that has
    /// to know which words to follow is told here, from the field's resolved type.
    /// </remarks>
    public bool[] References { get; }

    /// <summary>Whether each field's struct is here, in the object's own words, rather than behind the word it has.</summary>
    /// <remarks>
    /// A field says so itself: one declared a plain struct is. One declared a type parameter is not, whatever the
    /// parameter turned out to be, so a generic class's fields are at the same words in all that are made from it; nor
    /// is a generic struct, whose arguments its field may leave open.
    /// </remarks>
    public bool[] Inline { get; }

    /// <summary>The word each field starts at, the object's header being word 0; a plain struct's in a frame.</summary>
    public int[] Words { get; }

    /// <summary>How many words an object takes, its header among them; a plain struct in a frame.</summary>
    public int Size { get; }

    /// <summary>Where each field is in memory, from the header or the word before a plain struct's first value, and what
    /// it takes there (ForgeCells).</summary>
    public int[] Places { get; private set; }

    /// <summary>The bytes the fields take in memory.</summary>
    public int Bytes { get; private set; }

    // What a plain struct's address is a multiple of
    private int _alignment = sizeof(ulong);

    /// <summary>Which index each field has.</summary>
    public Dictionary<FieldSymbol, int> Indices { get; }

    private RuntimeLayout(List<FieldShape> shapes, List<TypeSymbol?> structFields, List<bool> references, List<bool> inline,
        List<int> words, int size, Dictionary<FieldSymbol, int> indices)
    {
        Shapes = [.. shapes];
        StructFields = [.. structFields];
        References = [.. references];
        Inline = [.. inline];
        Words = [.. words];
        Size = size;
        Places = [.. words.Select(word => ForgeCells.Place(word * sizeof(ulong), ForgeCell.Word))];
        Bytes = (size - 1) * sizeof(ulong);
        Indices = indices;
    }

    /// <summary>The most words a plain struct has: one is copied wherever it goes.</summary>
    public const int LargestPlain = 255;

    private bool _isPlain;

    /// <summary>Whether a struct is only its values wherever it is kept: not generic, every struct in it plain too, and
    /// not a very large one.</summary>
    /// <param name="type">The struct.</param>
    /// <returns>Whether it is one.</returns>
    public static bool IsPlain(TypeSymbol type)
    {
        return MayBePlain(type) && Of(type)._isPlain;
    }

    private static bool MayBePlain(TypeSymbol type)
        => type.AggregateKind == AggregateKind.Struct && type.TypeParameters.Count == 0 && type.InstantiatedFrom is null;

    /// <summary>The plain struct a value of a type is, or null.</summary>
    /// <param name="type">The type, as it was written.</param>
    /// <returns>The struct.</returns>
    public static TypeSymbol? PlainStruct(ASLType? type)
        => Bytecode.Layout.StructOf(type) is { } held && IsPlain(held) ? held : null;

    /// <summary>The word a field of a type starts at, or -1 when the type does not have it.</summary>
    /// <param name="type">The type.</param>
    /// <param name="field">The field.</param>
    /// <returns>The word.</returns>
    public static int WordOf(TypeSymbol? type, FieldSymbol field)
        => type is not null && Of(type) is var layout && layout.Indices.TryGetValue(field, out int index) ? layout.Words[index] : -1;

    /// <summary>Where a field of a type is in memory (ForgeCells), or -1 when the type does not have it.</summary>
    /// <param name="type">The type.</param>
    /// <param name="field">The field.</param>
    /// <returns>The place.</returns>
    public static int PlaceOf(TypeSymbol? type, FieldSymbol field)
        => type is not null && Of(type) is var layout && layout.Indices.TryGetValue(field, out int index) ? layout.Places[index] : -1;

    /// <summary>Forgets the layouts of a script's classes, once the script is gone.</summary>
    /// <param name="owned">The script's classes.</param>
    public static void Forget(Owned owned)
    {
        foreach (TypeSymbol type in Cache.Keys.Where(owned.Owns).ToList())
        {
            Cache.Remove(type);
        }
    }

    /// <summary>Lays out one type.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its layout.</returns>
    public static RuntimeLayout Of(TypeSymbol type)
    {
        ArgumentNullException.ThrowIfNull(type);

        if (Cache.TryGetValue(type, out RuntimeLayout? cached))
        {
            return cached;
        }

        var shapes = new List<FieldShape>();
        var structs = new List<TypeSymbol?>();
        var references = new List<bool>();
        var inline = new List<bool>();
        var words = new List<int>();
        int size = 1;
        var indices = new Dictionary<FieldSymbol, int>();
        if (!Laying.Add(type))
        {
            throw new InvalidOperationException($"struct '{type.QualifiedName}' contains itself by value");
        }

        // Base first, so a base's indices are valid through a derived instance — code compiled
        // against the base would otherwise read the wrong field through a derived one. Each level
        // carries the arguments IT was given: a generic base reached through a derived instantiation
        // still has its own parameters, and reading its fields against the derived type's list lays
        // them out as whatever that type happened to put first.
        try
        {
            foreach ((TypeSymbol definition, IReadOnlyList<ASLType> arguments) in Chain(type).Reverse())
            {
                foreach (FieldSymbol field in definition.Members.OfType<FieldSymbol>())
                {
                    if (field.IsStatic || indices.ContainsKey(field))
                    {
                        continue;
                    }

                    ASLType resolved = Resolve(field.Type, definition, arguments);
                    indices[field] = shapes.Count;
                    shapes.Add(Widths.ShapeOf(BytecodeType.Of(resolved)));

                    // A type parameter given a generic struct (`Two<int, Two<Vec, int>>`): that struct, its own arguments
                    // known, so the structs in it are there from the start
                    structs.Add(Bytecode.Layout.StructOf(resolved) is { } held && field.Type is TypeParameterType
                        ? ((AggregateType)resolved).Constructed ?? held
                        : Bytecode.Layout.StructOf(resolved));
                    references.Add(BytecodeType.Of(resolved).Kind == BytecodeTypeKind.Ptr && Bytecode.Layout.StructOf(resolved) is null);
                    TypeSymbol? plain = PlainStruct(field.Type);
                    inline.Add(plain is not null);
                    words.Add(size);
                    size += plain is null ? 1 : Of(plain).Size - 1;
                }
            }
        }
        finally
        {
            Laying.Remove(type);
        }

        // Anything else holds its plain structs as memory does, in whole words
        bool isPlain = MayBePlain(type) && size - 1 <= LargestPlain && !structs.Where((held, i) => held is not null && !inline[i]).Any();
        if (!isPlain)
        {
            size = 1;
            for (int i = 0; i < words.Count; i++)
            {
                words[i] = size;
                size += inline[i] ? ForgeCells.WordsOf(Of(structs[i]!).Bytes) : 1;
            }
        }

        var layout = new RuntimeLayout(shapes, structs, references, inline, words, size, indices) { _isPlain = isPlain };
        if (isPlain) layout.Pack();
        Cache[type] = layout;
        return layout;
    }

    // Places a plain struct's fields as C# does: in order, each at a multiple of what it takes
    private void Pack()
    {
        int end = 0;
        _alignment = 1;
        for (int i = 0; i < Places.Length; i++)
        {
            ForgeCell cell = References[i] || Inline[i] ? ForgeCell.Word : CellOf(Shapes[i]);
            RuntimeLayout? held = Inline[i] ? Of(StructFields[i]!) : null;
            int alignment = held?._alignment ?? ForgeCells.SizeOf(cell);
            end = Aligned(end, alignment);
            Places[i] = ForgeCells.Place(sizeof(ulong) + end, cell);
            end += held?.Bytes ?? ForgeCells.SizeOf(cell);
            _alignment = Math.Max(_alignment, alignment);
        }

        Bytes = Aligned(end, _alignment);
    }

    private static int Aligned(int at, int alignment) => (at + alignment - 1) / alignment * alignment;

    private static ForgeCell CellOf(FieldShape shape) => shape.Width switch
    {
        1 => ForgeCell.Byte,
        4 => shape.IsFloat ? ForgeCell.Single : ForgeCell.Int,
        _ => ForgeCell.Word,
    };

    /// <summary>Every value of a plain struct, those of the structs in it among them, in the order a frame has them: the
    /// place each is at in memory.</summary>
    internal IEnumerable<int> Values()
    {
        for (int i = 0; i < Places.Length; i++)
        {
            if (!Inline[i])
            {
                yield return Places[i];
                continue;
            }

            int inside = ForgeCells.OffsetOf(Places[i]) - sizeof(ulong);
            foreach (int place in Of(StructFields[i]!).Values())
            {
                yield return ForgeCells.Place(inside + ForgeCells.OffsetOf(place), ForgeCells.CellOf(place));
            }
        }
    }

    /// <summary>Where one field sits, wherever in the chain it was declared.</summary>
    /// <param name="type">The instance's type.</param>
    /// <param name="field">The field.</param>
    /// <returns>Its index, or -1 when the type does not have it.</returns>
    public static int IndexOf(TypeSymbol? type, FieldSymbol field)
        => type is not null && Of(type).Indices.TryGetValue(field, out int index) ? index : -1;

    /// <summary>Forgets every cached layout.</summary>
    /// <remarks>For a second compilation in one process, whose symbols are different objects.</remarks>
    public static void Clear() => Cache.Clear();

    /// <summary>Each type in the chain, with what its own parameters were given.</summary>
    private static IEnumerable<(TypeSymbol Definition, IReadOnlyList<ASLType> Arguments)> Chain(
        TypeSymbol type)
    {
        TypeSymbol? definition = type.InstantiatedFrom ?? type;
        IReadOnlyList<ASLType> arguments = type.TypeArguments;

        while (definition is not null)
        {
            yield return (definition, arguments);

            if (definition.BaseType is not AggregateType baseType)
            {
                yield break;
            }

            arguments = baseType.TypeArguments;
            definition = baseType.Definition;
        }
    }

    /// <summary>
    /// A field's type as this level has it, to the depth a width depends on.
    /// </summary>
    /// <remarks>
    /// Only the top level is resolved, and that is enough: a field declared as a bare parameter is
    /// whatever that parameter turned out to be, and everything else — an array of it, a nullable of
    /// it, an aggregate over it — is a reference however the arguments came out. Going deeper would
    /// mean interning types from a runtime that has no compilation to intern them into.
    /// </remarks>
    internal static ASLType Resolve(
        ASLType declared, TypeSymbol definition, IReadOnlyList<ASLType> arguments)
    {
        if (declared is not TypeParameterType parameter || arguments.Count == 0)
        {
            return declared;
        }

        int index = 0;
        while (index < definition.TypeParameters.Count
            && !ReferenceEquals(definition.TypeParameters[index], parameter.Symbol))
        {
            index++;
        }

        return index < arguments.Count ? arguments[index] : declared;
    }
}
