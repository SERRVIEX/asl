#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

/// <summary>What kind of type something is.</summary>
/// <remarks>
/// The primitives are contiguous so that "is this a primitive" is a range test rather than a list.
/// <see cref="Error"/> exists so a failed lookup produces a type rather than a null: everything
/// downstream can carry on and report its own problems instead of guarding every access, and one
/// unresolved name yields one diagnostic rather than a cascade.
/// </remarks>
public enum TypeKind : byte
{
    /// <summary>Something that did not resolve. Absorbs further errors silently.</summary>
    Error,

    /// <summary>No value at all.</summary>
    Void,

    /// <summary>True or false.</summary>
    Bool,

    /// <summary>An unsigned eight-bit integer.</summary>
    Byte,

    /// <summary>A signed thirty-two-bit integer.</summary>
    Int,

    /// <summary>A signed sixty-four-bit integer.</summary>
    Long,

    /// <summary>A thirty-two-bit real.</summary>
    Float,

    /// <summary>A sixty-four-bit real.</summary>
    Double,

    /// <summary>A single code point.</summary>
    Char,

    /// <summary>Text.</summary>
    String,

    /// <summary>Anything, decided at run time.</summary>
    Any,

    /// <summary>The type of the null literal, which converts to any reference type.</summary>
    Null,

    /// <summary>A class, struct, interface, enum or delegate.</summary>
    Aggregate,

    /// <summary>A generic parameter, standing for whatever it is instantiated with.</summary>
    TypeParameter,

    /// <summary>An array.</summary>
    Array,

    /// <summary>A value type that may also be null.</summary>
    Nullable,
}

/// <summary>A type.</summary>
public abstract class ASLType
{
    /// <summary>Which kind of type this is.</summary>
    public TypeKind Kind { get; }

    /// <summary>True when this stands for something that did not resolve.</summary>
    public bool IsError => Kind == TypeKind.Error;

    /// <summary>True when there is no value.</summary>
    public bool IsVoid => Kind == TypeKind.Void;

    /// <summary>True when this is one of the built-in types.</summary>
    public bool IsPrimitive => Kind >= TypeKind.Void && Kind <= TypeKind.Any;

    /// <summary>True when this is the type of the null literal.</summary>
    public bool IsNull => Kind == TypeKind.Null;

    /// <summary>True when arithmetic applies.</summary>
    public bool IsNumeric => Kind is TypeKind.Byte or TypeKind.Int or TypeKind.Long
        or TypeKind.Float or TypeKind.Double;

    /// <summary>True when the value is a whole number.</summary>
    /// <remarks>
    /// <c>char</c> counts, because it is a code point and the language lets it be done arithmetic
    /// on. <c>bool</c> does not, which is what stops <c>true + 1</c>.
    /// </remarks>
    public bool IsIntegral => Kind is TypeKind.Byte or TypeKind.Int or TypeKind.Long or TypeKind.Char;

    /// <summary>True when the value has a fractional part.</summary>
    public bool IsFloatingPoint => Kind is TypeKind.Float or TypeKind.Double;

    /// <summary>True when the value is copied rather than referenced.</summary>
    /// <remarks>
    /// The machine types and nothing else. <c>string</c> and <c>any</c> are references
    /// even though they sit in the primitive range, and a nullable is one too — it holds null, which
    /// is the definition. <c>void</c> and the error type are neither, and the callers that care ask
    /// about those first.
    /// </remarks>
    public virtual bool IsValueType => Kind is TypeKind.Bool or TypeKind.Byte or TypeKind.Int
        or TypeKind.Long or TypeKind.Float or TypeKind.Double or TypeKind.Char;

    /// <summary>True when the value is a reference, and so may be null.</summary>
    public bool IsReferenceType => !IsValueType && !IsVoid && !IsError;

    /// <summary>Creates a type.</summary>
    /// <param name="kind">Which kind it is.</param>
    protected ASLType(TypeKind kind) => Kind = kind;

    /// <inheritdoc/>
    public abstract override string ToString();
}

/// <summary>One of the built-in types.</summary>
public sealed class PrimitiveType : ASLType
{
    private readonly string _name;

