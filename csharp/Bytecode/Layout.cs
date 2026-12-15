#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Where one field sits inside an object.</summary>
/// <param name="Offset">Its byte offset from the start.</param>
/// <param name="Width">
/// How many bytes it occupies, or 0 for a nested struct whose own layout says.
/// </param>
/// <param name="IsReference">Whether the collector must follow it.</param>
/// <param name="IsFloat">
/// Whether four bytes there are a <c>float</c> rather than an <c>int</c>. The bits do not say which,
/// and reading one as the other is a number that means nothing.
/// </param>
public readonly record struct FieldPlacement(int Offset, int Width, bool IsReference, bool IsFloat);

/// <summary>Where a type's fields live.</summary>
/// <remarks>
/// Every field used to cost eight bytes whatever it held, so four booleans cost thirty-two where they
/// should cost four. This is what a field costs when the compiler decides the layout rather than the
/// container: a width per type, packed widest-first so nothing is left with a hole in front of it.
/// </remarks>
public sealed class TypeLayout
{
    /// <summary>Where each field sits.</summary>
    public Dictionary<FieldSymbol, FieldPlacement> Fields { get; } = [];

    /// <summary>The byte offsets the collector traces.</summary>
    /// <remarks>
    /// Gathered once, so a scan is a walk over a short list rather than a test per field.
    /// </remarks>
    public List<int> ReferenceOffsets { get; } = [];

    /// <summary>How many bytes an instance takes.</summary>
    public int Size { get; set; }
}

/// <summary>Where one static field sits.</summary>
/// <param name="At">A byte offset into the data block, or a slot index into the reference block.</param>
/// <param name="Width">How many bytes it occupies.</param>
/// <param name="IsReference">Whether it lives in the reference block.</param>
/// <param name="IsFloat">Whether four bytes there are a float.</param>
/// <param name="Boxed">The struct this static holds, whose box occupies its reference slot.</param>
public readonly record struct StaticPlacement(
    int At, int Width, bool IsReference, bool IsFloat, TypeSymbol? Boxed = null);

/// <summary>Where a type's static fields live.</summary>
/// <remarks>
/// Two blocks, split by whether the collector has to look at the thing at all: one holds machine
/// values and is never scanned, the other holds references and is scanned whole as a flat array with
/// no question asked per field. That split is the point — the decision "does this trace" is made once,
/// here, instead of on every field at every collection. Asking it late is how a <c>static bool</c>
/// comes to be followed as an address.
/// </remarks>
public sealed class StaticLayout
{
    /// <summary>Where each static sits.</summary>
    public Dictionary<FieldSymbol, StaticPlacement> Fields { get; } = [];

    /// <summary>Reference slots that hold a boxed struct, and the struct in each.</summary>
    public List<(int Slot, TypeSymbol Struct)> Boxes { get; } = [];

    /// <summary>How many bytes the data block takes.</summary>
    public int DataSize { get; set; }

    /// <summary>How many slots the reference block takes.</summary>
    public int ReferenceCount { get; set; }
}

/// <summary>How types are laid out in memory.</summary>
public static class Layout
{
    private static readonly Dictionary<TypeSymbol, TypeLayout> Cache = [];

    /// <summary>Whether the collector must follow a value of this type.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it is a reference to trace.</returns>
    /// <remarks>
    /// Every aggregate except an enum and a struct, plus strings, arrays and <c>any</c>. Leaving one off
    /// this list leaves it out of every layout's reference offsets, so the collector never follows such a
    /// field and what it holds is freed while its owner still holds it.
    /// </remarks>
    public static bool TracesAsReference(ASLType? type) => type switch
    {
        null => false,
        { Kind: TypeKind.String or TypeKind.Any or TypeKind.Null or TypeKind.Array } => true,

        // `int?` is null or its value boxed: a reference, which `int` to `int?` boxes into and an
        // explicit `(int)` unboxes out of
        { Kind: TypeKind.Nullable } => true,

        // A bare `T` reaches here only in a generic type's own layout, which nothing allocates: every
        // object is made from an instantiation, whose fields are substituted before they get here.
        { Kind: TypeKind.TypeParameter } => false,

        // A class, an interface and a delegate are references. An enum is its backing value, and a
        // STRUCT is its fields stored where it sits — there is no object to follow, and what it holds
        // is traced through the layout of whatever contains it.
        AggregateType aggregate =>
            aggregate.Definition.AggregateKind is not (AggregateKind.Enum or AggregateKind.Struct),

        _ => false,
    };

