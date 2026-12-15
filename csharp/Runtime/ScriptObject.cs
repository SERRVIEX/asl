#nullable enable
using System;

namespace ASL.Runtime;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>What a heap object is.</summary>
public enum ObjectKind : byte
{
    /// <summary>An instance of a class or a struct.</summary>
    Instance,

    /// <summary>An array.</summary>
    Array,

    /// <summary>A string.</summary>
    String,

    /// <summary>A method with a receiver.</summary>
    Delegate,

    /// <summary>A value type in a reference.</summary>
    Boxed,

    /// <summary>An object belonging to the host.</summary>
    Foreign,
}

/// <summary>Anything a reference can point at.</summary>
/// <remarks>
/// <para>
/// Separate classes rather than one fat header with a payload the kind reinterprets. The C++ has one
/// because the collector owns every object and wants them all the same shape; here the collector is
/// the CLR's, and giving a string a <c>char[]</c> and an array a <c>Value[]</c> costs nothing and
/// means neither can be read as the other.
/// </para>
/// <para>
/// That is the one structural decision in this runtime worth stating. The C++ hand-rolls a
/// generational mark-sweep heap because C++ has no collector. Porting a second collector into a
/// runtime that already has one would be strictly worse: two collectors, one of which the platform
/// cannot see, and manual byte packing where real references are available. What is kept exactly is
/// everything <em>observable</em> — field widths still narrow on store, a struct is still copied at
/// every value boundary, and identity still means identity.
/// </para>
/// </remarks>
public abstract class ScriptObject
{
    /// <summary>What sort of object it is.</summary>
    public abstract ObjectKind Kind { get; }

    /// <summary>The type it is an instance of, when it has one.</summary>
    public TypeSymbol? Type { get; init; }
}

/// <summary>An instance of a class or a struct.</summary>
/// <remarks>
/// Fields sit in one run, indexed by the layout rather than addressed by byte offset — the packing
/// exists to save memory in a runtime that lays bytes out itself, and the platform does that here.
/// What the packing decided that <b>is</b> kept is the width: a field narrows on the way in and
/// widens on the way out, so a <c>byte</c> holding 300 is 44 exactly as it was.
/// </remarks>
public sealed class ScriptInstance : ScriptObject
{
    private readonly Value[] _fields;
    private readonly FieldShape[] _shapes;

    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.Instance;

    /// <summary>How many fields it has.</summary>
    public int FieldCount => _fields.Length;

    /// <summary>Creates an instance.</summary>
    /// <param name="type">Its type.</param>
    /// <param name="shapes">How wide each field is, in layout order.</param>
    public ScriptInstance(TypeSymbol? type, FieldShape[] shapes)
    {
        Type = type;
        _shapes = shapes;
        _fields = new Value[shapes.Length];
    }

    /// <summary>Reads one field.</summary>
    /// <param name="index">Which field.</param>
    /// <returns>Its value.</returns>
    public Value Read(int index)
        => (uint)index < (uint)_fields.Length ? _fields[index] : default;

    /// <summary>Writes one field, narrowed to its declared width.</summary>
    /// <param name="index">Which field.</param>
    /// <param name="value">The value.</param>
    public void Write(int index, Value value)
    {
        if ((uint)index < (uint)_fields.Length)
        {
            _fields[index] = Widths.Narrow(value, _shapes[index]);
        }
    }

    /// <summary>Copies another instance's fields into this one.</summary>
    /// <param name="source">Where from.</param>
    /// <remarks>
    /// What assigning a struct means: the bytes move, not a pointer. Everything else about value
    /// semantics follows from this one operation happening at every value boundary.
    /// </remarks>
    public void CopyFrom(ScriptInstance source)
    {
        ArgumentNullException.ThrowIfNull(source);

        int count = System.Math.Min(_fields.Length, source._fields.Length);
        System.Array.Copy(source._fields, _fields, count);
    }

    /// <inheritdoc/>
    public override string ToString() => Type?.Name ?? "object";
}

