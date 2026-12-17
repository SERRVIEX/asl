#nullable enable
using System;

namespace ASL.Runtime;

using System.Globalization;

/// <summary>One runtime value: an integer, a real or a reference.</summary>
/// <remarks>
/// <para>
/// Untagged on purpose. Every register in the bytecode has a static type the generator already
/// decided, so a tag would be a byte per value that nothing ever reads — the bytecode knows what it
/// is holding, and the interpreter reads the bytecode.
/// </para>
/// <para>
/// <b>Two fields rather than a union.</b> A C++ value is eight bytes because a pointer and an integer
/// can share them; a managed reference cannot overlap a number, because the collector has to be able
/// to tell which one it is looking at. So the number and the reference sit side by side and the
/// bytecode says which is live. Sixteen bytes instead of eight is the price of a collector that is
/// exact without being told anything.
/// </para>
/// </remarks>
public readonly struct Value : IEquatable<Value>
{
    /// <summary>Nothing: a zero integer and a null reference.</summary>
    public static Value Null => default;

    /// <summary>The bits, read as an integer.</summary>
    public long Bits { get; }

    /// <summary>The bits, read as a real.</summary>
    public double Real => BitConverter.Int64BitsToDouble(Bits);

    /// <summary>The object it names, or null.</summary>
    public ScriptObject? Object { get; }

    /// <summary>Whether it holds nothing at all.</summary>
    public bool IsNull => Object is null && Bits == 0;

    private Value(long bits, ScriptObject? named)
    {
        Bits = bits;
        Object = named;
    }

    /// <summary>Compares two values by identity.</summary>
    /// <param name="left">One.</param>
    /// <param name="right">The other.</param>
    /// <returns>Whether they are the same value.</returns>
    public static bool operator ==(Value left, Value right) => left.Equals(right);

    /// <summary>Compares two values by identity.</summary>
    /// <param name="left">One.</param>
    /// <param name="right">The other.</param>
    /// <returns>Whether they differ.</returns>
    public static bool operator !=(Value left, Value right) => !left.Equals(right);

    /// <summary>An integer.</summary>
    /// <param name="value">Its value.</param>
    /// <returns>The value.</returns>
    public static Value Int(long value) => new(value, null);

    /// <summary>A boolean, as the integer the bytecode reads it as.</summary>
    /// <param name="value">Its value.</param>
    /// <returns>The value.</returns>
    public static Value Bool(bool value) => new(value ? 1 : 0, null);

    /// <summary>A real.</summary>
    /// <param name="value">Its value.</param>
    /// <returns>The value.</returns>
    public static Value Real2(double value) => new(BitConverter.DoubleToInt64Bits(value), null);

    /// <summary>A reference to a heap object.</summary>
    /// <param name="value">The object, or null.</param>
    /// <returns>The value.</returns>
    public static Value Ref(ScriptObject? value) => new(0, value);

    /// <inheritdoc/>
    public bool Equals(Value other)
        => Bits == other.Bits && ReferenceEquals(Object, other.Object);

    /// <inheritdoc/>
    public override bool Equals(object? obj) => obj is Value other && Equals(other);

    /// <inheritdoc/>
    public override int GetHashCode() => HashCode.Combine(Bits, Object);

    /// <inheritdoc/>
    public override string ToString()
        => Object is null ? Bits.ToString(CultureInfo.InvariantCulture) : Object.ToString() ?? "<object>";
}
