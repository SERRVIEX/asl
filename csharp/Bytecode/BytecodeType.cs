#nullable enable
namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>The shapes a value can have once the language's types are behind it.</summary>
public enum BytecodeTypeKind : byte
{
    /// <summary>No value.</summary>
    Void,

    /// <summary>One bit, stored in a byte: a <c>bool</c>.</summary>
    I1,

    /// <summary>Eight bits.</summary>
    I8,

    /// <summary>Thirty-two bits.</summary>
    I32,

    /// <summary>Sixty-four bits.</summary>
    I64,

    /// <summary>Thirty-two-bit floating point.</summary>
    F32,

    /// <summary>Sixty-four-bit floating point.</summary>
    F64,

    /// <summary>A reference the collector follows.</summary>
    Ptr,

    /// <summary>A value type laid out from an aggregate.</summary>
    Struct,
}

/// <summary>The bytecode's own type lattice.</summary>
/// <remarks>
/// No user types reach here: generics are made concrete, an enum is its backing integer, and every
/// reference is one pointer shape. A backend that had to ask the language's type system what
/// something was would be two systems that can disagree — and the one that is wrong is always the
/// one the machine believes.
/// </remarks>
/// <param name="Kind">The shape.</param>
/// <param name="Aggregate">
/// What it points at or is laid out from, for printing and for the collector's map.
/// </param>
public readonly record struct BytecodeType(BytecodeTypeKind Kind, TypeSymbol? Aggregate = null)
{
    /// <summary>No value.</summary>
    public static BytecodeType Void => new(BytecodeTypeKind.Void);

    /// <summary>A <c>bool</c>.</summary>
    public static BytecodeType Bool => new(BytecodeTypeKind.I1);

    /// <summary>A thirty-two-bit integer.</summary>
    public static BytecodeType Int => new(BytecodeTypeKind.I32);

    /// <summary>A sixty-four-bit integer.</summary>
    public static BytecodeType Long => new(BytecodeTypeKind.I64);

    /// <summary>A sixty-four-bit float.</summary>
    public static BytecodeType Double => new(BytecodeTypeKind.F64);

    /// <summary>An untyped reference.</summary>
    public static BytecodeType Pointer => new(BytecodeTypeKind.Ptr);

    /// <summary>Whether there is no value.</summary>
    public bool IsVoid => Kind == BytecodeTypeKind.Void;

    /// <summary>Whether it is an integer of any width.</summary>
    public bool IsInteger => Kind is BytecodeTypeKind.I1 or BytecodeTypeKind.I8
        or BytecodeTypeKind.I32 or BytecodeTypeKind.I64;

    /// <summary>Whether it has a fractional part.</summary>
    public bool IsFloat => Kind is BytecodeTypeKind.F32 or BytecodeTypeKind.F64;

    /// <summary>Whether arithmetic applies.</summary>
    public bool IsNumeric => IsInteger || IsFloat;

    /// <summary>Whether it is a reference.</summary>
    public bool IsManagedPointer => Kind == BytecodeTypeKind.Ptr;

    /// <summary>
    /// Whether the collector has to follow it.
    /// </summary>
    /// <remarks>
    /// A struct counts, and that is a consequence of how this runtime represents one: a value is
    /// eight bytes, a struct is not, so a struct is held as a pointer to an object and copied at
    /// every value boundary. It is a value to the <em>language</em> and an object to the
    /// <em>collector</em>, and a collector that believed the language would free a live struct the
    /// first time one sat in a local. A backend that laid structs out inline would answer this
    /// differently, which is why it is a question about the representation and not about the type.
    /// </remarks>
    public bool IsTraced => Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct;

    /// <summary>How many bytes a value of this type occupies in a frame slot.</summary>
    /// <remarks>
    /// A slot is a byte address, so this is what says how much of it a load or a store touches. Get
    /// it wrong on a narrow store and the top half of a negative integer survives from whatever was
    /// there before.
    /// </remarks>
    public int Width => Kind switch
    {
        BytecodeTypeKind.Void => 0,
        BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => 1,
        BytecodeTypeKind.I32 or BytecodeTypeKind.F32 => 4,
        _ => 8,
    };

    /// <summary>The shape one language type takes.</summary>
    /// <param name="type">The language type.</param>
    /// <returns>Its bytecode type.</returns>
    /// <remarks>
    /// An enum arrives as its backing integer and a type parameter as a reference: by the time this
    /// runs, a generic has been made concrete, and anything still standing for a parameter is one the
    /// generator was told to treat as an object.
    /// </remarks>
    public static BytecodeType Of(ASLType? type) => type switch
    {
        null => Void,
        { Kind: TypeKind.Void or TypeKind.Error } => Void,
        { Kind: TypeKind.Bool } => new BytecodeType(BytecodeTypeKind.I1),
        { Kind: TypeKind.Byte } => new BytecodeType(BytecodeTypeKind.I8),
        { Kind: TypeKind.Int or TypeKind.Char } => new BytecodeType(BytecodeTypeKind.I32),
        { Kind: TypeKind.Long } => new BytecodeType(BytecodeTypeKind.I64),
        { Kind: TypeKind.Float } => new BytecodeType(BytecodeTypeKind.F32),
        { Kind: TypeKind.Double } => new BytecodeType(BytecodeTypeKind.F64),

        AggregateType { Definition: { AggregateKind: AggregateKind.Enum } enumeration } =>
            Of(enumeration.BackingType),

        AggregateType { Definition: { AggregateKind: AggregateKind.Struct } definition } =>
            new BytecodeType(BytecodeTypeKind.Struct, definition),

        AggregateType aggregate => new BytecodeType(BytecodeTypeKind.Ptr, aggregate.Definition),

        _ => Pointer,
    };

    /// <inheritdoc/>
    public override string ToString() => Kind switch
    {
        BytecodeTypeKind.Void => "void",
        BytecodeTypeKind.I1 => "i1",
        BytecodeTypeKind.I8 => "i8",
        BytecodeTypeKind.I32 => "i32",
        BytecodeTypeKind.I64 => "i64",
        BytecodeTypeKind.F32 => "f32",
        BytecodeTypeKind.F64 => "f64",
        BytecodeTypeKind.Struct => $"struct {Aggregate?.Name}",
        _ => Aggregate is null ? "ptr" : $"ptr {Aggregate.Name}",
    };
}