/// <summary>How wide a field or slot is, and whether its bytes are a float.</summary>
/// <param name="Width">One, four or eight bytes.</param>
/// <param name="IsFloat">
/// Whether four bytes there are a <c>float</c> rather than an <c>int</c>. The bits do not say which,
/// and reading one as the other is a number that means nothing.
/// </param>
public readonly record struct FieldShape(int Width, bool IsFloat)
{
    /// <summary>
    /// Whether the bytes are the whole of the value, with no reference beside them.
    /// </summary>
    /// <remarks>
    /// Only an array asks. Knowing it lets a hundred million <c>int</c>s be a hundred million
    /// four-byte cells rather than a hundred million sixteen-byte values, which is the difference
    /// between four hundred megabytes and one and a half gigabytes. It defaults to false so that a
    /// shape nobody thought about holds references and merely wastes room, rather than holding
    /// numbers and losing them.
    /// </remarks>
    public bool IsNumber { get; init; }

    /// <summary>A full-width slot with no narrowing.</summary>
    public static FieldShape Full => new(8, false);
}

/// <summary>Narrowing a value to the width the thing it is stored in holds.</summary>
public static class Widths
{
    /// <summary>Narrows a value on its way into storage.</summary>
    /// <param name="value">The value.</param>
    /// <param name="shape">How wide the storage is.</param>
    /// <returns>What is actually kept.</returns>
    /// <remarks>
    /// A one-byte field is unsigned, because <c>byte</c> is 0..255 and <c>bool</c> is 0 or 1 — neither
    /// has a sign to extend. A four-byte one is signed, because that width is <c>int</c> and
    /// <c>char</c>, and a code point never sets the top bit, so one rule covers both.
    /// </remarks>
    public static Value Narrow(Value value, FieldShape shape)
    {
        if (value.Reference is not null)
        {
            return value;
        }

        if (shape.IsFloat && shape.Width == 4)
        {
            return Value.Real2((float)value.Real);
        }

        return shape.Width switch
        {
            1 => Value.Int((byte)value.Bits),
            4 => Value.Int((int)value.Bits),
            _ => value,
        };
    }

    /// <summary>The shape a bytecode type is stored at.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its width and whether it is a float.</returns>
    public static FieldShape ShapeOf(BytecodeType type)
        => new(type.Width == 0 ? 8 : type.Width, type.Kind == BytecodeTypeKind.F32)
        {
            IsNumber = type.Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct
                or BytecodeTypeKind.Void),
        };
}

/// <summary>An array.</summary>
/// <remarks>
/// <para>
/// The elements are kept in whatever holds them exactly: a <c>byte[]</c> for one-byte elements, an
/// <c>int[]</c> or <c>float[]</c> for four, a <c>long[]</c> for eight, and only where an element can
/// be a reference does it cost a whole <see cref="Value"/>. A <see cref="Value"/> is sixteen bytes,
/// because a managed reference cannot share room with a number — paying that for an array of
/// integers, which cannot hold a reference at all, would be paying four times over for the storage
/// that is the whole point of the array.
/// </para>
/// <para>
/// The widths are the ones the language declares, so narrowing on store falls out of the storage
/// rather than being applied to it: writing 300 into an element of a <c>byte[]</c> keeps 44, because
/// that is what a byte is, and no separate rule exists that could disagree with the one for fields.
/// </para>
/// </remarks>
public sealed class ScriptArray : ScriptObject
{
    private readonly Value[]? _values;
    private readonly long[]? _longs;
    private readonly int[]? _ints;
    private readonly float[]? _floats;
    private readonly byte[]? _bytes;

    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.Array;

    /// <summary>How wide each element is.</summary>
    public FieldShape Shape { get; }

    /// <summary>How many elements it holds.</summary>
    public int Length { get; }

    /// <summary>Whether an element of it can be a reference.</summary>
    public bool HoldsReferences => _values is not null;

    /// <summary>
    /// The elements, when they are values rather than numbers.
    /// </summary>
    /// <remarks>
    /// Empty for an array of numbers, which has no <see cref="Value"/>s to hand out. Anything that
    /// walks an array of either goes through <see cref="Read(int)"/>.
    /// </remarks>
    public Value[] Elements => _values ?? [];

    /// <summary>Creates an array.</summary>
    /// <param name="length">How many elements.</param>
    /// <param name="shape">How wide each element is, and whether it is a number at all.</param>
    public ScriptArray(int length, FieldShape shape)
    {
        Shape = shape;
        Length = length;

        if (!shape.IsNumber)
        {
            _values = new Value[length];
        }
        else if (shape.Width == 1)
        {
            _bytes = new byte[length];
        }
        else if (shape.Width == 4 && shape.IsFloat)
        {
            _floats = new float[length];
        }
        else if (shape.Width == 4)
        {
            _ints = new int[length];
        }
        else
        {
            _longs = new long[length];
        }
    }