    /// <summary>Creates a primitive.</summary>
    /// <param name="kind">Which one.</param>
    /// <param name="name">What to call it.</param>
    public PrimitiveType(TypeKind kind, string name)
        : base(kind) => _name = name;

    /// <inheritdoc/>
    public override string ToString() => _name;
}

/// <summary>A class, struct, interface, enum or delegate, possibly with type arguments applied.</summary>
public sealed class AggregateType : ASLType
{
    /// <summary>The declaration this is an instance of.</summary>
    public TypeSymbol Definition { get; }

    /// <summary>The type arguments applied, or empty when there are none.</summary>
    public IReadOnlyList<ASLType> TypeArguments { get; }

    /// <summary>The type made from the definition for these arguments, once it is: what an object of it is laid out as.</summary>
    internal TypeSymbol? Constructed { get; set; }

    /// <summary>True when type arguments were applied.</summary>
    public bool IsGenericInstance => TypeArguments.Count > 0;

    /// <inheritdoc/>
    public override bool IsValueType
        => Definition.AggregateKind is AggregateKind.Struct or AggregateKind.Enum;

    /// <summary>Creates an aggregate type.</summary>
    /// <param name="definition">The symbol it was declared as.</param>
    /// <param name="typeArguments">What its type parameters were given, or empty.</param>
    public AggregateType(TypeSymbol definition, IReadOnlyList<ASLType> typeArguments)
        : base(TypeKind.Aggregate)
    {
        Definition = definition;
        TypeArguments = typeArguments;
    }

    /// <inheritdoc/>
    public override string ToString() => TypeArguments.Count == 0
        ? Definition.Name
        : $"{Definition.Name}<{string.Join(", ", TypeArguments)}>";
}

/// <summary>A generic parameter, standing for whatever it is instantiated with.</summary>
public sealed class TypeParameterType : ASLType
{
    /// <summary>The parameter this stands for.</summary>
    public TypeParameterSymbol Symbol { get; }

    /// <inheritdoc/>
    /// <remarks>
    /// Assumed to be a reference type unless constrained to a struct. Anything else would have the
    /// generic code generated differently depending on a fact it does not know.
    /// </remarks>
    public override bool IsValueType => false;

    /// <summary>Creates a type parameter's type.</summary>
    /// <param name="symbol">The parameter.</param>
    public TypeParameterType(TypeParameterSymbol symbol)
        : base(TypeKind.TypeParameter) => Symbol = symbol;

    /// <inheritdoc/>
    public override string ToString() => Symbol.Name;
}

/// <summary>An array.</summary>
public sealed class ArrayType : ASLType
{
    /// <summary>What the array holds.</summary>
    public ASLType Element { get; }

    /// <summary>For a tuple (<c>[int, string]</c>), each item's type; null for any other array.</summary>
    public IReadOnlyList<ASLType>? Items { get; }

    /// <summary>How many dimensions it has.</summary>
    public int Rank { get; }

    /// <inheritdoc/>
    public override bool IsValueType => false;

    /// <summary>Creates an array type.</summary>
    /// <param name="element">What it holds.</param>
    /// <param name="rank">How many dimensions.</param>
    public ArrayType(ASLType element, int rank)
        : base(TypeKind.Array)
    {
        Element = element;
        Rank = rank;
    }

    /// <summary>Creates a tuple type: an array of a known length whose every item has a type of its own.</summary>
    /// <param name="items">Each item's type.</param>
    /// <param name="element">What it holds as an array: the items' union.</param>
    public ArrayType(IReadOnlyList<ASLType> items, ASLType element)
        : this(element, 1)
    {
        Items = items;
    }

    /// <inheritdoc/>
    public override string ToString() => Items is not null ? "[" + string.Join(", ", Items) + "]"
        : (Element is UnionType ? "(" + Element + ")" : Element.ToString()) + "[" + new string(',', Rank - 1) + "]";
}

/// <summary>A value type that may also hold null.</summary>
public sealed class NullableType : ASLType
{
    /// <summary>The type that may be absent.</summary>
    public ASLType Element { get; }

    /// <inheritdoc/>
    public override bool IsValueType => true;

    /// <summary>Creates a nullable type.</summary>
    /// <param name="element">The type that may be absent.</param>
    public NullableType(ASLType element)
        : base(TypeKind.Nullable) => Element = element;

