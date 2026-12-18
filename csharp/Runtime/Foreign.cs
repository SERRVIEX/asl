#nullable enable
using System;

namespace ASL.Runtime;

using System.Globalization;
using System.Runtime.CompilerServices;

/// <summary>Registering a host type so a script can hold one and use its members.</summary>
/// <remarks>
/// <para>
/// The script side is an ordinary ASL class whose members are all <c>extern</c>:
/// </para>
/// <code>
/// public class GameObject
/// {
///     public extern name: string { public get; public set; }
///     public extern void SetActive(bool active);
///     public extern static GameObject Find(string name);
/// }
/// </code>
/// <para>
/// which the compiler type-checks like any other class — <c>thing.Nmae</c> is an error at compile
/// time, not a null at run time — and which lowers to ordinary calls. This is the other half: what
/// those calls actually do.
/// </para>
/// <para>
/// Every member is a delegate, so nothing is discovered at run time. That is what lets it be
/// published ahead of time and survive trimming, and it is the same reason the host's own bindings
/// will be generated rather than written: a hundred types is a hundred of these, and a generator
/// does not get bored.
/// </para>
/// </remarks>
/// <typeparam name="T">The host type.</typeparam>
public sealed class Foreign<T>
    where T : class
{
    private readonly HostFunctions _host;
    private readonly string _type;

    /// <summary>Starts registering one type.</summary>
    /// <param name="host">Where the members go.</param>
    /// <param name="qualifiedName">What the script calls it, module included.</param>
    public Foreign(HostFunctions host, string qualifiedName)
    {
        ArgumentNullException.ThrowIfNull(host);

        _host = host;
        _type = qualifiedName;
    }

    /// <summary>A property the script can read.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="read">What reading it does.</param>
    /// <returns>This, so members chain.</returns>
    public Foreign<T> Get(string member, Func<T, Value> read)
    {
        ArgumentNullException.ThrowIfNull(read);

        // One argument: the receiver. The setter of the same property takes two, which is the whole
        // reason the host table knows about arity. Getters, setters and methods never keep the argument
        // array (methods get a copy of it), so Forge lends them one it reuses.
        _host.BindBorrowed($"{_type}.{member}", 1, (_, a) => Self(a) is { } self ? read(self) : default);
        return this;
    }

    /// <summary>A property the script can write.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="write">What writing it does.</param>
    /// <returns>This, so members chain.</returns>
    public Foreign<T> Set(string member, Action<T, Value> write)
    {
        ArgumentNullException.ThrowIfNull(write);

        _host.BindBorrowed($"{_type}.{member}", 2, (_, a) =>
        {
            if (Self(a) is { } self)
            {
                write(self, At(a, 1));
            }

            return default;
        });

        return this;
    }

    /// <summary>A method called on an instance.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="parameters">How many arguments it declares.</param>
    /// <param name="body">What it does.</param>
    /// <returns>This, so members chain.</returns>
    public Foreign<T> Method(string member, int parameters, Func<T, Value[], Value> body)
    {
        ArgumentNullException.ThrowIfNull(body);

        _host.BindBorrowed($"{_type}.{member}", parameters + 1, (_, a) =>
            Self(a) is { } self ? body(self, a[1..]) : default);

        return this;
    }

    /// <summary>A method called on the type.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="parameters">How many arguments it declares.</param>
    /// <param name="body">What it does.</param>
    /// <returns>This, so members chain.</returns>
    public Foreign<T> Static(string member, int parameters, Func<Value[], Value> body)
    {
        ArgumentNullException.ThrowIfNull(body);

        _host.Bind($"{_type}.{member}", parameters, (_, a) => body(a));
        return this;
    }

    private static T? Self(Value[] arguments)
        => arguments.Length > 0 && arguments[0].Object is ScriptForeign { Target: T self } ? self : null;

    private static Value At(Value[] arguments, int index)
        => (uint)index < (uint)arguments.Length ? arguments[index] : default;
}

/// <summary>Values crossing between a script and its host.</summary>
public static class Foreign
{
    /// <summary>
    /// One wrapper per host object, so identity survives the crossing.
    /// </summary>
    /// <remarks>
    /// Without this, handing the same object to a script twice makes two wrappers, and the script
    /// asking whether they are the same object is told no. Everything the language says about
    /// reference identity — <c>==</c>, using one as a key, checking it against one held earlier —
    /// would be answering about the wrapper rather than the thing. Weak keys, because a script
    /// having borrowed an object once is not a reason to keep it for ever.
    /// </remarks>
    private static readonly ConditionalWeakTable<object, ScriptForeign> Wrappers = [];

    /// <summary>Hands a host object to a script.</summary>
    /// <param name="target">The object, or null.</param>
    /// <returns>The value.</returns>
    /// <remarks>
    /// The same object always arrives as the same reference, and a script that changes what it finds
    /// there changes the host's object — there is no copy anywhere in this.
    /// </remarks>
    public static Value Of(object? target)
        => target is null
            ? Value.Null
            : Value.Ref(Wrappers.GetValue(target, held => new ScriptForeign(held)));

    /// <summary>Takes a host object back, or null when it is something else.</summary>
    /// <typeparam name="T">What it should be.</typeparam>
    /// <param name="value">The value.</param>
    /// <returns>The object, or null.</returns>
    public static T? As<T>(Value value)
        where T : class
        => value.Object is ScriptForeign { Target: T target } ? target : null;