    /// <summary>How many bytes a value of this type occupies inside an object.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its width.</returns>
    /// <remarks>
    /// A struct occupies its own layout, <b>inline</b> — that is what makes it a value type. A
    /// million three-component vectors in an array are twelve megabytes of triples rather than a
    /// million separate objects with a million headers. And a <c>float</c> IS four bytes: a float
    /// that computes at double precision is not a float, and the cost of pretending otherwise is a
    /// quarter of every mesh, particle system and transform buffer thrown away.
    /// </remarks>
    public static int WidthOf(ASLType? type)
    {
        if (StructOf(type) is { } nested)
        {
            return Of(nested).Size;
        }

        return type?.Kind switch
        {
            null => 8,
            TypeKind.Bool or TypeKind.Byte => 1,
            TypeKind.Char or TypeKind.Int or TypeKind.Float => 4,
            _ => 8,
        };
    }

    /// <summary>The struct a type names, or nothing.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The struct's declaration, or null.</returns>
    public static TypeSymbol? StructOf(ASLType? type)
        => type is AggregateType { Definition: { AggregateKind: AggregateKind.Struct } definition }
            ? definition
            : null;

    /// <summary>
    /// Whether a struct can live directly in an eight-byte value, with no heap object behind it.
    /// </summary>
    /// <param name="type">The struct.</param>
    /// <returns>Whether its bits ARE the value.</returns>
    /// <remarks>
    /// Two conditions, and both are what make it safe rather than merely small: it fits in eight
    /// bytes, so the bits are the value; and it holds no references, so the collector never has to
    /// look inside one.
    /// </remarks>
    public static bool IsScalarStruct(TypeSymbol? type)
    {
        if (type is not { AggregateKind: AggregateKind.Struct })
        {
            return false;
        }

        // Walked directly rather than through the layout, because the layout asks this question when
        // it sizes a field and the two would call each other forever.
        int bytes = 0;
        foreach (FieldSymbol field in type.Members.OfType<FieldSymbol>())
        {
            if (field.IsStatic)
            {
                continue;
            }

            // A reference inside would have to be traced, and a value with no object has nothing to
            // trace it through.
            if (TracesAsReference(field.Type))
            {
                return false;
            }

            bytes += WidthOf(field.Type);
            if (bytes > 8)
            {
                return false;
            }
        }

        return bytes is > 0 and <= 8;
    }

    /// <summary>Lays out one type's instance fields.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its layout.</returns>
    /// <remarks>
    /// Base class first, so a base's offsets are valid through a derived instance — code compiled
    /// against the base would otherwise read the wrong bytes through a derived one. Within one class,
    /// widest first: place the eight-byte fields, then the four-byte ones, then the single bytes.
    /// Declaration order is not preserved and does not need to be, because nothing outside the
    /// runtime can observe where a field sits.
    /// </remarks>
    public static TypeLayout Of(TypeSymbol type)
    {
        if (Cache.TryGetValue(type, out TypeLayout? cached))
        {
            return cached;
        }

        var layout = new TypeLayout();
        Cache[type] = layout;

        var chain = new List<TypeSymbol>();
        for (TypeSymbol? current = type; current is not null; current = current.BaseSymbol)
        {
            chain.Add(current);
        }

        int next = 0;
        for (int i = chain.Count - 1; i >= 0; i--)
        {
            next = Place(chain[i], layout, next);
        }

        // Rounded up to what the WIDEST member needs, so an array of these keeps every element
        // aligned — and no further. Rounding every struct to eight costs a three-float vector sixteen
        // bytes to hold twelve. a struct is aligned to its widest member.
        int alignment = 1;
        foreach (FieldPlacement placement in layout.Fields.Values)
        {
            int need = placement.Width == 0 ? 8 : placement.Width;
            alignment = System.Math.Max(alignment, need);
        }

        layout.Size = (next + alignment - 1) / alignment * alignment;
        return layout;
    }

