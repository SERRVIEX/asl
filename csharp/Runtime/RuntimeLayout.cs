#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Runtime;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>Where a type's fields sit in one instance, and where its statics sit.</summary>
/// <remarks>
/// <para>
/// Indices rather than byte offsets. The packing the compiler computes exists to save memory in a
/// runtime that lays bytes out itself; here the platform does that, so what survives from the layout
/// is the part that is <em>observable</em> — the order, and the width each field narrows to.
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

    /// <summary>Whether any of them is one.</summary>
    /// <remarks>
    /// Asked before the walk rather than during it. Most types have no struct field at all, and for
    /// those the walk is a loop over every field of the type, on every allocation, to do nothing.
    /// </remarks>
    public bool HasStructFields { get; private set; }

    /// <summary>Which index each field has.</summary>
    public Dictionary<FieldSymbol, int> Indices { get; }

    private RuntimeLayout(
        FieldShape[] shapes, TypeSymbol?[] structFields, bool[] references, Dictionary<FieldSymbol, int> indices)
    {
        Shapes = shapes;
        StructFields = structFields;
        References = references;
        Indices = indices;
    }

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
        var indices = new Dictionary<FieldSymbol, int>();

        // Base first, so a base's indices are valid through a derived instance — code compiled
        // against the base would otherwise read the wrong field through a derived one. Each level
        // carries the arguments IT was given: a generic base reached through a derived instantiation
        // still has its own parameters, and reading its fields against the derived type's list lays
        // them out as whatever that type happened to put first.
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
                structs.Add(Bytecode.Layout.StructOf(resolved));
                references.Add(BytecodeType.Of(resolved).Kind == BytecodeTypeKind.Ptr && Bytecode.Layout.StructOf(resolved) is null);
            }
        }

        var layout = new RuntimeLayout([.. shapes], [.. structs], [.. references], indices)
        {
            HasStructFields = structs.Exists(nested => nested is not null),
        };

        Cache[type] = layout;
        return layout;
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
    private static ASLType Resolve(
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

/// <summary>Where a type's static fields live.</summary>
/// <remarks>
/// One block per type, made on first use. Statics are <b>not</b> inherited — they belong to the type
/// that declared them — so this is one type's fields and not a chain's.
/// </remarks>
public sealed class StaticBlock
{
    private readonly Dictionary<FieldSymbol, int> _indices = [];
    private readonly List<FieldShape> _shapes = [];
    private readonly Value[] _values;

    /// <summary>Whether the type's static initialiser has run.</summary>
    /// <remarks>
    /// Set before it runs, not after: a static initialiser that reaches its own type must find the
    /// block half-filled rather than start it again and recurse forever.
    /// </remarks>
    public bool Initialized { get; set; }

    /// <summary>Creates the block for one type.</summary>
    /// <param name="type">The type.</param>
    public StaticBlock(TypeSymbol type)
    {
        ArgumentNullException.ThrowIfNull(type);

        foreach (FieldSymbol field in type.Members.OfType<FieldSymbol>())
        {
            if (!field.IsStatic)
            {
                continue;
            }

            _indices[field] = _shapes.Count;
            _shapes.Add(Widths.ShapeOf(BytecodeType.Of(field.Type)));
        }

        _values = new Value[_shapes.Count];
    }

    /// <summary>Where one static sits, or -1.</summary>
    /// <param name="field">The field.</param>
    /// <returns>Its index.</returns>
    public int IndexOf(FieldSymbol field)
        => _indices.TryGetValue(field, out int index) ? index : -1;

    /// <summary>Reads one static by index.</summary>
    /// <param name="index">Where it sits.</param>
    /// <returns>Its value.</returns>
    public Value At(int index) => _values[index];

    /// <summary>Writes one static by index, narrowed to its declared width.</summary>
    /// <param name="index">Where it sits.</param>
    /// <param name="value">The value.</param>
    public void PutAt(int index, Value value) => _values[index] = Widths.Narrow(value, _shapes[index]);

    /// <summary>The location one static occupies, by index.</summary>
    /// <param name="index">Where it sits.</param>
    /// <returns>Somewhere that can be read and written.</returns>
    public Address AddressAt(int index) => new SlotAddress(_values, index);

    /// <summary>Reads one static.</summary>
    /// <param name="field">The field.</param>
    /// <returns>Its value.</returns>
    public Value Read(FieldSymbol field)
        => _indices.TryGetValue(field, out int index) ? _values[index] : default;

    /// <summary>Writes one static, narrowed to its declared width.</summary>
    /// <param name="field">The field.</param>
    /// <param name="value">The value.</param>
    public void Write(FieldSymbol field, Value value)
    {
        if (_indices.TryGetValue(field, out int index))
        {
            _values[index] = Widths.Narrow(value, _shapes[index]);
        }
    }

    /// <summary>The location one static occupies.</summary>
    /// <param name="field">The field.</param>
    /// <returns>Its address, or null when the type does not declare it.</returns>
    public Address? AddressOf(FieldSymbol field)
        => _indices.TryGetValue(field, out int index) ? new SlotAddress(_values, index) : null;
}