    /// <summary>The text of a script string.</summary>
    /// <param name="value">The value.</param>
    /// <returns>Its text, or empty.</returns>
    public static string Text(Value value) => (value.Object as ScriptString)?.Text ?? string.Empty;

    /// <summary>A string, as a script value.</summary>
    /// <param name="text">Its text.</param>
    /// <returns>The value.</returns>
    public static Value Of(string? text) => text is null ? Value.Null : Value.Ref(new ScriptString(text));

    /// <summary>A number, as a script value.</summary>
    /// <param name="value">The number.</param>
    /// <returns>The value.</returns>
    public static Value Of(long value) => Value.Int(value);

    /// <summary>A real, as a script value.</summary>
    /// <param name="value">The number.</param>
    /// <returns>The value.</returns>
    public static Value Of(double value) => Value.Real2(value);

    /// <summary>A flag, as a script value.</summary>
    /// <param name="value">The flag.</param>
    /// <returns>The value.</returns>
    public static Value Of(bool value) => Value.Bool(value);

    /// <summary>A host value of any known shape, as a script value.</summary>
    /// <param name="value">The value, or null.</param>
    /// <returns>The script value.</returns>
    /// <remarks>
    /// The machine types become numbers, a string becomes a string, an enum becomes the number it
    /// is, and everything else is held as itself. Nothing is copied and nothing is converted that
    /// did not have to be.
    /// </remarks>
    public static Value From(object? value) => value switch
    {
        null => Value.Null,
        string text => Of(text),
        bool flag => Value.Bool(flag),
        double real => Value.Real2(real),
        float real => Value.Real2(real),
        long number => Value.Int(number),
        int number => Value.Int(number),
        short number => Value.Int(number),
        sbyte number => Value.Int(number),
        byte number => Value.Int(number),
        ushort number => Value.Int(number),
        uint number => Value.Int(number),
        ulong number => Value.Int((long)number),
        char letter => Value.Int(letter),
        Enum member => Value.Int(Convert.ToInt64(member, CultureInfo.InvariantCulture)),
        _ => Of(value),
    };

    /// <summary>A script value as the host type that is wanted.</summary>
    /// <param name="value">The value.</param>
    /// <param name="wanted">What it has to be.</param>
    /// <returns>The host value.</returns>
    public static object? To(Value value, Type wanted)
    {
        ArgumentNullException.ThrowIfNull(wanted);

        if (wanted == typeof(string))
        {
            return value.Object is ScriptString text ? text.Text : null;
        }

        if (wanted.IsEnum)
        {
            return Enum.ToObject(wanted, value.Bits);
        }

        return Type.GetTypeCode(wanted) switch
        {
            TypeCode.Boolean => value.Bits != 0,
            TypeCode.Double => value.Real,
            TypeCode.Single => (float)value.Real,
            TypeCode.Int64 => value.Bits,
            TypeCode.UInt64 => (ulong)value.Bits,
            TypeCode.Int32 => (int)value.Bits,
            TypeCode.UInt32 => (uint)value.Bits,
            TypeCode.Int16 => (short)value.Bits,
            TypeCode.UInt16 => (ushort)value.Bits,
            TypeCode.SByte => (sbyte)value.Bits,
            TypeCode.Byte => (byte)value.Bits,
            TypeCode.Char => (char)value.Bits,
            _ => (value.Object as ScriptForeign)?.Target,
        };
    }

    /// <summary>How wide an element of this type is, and whether it is a number at all.</summary>
    /// <param name="element">The element type.</param>
    /// <returns>Its shape.</returns>
    /// <remarks>
    /// An array of numbers is kept as numbers — a hundred thousand ints are four hundred kilobytes
    /// rather than one and a half megabytes — so what an array of these should be made of has to be
    /// worked out before it is made.
    /// </remarks>
    public static FieldShape ShapeOf(Type element)
    {
        ArgumentNullException.ThrowIfNull(element);

        if (element.IsEnum)
        {
            return new FieldShape(4, false) { IsNumber = true };
        }

        return Type.GetTypeCode(element) switch
        {
            TypeCode.Boolean or TypeCode.Byte or TypeCode.SByte =>
                new FieldShape(1, false) { IsNumber = true },
            TypeCode.Int16 or TypeCode.UInt16 or TypeCode.Int32 or TypeCode.UInt32 or TypeCode.Char =>
                new FieldShape(4, false) { IsNumber = true },
            TypeCode.Single => new FieldShape(4, true) { IsNumber = true },
            TypeCode.Int64 or TypeCode.UInt64 or TypeCode.Double =>
                new FieldShape(8, false) { IsNumber = true },
            _ => FieldShape.Full,
        };
    }

    /// <summary>What a script value says, for a message.</summary>
    /// <param name="value">The value.</param>
    /// <returns>Its text.</returns>
    public static string Describe(Value value) => value.Object switch
    {
        ScriptString text => text.Text,
        ScriptForeign foreign => foreign.ToString(),
        null => value.Bits.ToString(CultureInfo.InvariantCulture),
        _ => value.Object.ToString() ?? string.Empty,
    };
}