    /// <summary>Lays out one type's static fields.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its static layout.</returns>
    /// <remarks>
    /// Statics are <b>not</b> inherited: they belong to the type that declared them, so this walks
    /// one type rather than a base chain. A struct static is boxed and its box goes in the reference
    /// block, so what it holds is traced by its own layout — the same code that traces every other
    /// object — rather than by a rule that exists only for statics.
    /// </remarks>
    public static StaticLayout StaticsOf(TypeSymbol type)
    {
        var layout = new StaticLayout();
        var declared = type.Members.OfType<FieldSymbol>().Where(f => f.IsStatic).ToList();

        // References first, so the two blocks are filled in one pass and the widest-first packing
        // below has only machine values left to sort.
        foreach (FieldSymbol field in declared)
        {
            TypeSymbol? nested = StructOf(field.Type);
            if (nested is null && !TracesAsReference(field.Type))
            {
                continue;
            }

            int slot = layout.ReferenceCount++;
            layout.Fields[field] = new StaticPlacement(slot, 8, true, false, nested);
            if (nested is not null)
            {
                layout.Boxes.Add((slot, nested));
            }
        }

        var plain = declared
            .Where(f => !layout.Fields.ContainsKey(f))
            .OrderByDescending(WidthOf)
            .ToList();

        int next = 0;
        foreach (FieldSymbol field in plain)
        {
            int width = WidthOf(field.Type);
            int align = width > 8 ? 8 : System.Math.Max(width, 1);
            next = (next + align - 1) / align * align;

            layout.Fields[field] = new StaticPlacement(
                next, System.Math.Min(width, 8), false, field.Type.Kind == TypeKind.Float);
            next += width;
        }

        layout.DataSize = next;
        return layout;
    }

    /// <summary>Forgets every cached layout.</summary>
    /// <remarks>For a second compilation in one process, whose symbols are different objects.</remarks>
    public static void Clear() => Cache.Clear();

    /// <summary>Forgets the layouts of a script's classes, once the script is gone.</summary>
    /// <param name="owned">The script's classes.</param>
    public static void Forget(Owned owned)
    {
        ArgumentNullException.ThrowIfNull(owned);
        foreach (TypeSymbol type in Cache.Keys.Where(owned.Owns).ToList())
        {
            Cache.Remove(type);
        }
    }

    private static int WidthOf(FieldSymbol field) => WidthOf(field.Type);

    private static int Place(TypeSymbol declaring, TypeLayout layout, int next)
    {
        var declared = declaring.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic).ToList();

        // Packing by width is strictly better, so it stays the default. `Sequential` keeps the order
        // they were WRITTEN, which nothing inside the runtime can tell the difference about but
        // something outside can: a struct handed to native code is two sides agreeing on a layout, and
        // "declaration order" is the only rule both of them can state.
        if (!declaring.HasAttribute("Sequential"))
        {
            declared = [.. declared.OrderByDescending(WidthOf)];
        }

        foreach (FieldSymbol field in declared)
        {
            int width = WidthOf(field.Type);

            // Aligned to eight for anything struct-sized, and to its own width below that — which for
            // one, four and eight is what removes every hole.
            int align = width > 8 ? 8 : width;
            next = (next + align - 1) / align * align;

            TypeSymbol? nested = StructOf(field.Type);
            if (nested is not null)
            {
                // Not a reference and not a machine value: the struct's own bytes live here. What the
                // collector must follow is whatever the NESTED layout says, moved to where it sits.
                layout.Fields[field] = new FieldPlacement(next, 0, false, false);
                foreach (int inner in Of(nested).ReferenceOffsets)
                {
                    layout.ReferenceOffsets.Add(next + inner);
                }
            }
            else
            {
                bool isReference = TracesAsReference(field.Type);
                layout.Fields[field] = new FieldPlacement(
                    next,
                    System.Math.Min(width, 8),
                    isReference,
                    field.Type.Kind == TypeKind.Float);

                if (isReference)
                {
                    layout.ReferenceOffsets.Add(next);
                }
            }

            next += width;
        }

        return next;
    }
}