    /// <inheritdoc/>
    public override string ToString() => Element + "?";
}

/// <summary>
/// A literal as a type: <c>"row"</c>, <c>12</c>, <c>true</c> — its value's type that holds only that value.
/// It is held as that type (a string, an int...): nothing changes at run time, only what may be given to it.
/// </summary>
public sealed class LiteralType : ASLType
{
    /// <summary>The type its value is.</summary>
    public ASLType Base { get; }

    /// <summary>The value: a string, a long, a double or a bool.</summary>
    public object Value { get; }

    /// <summary>How it is written.</summary>
    public string Text { get; }

    /// <summary>Creates a literal type.</summary>
    /// <param name="based">The type its value is (string, int, double, bool).</param>
    /// <param name="value">The value: a string, a long, a double or a bool.</param>
    /// <param name="text">How it is written.</param>
    public LiteralType(ASLType based, object value, string text)
        : base(based.Kind)
    {
        Base = based;
        Value = value;
        Text = text;
    }

    /// <inheritdoc/>
    public override string ToString() => Text;
}

/// <summary>
/// One of several types, a union: <c>"row" | "column"</c>, <c>string | int</c>. Held as what all of them are
/// (a string for a union of strings) or, when they differ, as <c>any</c>; what may be given to it is any of its members,
/// and it is used as one of them once it is known to be (<c>is</c>, <c>==</c>).
/// </summary>
public sealed class UnionType : ASLType
{
    /// <summary>Its members.</summary>
    public IReadOnlyList<ASLType> Members { get; }

    /// <summary>Creates a union.</summary>
    /// <param name="members">Its members, none a union, none twice.</param>
    /// <param name="held">The kind it is held as.</param>
    public UnionType(IReadOnlyList<ASLType> members, TypeKind held)
        : base(held) => Members = members;

    /// <inheritdoc/>
    public override string ToString() => string.Join(" | ", Members);
}

/// <summary>
/// An object of fields named when it runs, each of one type: <c>Record&lt;string, int&gt;</c>, <c>{ [key: string]: int }</c>,
/// as TypeScript's. Held as an <c>any</c> (a loose object, JSON's); read by a key it gives the value type, written it takes
/// one.
/// </summary>
public sealed class RecordType : ASLType
{
    /// <summary>What it is keyed by.</summary>
    public ASLType Key { get; }

    /// <summary>What each field holds.</summary>
    public ASLType Value { get; }

    /// <summary>Creates a record type.</summary>
    /// <param name="key">What it is keyed by: string, or a union of texts.</param>
    /// <param name="value">What each field holds.</param>
    public RecordType(ASLType key, ASLType value)
        : base(TypeKind.Any)
    {
        Key = key;
        Value = value;
    }

    /// <inheritdoc/>
    public override string ToString() => $"Record<{Key}, {Value}>";
}

/// <summary>Creates types, and hands back the same instance for the same type.</summary>
/// <remarks>
/// <para>
/// Interning is what lets the rest of the compiler compare types by reference. Without it every
/// comparison would be a structural walk, and <c>List&lt;int&gt;</c> written in two files would be
/// two types that are equal but not the same — which is exactly the bug that makes an overload
/// resolve differently depending on where it was called from.
/// </para>
/// <para>
/// The primitives are made once at construction, so the common case is a field read.
/// </para>
/// </remarks>
public sealed class TypeSystem
{
    private readonly Dictionary<TypeKey, AggregateType> _aggregates = [];
    private readonly Dictionary<string, LiteralType> _literals = [];
    // By how they are written, then by the very types: two scripts' `Circle | Square` are written alike, of different types
    private readonly Dictionary<string, List<UnionType>> _unions = [];

    private readonly Dictionary<TypeParameterSymbol, TypeParameterType> _parameters = [];
    private readonly Dictionary<(ASLType, int), ArrayType> _arrays = [];
    private readonly List<ArrayType> _tuples = [];
    private readonly Dictionary<ASLType, NullableType> _nullables = [];
    private readonly Dictionary<(ASLType, ASLType), RecordType> _records = [];
    private readonly PrimitiveType[] _primitives;

