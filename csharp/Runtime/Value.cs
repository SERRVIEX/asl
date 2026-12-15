#nullable enable
using System;

namespace ASL.Runtime;

using System.Globalization;

/// <summary>One runtime value: an integer, a real, a reference, or the address of a location.</summary>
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

    /// <summary>What it points at, when it points at anything.</summary>
    public object? Reference { get; }

    /// <summary>The bits, read as a real.</summary>
    public double Real => BitConverter.Int64BitsToDouble(Bits);

    /// <summary>The object it names, or null.</summary>
    public ScriptObject? Object => Reference as ScriptObject;

    /// <summary>The location it names, or null.</summary>
    public Address? Address => Reference as Address;

    /// <summary>Whether it holds nothing at all.</summary>
    public bool IsNull => Reference is null && Bits == 0;

    private Value(long bits, object? reference)
    {
        Bits = bits;
        Reference = reference;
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

    /// <summary>A reference to a location that can be written through.</summary>
    /// <param name="address">Where.</param>
    /// <returns>The value.</returns>
    public static Value Of(Address address) => new(0, address);

    /// <inheritdoc/>
    public bool Equals(Value other)
        => Bits == other.Bits && ReferenceEquals(Reference, other.Reference);

    /// <inheritdoc/>
    public override bool Equals(object? obj) => obj is Value other && Equals(other);

    /// <inheritdoc/>
    public override int GetHashCode() => HashCode.Combine(Bits, Reference);

    /// <inheritdoc/>
    public override string ToString() => Reference switch
    {
        null => Bits.ToString(CultureInfo.InvariantCulture),
        ScriptObject obj => obj.ToString() ?? "<object>",
        _ => "<address>",
    };
}

/// <summary>A location a value can be read from and written to.</summary>
/// <remarks>
/// <para>
/// What <c>alloca</c>, <c>field.addr</c> and <c>array.addr</c> produce. In the C++ this is a raw byte
/// address and the instruction that reads through it carries the width — the same shape as a typed
/// byref in CIL, where the load instruction is what says how many bytes to take.
/// </para>
/// <para>
/// Here it is a container and an index instead, because a managed runtime has no raw addresses to
/// hand out and would not be allowed to keep one across a collection if it did. The width still
/// travels on the instruction, and narrowing still happens on the store — that part is observable, and
/// a <c>byte</c> that did not wrap would be a different language.
/// </para>
/// </remarks>
public abstract class Address
{
    /// <summary>Reads what is there.</summary>
    /// <returns>The value.</returns>
    public abstract Value Read();

    /// <summary>Writes what should be there.</summary>
    /// <param name="value">The value.</param>
    public abstract void Write(Value value);
}

/// <summary>One element of a value array: a frame slot, or an array's element.</summary>
public sealed class SlotAddress : Address
{
    private readonly Value[] _storage;
    private readonly int _index;

    /// <summary>Which slot it names.</summary>
    public int Index => _index;

    /// <summary>Names one slot.</summary>
    /// <param name="storage">The run of slots.</param>
    /// <param name="index">Which one.</param>
    public SlotAddress(Value[] storage, int index)
    {
        _storage = storage;
        _index = index;
    }

    /// <inheritdoc/>
    public override Value Read() => (uint)_index < (uint)_storage.Length ? _storage[_index] : default;

    /// <inheritdoc/>
    public override void Write(Value value)
    {
        if ((uint)_index < (uint)_storage.Length)
        {
            _storage[_index] = value;
        }
    }
}

/// <summary>One element of one array.</summary>
/// <remarks>
/// Distinct from <see cref="SlotAddress"/> because an array of numbers has no run of
/// <see cref="Value"/>s to point into — the element is four bytes of an <c>int[]</c>, and reaching it
/// means going through the array that knows that.
/// </remarks>
public sealed class ElementAddress : Address
{
    private readonly ScriptArray _array;
    private readonly int _index;

    /// <summary>Names one element.</summary>
    /// <param name="array">The array.</param>
    /// <param name="index">Which element.</param>
    public ElementAddress(ScriptArray array, int index)
    {
        _array = array;
        _index = index;
    }

    /// <inheritdoc/>
    public override Value Read()
        => _array is not null && (uint)_index < (uint)_array.Length ? _array.Read(_index) : default;

    /// <inheritdoc/>
    public override void Write(Value value)
    {
        if (_array is not null && (uint)_index < (uint)_array.Length)
        {
            _array.Write(_index, value);
        }
    }
}

/// <summary>One field of one object.</summary>
public sealed class FieldAddress : Address
{
    private readonly ScriptInstance _instance;
    private readonly int _index;

    /// <summary>Names one field.</summary>
    /// <param name="instance">The object.</param>
    /// <param name="index">Which field.</param>
    public FieldAddress(ScriptInstance instance, int index)
    {
        _instance = instance;
        _index = index;
    }

    /// <inheritdoc/>
    public override Value Read() => _instance.Read(_index);

    /// <inheritdoc/>
    public override void Write(Value value) => _instance.Write(_index, value);
}