    /// <summary>Reads one element.</summary>
    /// <param name="index">Which one.</param>
    /// <returns>Its value.</returns>
    public Value Read(int index)
    {
        if (_values is not null)
        {
            return _values[index];
        }

        if (_ints is not null)
        {
            return Value.Int(_ints[index]);
        }

        if (_longs is not null)
        {
            return Value.Int(_longs[index]);
        }

        return _bytes is not null ? Value.Int(_bytes[index]) : Value.Real2(_floats![index]);
    }

    /// <summary>Writes one element, narrowed to what the element is.</summary>
    /// <param name="index">Which one.</param>
    /// <param name="value">The value.</param>
    public void Write(int index, Value value)
    {
        if (_values is not null)
        {
            _values[index] = Widths.Narrow(value, Shape);
        }
        else if (_ints is not null)
        {
            _ints[index] = (int)value.Bits;
        }
        else if (_longs is not null)
        {
            _longs[index] = value.Bits;
        }
        else if (_bytes is not null)
        {
            _bytes[index] = (byte)value.Bits;
        }
        else
        {
            _floats![index] = (float)value.Real;
        }
    }

    /// <inheritdoc/>
    public override string ToString() => $"[{Length}]";
}

/// <summary>A string.</summary>
/// <remarks>
/// Its own object rather than a bare <see cref="string"/>, because a reference in this language points
/// at something with identity and a kind — and because the language's <c>char</c> is a code point,
/// which a UTF-16 string is not indexed by.
/// </remarks>
public sealed class ScriptString : ScriptObject
{
    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.String;

    /// <summary>What it holds.</summary>
    public string Text { get; }

    /// <summary>How many code points it holds.</summary>
    /// <remarks>
    /// Code points, not UTF-16 units: a character in this language is twenty-one bits, so a string
    /// holding one emoji has a length of one.
    /// </remarks>
    public int Length
    {
        get
        {
            int count = 0;
            for (int i = 0; i < Text.Length; i += char.IsSurrogatePair(Text, i) ? 2 : 1)
            {
                count++;
            }

            return count;
        }
    }

    /// <summary>Creates a string.</summary>
    /// <param name="text">Its characters.</param>
    public ScriptString(string text) => Text = text;

    /// <summary>The code point at one position.</summary>
    /// <param name="index">Which character, counted in code points.</param>
    /// <returns>The code point, or 0 when the index is outside the string.</returns>
    public int CharAt(int index)
    {
        int at = 0;
        for (int i = 0; i < Text.Length; i += char.IsSurrogatePair(Text, i) ? 2 : 1)
        {
            if (at++ == index)
            {
                // A pair is one code point; a surrogate on its own (half a pair, cut by a Substring) is
                // itself, not an exception out of the runtime
                return char.IsSurrogatePair(Text, i) ? char.ConvertToUtf32(Text, i) : Text[i];
            }
        }

        return 0;
    }

    /// <inheritdoc/>
    public override string ToString() => Text;
}

/// <summary>A method with a receiver.</summary>
public sealed class ScriptDelegate : ScriptObject
{
    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.Delegate;

    /// <summary>What it calls.</summary>
    public MethodSymbol Method { get; }

    /// <summary>What it calls it on.</summary>
    public ScriptObject? Target { get; }

    /// <summary>Creates a delegate.</summary>
    /// <param name="method">What it calls.</param>
    /// <param name="target">What it calls it on, or null for a static method.</param>
    public ScriptDelegate(MethodSymbol method, ScriptObject? target)
    {
        Method = method;
        Target = target;
    }

    /// <inheritdoc/>
    public override string ToString() => Method.QualifiedName;
}

/// <summary>A value type in a reference.</summary>
public sealed class ScriptBox : ScriptObject
{
    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.Boxed;

    /// <summary>What is inside.</summary>
    public Value Value { get; }

    /// <summary>Creates a box.</summary>
    /// <param name="value">What is inside.</param>
    /// <param name="type">What it was.</param>
    public ScriptBox(Value value, TypeSymbol? type)
    {
        Value = value;
        Type = type;
    }

    /// <inheritdoc/>
    public override string ToString() => Value.ToString();
}