    /// <summary>Creates a type system with its primitives ready.</summary>
    public TypeSystem()
    {
        _primitives = new PrimitiveType[(int)TypeKind.Nullable + 1];
        foreach ((TypeKind kind, string name) in new[]
        {
            (TypeKind.Error, "<error>"),
            (TypeKind.Void, "void"),
            (TypeKind.Bool, "bool"),
            (TypeKind.Byte, "byte"),
            (TypeKind.Int, "int"),
            (TypeKind.Long, "long"),
            (TypeKind.Float, "float"),
            (TypeKind.Double, "double"),
            (TypeKind.Char, "char"),
            (TypeKind.String, "string"),
            (TypeKind.Any, "any"),
            (TypeKind.Null, "null"),
        })
        {
            _primitives[(int)kind] = new PrimitiveType(kind, name);
        }

        Object = new PrimitiveType(TypeKind.Any, "object");
    }

    /// <summary>
    /// Anything, <c>object</c>: held as <c>any</c> is, but nothing of it is used until it is known what it
    /// is (<c>if (value is Card card)</c>, <c>(Card)value</c>).
    /// </summary>
    public ASLType Object { get; }

    /// <summary>The type of something that did not resolve.</summary>
    public ASLType Error => _primitives[(int)TypeKind.Error];

    /// <summary>The absence of a value.</summary>
    public ASLType Void => _primitives[(int)TypeKind.Void];

    /// <summary>True or false.</summary>
    public ASLType Bool => _primitives[(int)TypeKind.Bool];

    /// <summary>An unsigned eight-bit integer.</summary>
    public ASLType Byte => _primitives[(int)TypeKind.Byte];

    /// <summary>A signed thirty-two-bit integer.</summary>
    public ASLType Int => _primitives[(int)TypeKind.Int];

    /// <summary>A signed sixty-four-bit integer.</summary>
    public ASLType Long => _primitives[(int)TypeKind.Long];

    /// <summary>A thirty-two-bit real.</summary>
    public ASLType Float => _primitives[(int)TypeKind.Float];

    /// <summary>A sixty-four-bit real.</summary>
    public ASLType Double => _primitives[(int)TypeKind.Double];

    /// <summary>A single code point.</summary>
    public ASLType Char => _primitives[(int)TypeKind.Char];

    /// <summary>Text.</summary>
    public ASLType String => _primitives[(int)TypeKind.String];

    /// <summary>Anything, decided at run time.</summary>
    public ASLType Any => _primitives[(int)TypeKind.Any];

    /// <summary>The type of the null literal.</summary>
    public ASLType Null => _primitives[(int)TypeKind.Null];

    /// <summary>Forgets every interned type made of a script's classes, once the script is gone.</summary>
    /// <param name="owned">The script's classes.</param>
    public void Forget(Owned owned)
    {
        ArgumentNullException.ThrowIfNull(owned);
        foreach (TypeKey key in _aggregates.Where(e => owned.Mentions(e.Value)).Select(e => e.Key).ToList())
        {
            _aggregates.Remove(key);
        }

        foreach (TypeParameterSymbol key in _parameters.Where(e => owned.Mentions(e.Value)).Select(e => e.Key).ToList())
        {
            _parameters.Remove(key);
        }

        foreach ((ASLType, int) key in _arrays.Where(e => owned.Mentions(e.Value)).Select(e => e.Key).ToList())
        {
            _arrays.Remove(key);
        }

        _tuples.RemoveAll(owned.Mentions);

        foreach (ASLType key in _nullables.Where(e => owned.Mentions(e.Value)).Select(e => e.Key).ToList())
        {
            _nullables.Remove(key);
        }

        foreach (List<UnionType> alike in _unions.Values)
        {
            alike.RemoveAll(owned.Mentions);
        }

        foreach ((ASLType, ASLType) key in _records.Where(e => owned.Mentions(e.Value)).Select(e => e.Key).ToList())
        {
            _records.Remove(key);
        }
    }

    /// <summary>The built-in type of a kind (string, int...).</summary>
    public ASLType PrimitiveOf(TypeKind kind) => _primitives[(int)kind];

