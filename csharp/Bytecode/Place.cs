#nullable enable
namespace ASL.Bytecode;

using System.Collections.Generic;
using ASL.Semantics;

/// <summary>What sort of location an expression denotes.</summary>
public enum PlaceKind : byte
{
    /// <summary>Not a location — a call's result, a literal, an arithmetic result.</summary>
    None,

    /// <summary>A frame slot: a local, a parameter, or a captured variable's field address.</summary>
    Slot,

    /// <summary>An instance field, reached through a receiver.</summary>
    Field,

    /// <summary>A static field, which has no receiver at all.</summary>
    Static,

    /// <summary>An array element.</summary>
    Element,

    /// <summary>A user-defined indexer, where the store is a call.</summary>
    Indexer,

    /// <summary>A property, where the read and the write are each a call.</summary>
    Property,
}

/// <summary>
/// A location an expression denotes, with everything needed to reach it <b>already evaluated</b>.
/// </summary>
/// <remarks>
/// <para>
/// That last part is the point. A generator that re-walks an assignment's target to work out where to
/// store evaluates the receiver a second time: <c>items[Next()] = v</c> calls <c>Next()</c> twice, and
/// a compound assignment through a property does the same. Here the receiver and the index are
/// registers computed once, when the target expression was read, and the store just uses them.
/// </para>
/// <para>
/// A field and an array element keep their own store opcodes rather than an address plus a generic
/// store, because the collector's write barrier attaches to those two and to nothing else.
/// </para>
/// </remarks>
public readonly struct Place
{
    /// <summary>What sort of location it is.</summary>
    public PlaceKind Kind { get; }

    /// <summary>The receiver, the array or the slot address.</summary>
    public BytecodeOperand Base { get; }

    /// <summary>The subscript, for an element or an indexer.</summary>
    public BytecodeOperand Index { get; }

    /// <summary>The field, for a field or a static.</summary>
    public FieldSymbol? Field { get; }

    /// <summary>The method that reads, for an indexer or a property.</summary>
    public MethodSymbol? Getter { get; }

    /// <summary>The method that writes.</summary>
    /// <remarks>
    /// Kept beside the getter because a read and a write of <c>g[i]</c> call <em>different</em>
    /// methods, and the place is built before anyone knows which it will be.
    /// </remarks>
    public MethodSymbol? Setter { get; }

    /// <summary>
    /// Whether the expression had a receiver at all.
    /// </summary>
    /// <remarks>
    /// Not the same as whether it produced a register: a static reached through a type name has a
    /// target expression that generates nothing.
    /// </remarks>
    public bool HasBase { get; }

    /// <summary>Whether it denotes no location.</summary>
    public bool IsNone => Kind == PlaceKind.None;

    /// <summary>An indexer's indices after the first (<c>g[r, c]</c>'s <c>c</c>), passed after it.</summary>
    public IReadOnlyList<BytecodeOperand> MoreIndices { get; private init; } = [];

    private Place(
        PlaceKind kind,
        BytecodeOperand baseOperand,
        BytecodeOperand index,
        FieldSymbol? field,
        MethodSymbol? getter,
        MethodSymbol? setter,
        bool hasBase)
    {
        Kind = kind;
        Base = baseOperand;
        Index = index;
        Field = field;
        Getter = getter;
        Setter = setter;
        HasBase = hasBase;
    }

    /// <summary>A frame slot.</summary>
    /// <param name="address">Where the value lives.</param>
    /// <returns>The place.</returns>
    public static Place OfSlot(BytecodeOperand address)
        => new(PlaceKind.Slot, address, default, null, null, null, true);

    /// <summary>An instance field.</summary>
    /// <param name="receiver">The instance.</param>
    /// <param name="field">The field.</param>
    /// <returns>The place.</returns>
    public static Place OfField(BytecodeOperand receiver, FieldSymbol field)
        => new(PlaceKind.Field, receiver, default, field, null, null, true);

    /// <summary>A static field.</summary>
    /// <param name="field">The field.</param>
    /// <returns>The place.</returns>
    /// <remarks>
    /// No receiver, by construction. A static reached through a type name has a target expression
    /// that generates nothing, so deciding from the register whether there was a receiver gets it
    /// wrong exactly there; the field's own modifiers are the reliable answer.
    /// </remarks>
    public static Place OfStatic(FieldSymbol field)
        => new(PlaceKind.Static, default, default, field, null, null, false);

    /// <summary>An array element.</summary>
    /// <param name="array">The array.</param>
    /// <param name="index">The subscript.</param>
    /// <returns>The place.</returns>
    public static Place OfElement(BytecodeOperand array, BytecodeOperand index)
        => new(PlaceKind.Element, array, index, null, null, null, true);

    /// <summary>A user-defined indexer.</summary>
    /// <param name="receiver">The instance.</param>
    /// <param name="index">The subscript.</param>
    /// <param name="getter">The operator that reads.</param>
    /// <param name="setter">The operator that writes.</param>
    /// <param name="more">The subscripts after the first, for an indexer taking several.</param>
    /// <returns>The place.</returns>
    public static Place OfIndexer(
        BytecodeOperand receiver, BytecodeOperand index, MethodSymbol? getter, MethodSymbol? setter,
        IReadOnlyList<BytecodeOperand>? more = null)
        => new(PlaceKind.Indexer, receiver, index, null, getter, setter, true) { MoreIndices = more ?? [] };

    /// <summary>A property.</summary>
    /// <param name="receiver">The instance, if there is one.</param>
    /// <param name="getter">The accessor that reads.</param>
    /// <param name="setter">The accessor that writes.</param>
    /// <param name="hasReceiver">Whether it was reached through an instance.</param>
    /// <returns>The place.</returns>
    public static Place OfProperty(
        BytecodeOperand receiver, MethodSymbol? getter, MethodSymbol? setter, bool hasReceiver)
        => new(PlaceKind.Property, receiver, default, null, getter, setter, hasReceiver);
}