    /// <summary>The primitive for a kind.</summary>
    /// <param name="kind">Which one.</param>
    /// <returns>The type, or <see cref="Error"/> when the kind is not a primitive.</returns>
    public ASLType Primitive(TypeKind kind)
        => (int)kind < _primitives.Length && _primitives[(int)kind] is { } type ? type : Error;

    /// <summary>An aggregate, with type arguments applied.</summary>
    /// <param name="definition">The declaration.</param>
    /// <param name="typeArguments">The arguments, or empty.</param>
    /// <returns>The interned type.</returns>
    /// <remarks>
    /// Keyed on the argument <b>objects</b>, never on what they print as. Two type parameters are
    /// both spelled <c>T</c> whenever a generic method sits inside a generic type or one generic
    /// calls another, so a key built from names silently hands back the wrong instantiation — and
    /// since every later comparison is by reference, what comes out is
    /// <c>cannot convert 'T' to 'T'</c>.
    /// </remarks>
    public AggregateType Aggregate(TypeSymbol definition, IReadOnlyList<ASLType>? typeArguments = null)
    {
        IReadOnlyList<ASLType> arguments = typeArguments ?? [];
        var key = new TypeKey(definition, [.. arguments]);

        if (!_aggregates.TryGetValue(key, out AggregateType? type))
        {
            type = new AggregateType(definition, arguments);
            _aggregates[key] = type;
        }

        return type;
    }

    /// <summary>The type a declaration is, seen from inside itself.</summary>
    /// <param name="definition">The declaration.</param>
    /// <returns>The aggregate with its own parameters as its arguments.</returns>
    /// <remarks>
    /// <c>Counter&lt;T&gt;</c> and not the bare <c>Counter</c>. Inside a generic, its own name means
    /// itself with the parameters it is being compiled for — <c>Context.s_next</c> written inside
    /// <c>Context&lt;T&gt;</c> reaches that T's statics — and the same is true of <c>self</c>, whose
    /// members are typed in terms of those parameters.
    /// </remarks>
    public AggregateType SelfType(TypeSymbol definition)
    {
        ArgumentNullException.ThrowIfNull(definition);

        // An instantiation IS a closed type; asking for it at its own parameters would hand back the
        // open one it was made from.
        return definition.ConstructedSelf
            ?? Aggregate(definition, [.. definition.TypeParameters.Select(Parameter)]);
    }

    /// <summary>The type standing for a generic parameter.</summary>
    /// <param name="symbol">The parameter.</param>
    /// <returns>The interned type.</returns>
    public TypeParameterType Parameter(TypeParameterSymbol symbol)
    {
        if (!_parameters.TryGetValue(symbol, out TypeParameterType? type))
        {
            type = new TypeParameterType(symbol);
            _parameters[symbol] = type;
        }

        return type;
    }

    /// <summary>A tuple type (<c>[int, string]</c>), interned: an array of the items' union, each item's type known.</summary>
    public ArrayType Tuple(IReadOnlyList<ASLType> items)
    {
        if (_tuples.Find(t => t.Items!.SequenceEqual(items, ReferenceEqualityComparer.Instance)) is { } known) return known;
        var made = new ArrayType([.. items], items.Count == 0 ? Any : Union(items));
        _tuples.Add(made);
        return made;
    }

    /// <summary>An array type.</summary>
    /// <param name="element">What it holds.</param>
    /// <param name="rank">How many dimensions.</param>
    /// <returns>The interned type.</returns>
    public ArrayType Array(ASLType element, int rank = 1)
    {
        (ASLType element, int rank) key = (element, rank);
        if (!_arrays.TryGetValue(key, out ArrayType? type))
        {
            type = new ArrayType(element, rank);
            _arrays[key] = type;
        }

        return type;
    }

    /// <summary>A literal type, interned: one object for each literal, so they compare by reference.</summary>
    public ASLType Literal(ASLType based, object value, string text)
    {
        string key = based.Kind + ":" + text;
        if (!_literals.TryGetValue(key, out LiteralType? type))
        {
            type = new LiteralType(based, value, text);
            _literals[key] = type;
        }

        return type;
    }

    /// <summary>
    /// A union of types, interned: nested unions flattened and repeats dropped; one member is that member; with
    /// <c>null</c> and one other it is that one, nullable. Held as its members' kind when they share one, else as any.
    /// </summary>
    public ASLType Union(IEnumerable<ASLType> types)
    {
        var members = new List<ASLType>();
        foreach (ASLType type in types)
        {
            foreach (ASLType member in type is UnionType union ? union.Members : [type])
            {
                if (member.IsError) return member;
                if (!members.Contains(member)) members.Add(member);
            }
        }

        bool hasNull = members.Remove(Null);
        if (members.Count == 0) return Null;
        if (members.Count == 1) return hasNull ? Nullable(members[0]) : members[0];

        // What they all are underneath (a literal is its base): held as that, or as any
        TypeKind first = members[0].Kind;
        TypeKind held = members.All(m => m.Kind == first && (m is LiteralType || m is PrimitiveType)) && first != TypeKind.Any ? first : TypeKind.Any;
        if (hasNull && members.Any(m => m.IsValueType)) held = TypeKind.Any;
        if (hasNull) members.Add(Null);
        string key = string.Join(" | ", members);
        if (!_unions.TryGetValue(key, out List<UnionType>? alike))
        {
            alike = [];
            _unions[key] = alike;
        }

        if (alike.Find(u => u.Members.SequenceEqual(members, ReferenceEqualityComparer.Instance)) is { } known)
        {
            return known;
        }

        var made = new UnionType(members, held);
        alike.Add(made);
        return made;
    }

    /// <summary>A record type (<c>Record&lt;string, int&gt;</c>), interned.</summary>
    /// <param name="key">What it is keyed by.</param>
    /// <param name="value">What each field holds.</param>
    /// <returns>The interned type.</returns>
    public RecordType Record(ASLType key, ASLType value)
    {
        if (!_records.TryGetValue((key, value), out RecordType? type))
        {
            type = new RecordType(key, value);
            _records[(key, value)] = type;
        }

        return type;
    }

    /// <summary>
    /// A nullable type, or the element itself when it is already a reference.
    /// </summary>
    /// <remarks>
    /// A reference type can already be null, so wrapping one would create a second way to spell the
    /// same thing and make two types that are equal but not the same.
    /// </remarks>
    /// <param name="element">The type that may be absent.</param>
    /// <returns>The interned type.</returns>
    public ASLType Nullable(ASLType element)
    {
        if (!element.IsValueType || element is NullableType)
        {
            return element;
        }

        if (!_nullables.TryGetValue(element, out NullableType? type))
        {
            type = new NullableType(element);
            _nullables[element] = type;
        }

        return type;
    }

    /// <summary>
    /// Replaces type parameters with the arguments a generic instance was given.
    /// </summary>
    /// <remarks>
    /// Substitution walks the type rather than the declaration, so a field of type
    /// <c>List&lt;T&gt;[]</c> in a <c>Box&lt;int&gt;</c> comes out as <c>List&lt;int&gt;[]</c>
    /// without the field's declaration knowing anything about instantiation.
    /// </remarks>
    /// <param name="type">The type to substitute in.</param>
    /// <param name="arguments">The arguments, positionally.</param>
    /// <returns>The substituted type.</returns>
    public ASLType Substitute(ASLType type, IReadOnlyList<ASLType> arguments)
    {
        if (arguments.Count == 0)
        {
            return type;
        }

        switch (type)
        {
            // A parameter belonging to a METHOD is not touched. It shares the ordinal space with the
            // type's, so substituting it here would replace a method's own `T` with whatever the
            // receiver was given for its first parameter — silently, and only for generic methods on
            // generic types. Those are settled by SubstituteMethod, keyed by symbol.
            case TypeParameterType parameter when parameter.Symbol.Container is not MethodSymbol:
                {
                    int index = parameter.Symbol.Ordinal;
                    return index >= 0 && index < arguments.Count ? arguments[index] : type;
                }

            case ArrayType array:
                {
                    ASLType element = Substitute(array.Element, arguments);
                    return ReferenceEquals(element, array.Element) ? type : Array(element, array.Rank);
                }

            case NullableType nullable:
                {
                    ASLType element = Substitute(nullable.Element, arguments);
                    return ReferenceEquals(element, nullable.Element) ? type : Nullable(element);
                }

            case RecordType record:
                {
                    ASLType key = Substitute(record.Key, arguments), value = Substitute(record.Value, arguments);
                    return ReferenceEquals(key, record.Key) && ReferenceEquals(value, record.Value) ? type : Record(key, value);
                }

            case AggregateType aggregate when aggregate.TypeArguments.Count > 0:
                {
                    var substituted = new ASLType[aggregate.TypeArguments.Count];
                    bool changed = false;

                    for (int i = 0; i < substituted.Length; i++)
                    {
                        substituted[i] = Substitute(aggregate.TypeArguments[i], arguments);
                        changed |= !ReferenceEquals(substituted[i], aggregate.TypeArguments[i]);
                    }

                    return changed ? Aggregate(aggregate.Definition, substituted) : type;
                }

            default:
                return type;
        }
    }

    /// <summary>Replaces a method's own type parameters with what one call inferred for them.</summary>
    /// <param name="type">The type to substitute in.</param>
    /// <param name="bindings">What each parameter was inferred to be.</param>
    /// <returns>The substituted type.</returns>
    /// <remarks>
    /// Keyed by symbol rather than by position, because a generic method on a generic type has two
    /// parameter lists in scope at once and only the symbol tells them apart. Without this every
    /// generic method is inapplicable to every call — <c>T</c> converts from nothing.
    /// </remarks>
    public ASLType SubstituteMethod(ASLType type, IReadOnlyDictionary<TypeParameterSymbol, ASLType> bindings)
    {
        if (bindings.Count == 0)
        {
            return type;
        }

        switch (type)
        {
            case TypeParameterType parameter:
                return bindings.TryGetValue(parameter.Symbol, out ASLType? bound) ? bound : type;

            case ArrayType array:
                {
                    ASLType element = SubstituteMethod(array.Element, bindings);
                    return ReferenceEquals(element, array.Element) ? type : Array(element, array.Rank);
                }

            case NullableType nullable:
                {
                    ASLType element = SubstituteMethod(nullable.Element, bindings);
                    return ReferenceEquals(element, nullable.Element) ? type : Nullable(element);
                }

            case RecordType record:
                {
                    ASLType key = SubstituteMethod(record.Key, bindings), value = SubstituteMethod(record.Value, bindings);
                    return ReferenceEquals(key, record.Key) && ReferenceEquals(value, record.Value) ? type : Record(key, value);
                }

            case AggregateType aggregate when aggregate.TypeArguments.Count > 0:
                {
                    var substituted = new ASLType[aggregate.TypeArguments.Count];
                    bool changed = false;

                    for (int i = 0; i < substituted.Length; i++)
                    {
                        substituted[i] = SubstituteMethod(aggregate.TypeArguments[i], bindings);
                        changed |= !ReferenceEquals(substituted[i], aggregate.TypeArguments[i]);
                    }

                    return changed ? Aggregate(aggregate.Definition, substituted) : type;
                }

            default:
                return type;
        }
    }

    /// <summary>One instantiation, as a dictionary key.</summary>
    /// <remarks>
    /// Its equality is the declaration plus the identity of each argument, which is the same equality
    /// every consumer of a type uses. A record would compare the array by reference and never hit.
    /// </remarks>
    private readonly struct TypeKey : IEquatable<TypeKey>
    {
        private readonly TypeSymbol _definition;
        private readonly ASLType[] _arguments;

        public TypeKey(TypeSymbol definition, ASLType[] arguments)
        {
            _definition = definition;
            _arguments = arguments;
        }

        public bool Equals(TypeKey other)
        {
            if (!ReferenceEquals(_definition, other._definition)
                || _arguments.Length != other._arguments.Length)
            {
                return false;
            }

            for (int i = 0; i < _arguments.Length; i++)
            {
                if (!ReferenceEquals(_arguments[i], other._arguments[i]))
                {
                    return false;
                }
            }

            return true;
        }

        public override bool Equals(object? obj) => obj is TypeKey other && Equals(other);

        public override int GetHashCode()
        {
            var hash = default(HashCode);
            hash.Add(_definition);
            foreach (ASLType argument in _arguments)
            {
                hash.Add(argument);
            }

            return hash.ToHashCode();
        }
    }
}
