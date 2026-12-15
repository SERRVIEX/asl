#nullable enable
using System;

namespace ASL;

using System.Globalization;

/// <summary>One of a script's objects, held by the host: its fields, properties and methods by name.</summary>
/// <remarks>
/// A property is found before the field behind it, so the script's own accessor runs. A method is
/// looked for on the object's class and then up its chain. A delegate or closure the script handed
/// back is called with <see cref="Invoke"/>. Values cross as they do for <see cref="ASLScript.Call"/>.
/// </remarks>
public abstract class ASLInstance
{
    /// <summary>The object's class, qualified; null for something that is not an object of a class.</summary>
    public abstract string? TypeName { get; }

    /// <summary>Reads a property or field.</summary>
    /// <param name="member">Its name.</param>
    /// <returns>Its value.</returns>
    public abstract object? Get(string member);

    /// <summary>Reads a property or field as a host type.</summary>
    /// <typeparam name="T">What it should be.</typeparam>
    /// <param name="member">Its name.</param>
    /// <returns>Its value, or the default when it is not one.</returns>
    public T? Get<T>(string member) => As<T>(Get(member));

    /// <summary>Writes a property or field.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="value">What to put there.</param>
    public abstract void Set(string member, object? value);

    /// <summary>Calls a method.</summary>
    /// <param name="method">Its name.</param>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned.</returns>
    public abstract object? Call(string method, params object?[] arguments);

    /// <summary>Calls a method, its result as a host type.</summary>
    /// <typeparam name="T">What it should be.</typeparam>
    /// <param name="method">Its name.</param>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned, or the default when it is not one.</returns>
    public T? Call<T>(string method, params object?[] arguments) => As<T>(Call(method, arguments));

    /// <summary>Calls it, when it is a delegate or closure.</summary>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned.</returns>
    public abstract object? Invoke(params object?[] arguments);

    /// <summary>A value as a host type: itself, or a number converted to the number type asked for.</summary>
    internal static T? As<T>(object? value)
    {
        if (value is T wanted)
        {
            return wanted;
        }

        Type target = Nullable.GetUnderlyingType(typeof(T)) ?? typeof(T);
        // Only a number becomes another number: text is not one, and a number that does not fit is not one either
        if (value is IConvertible and not string && target.IsPrimitive)
        {
            try
            {
                return (T)Convert.ChangeType(value, target, CultureInfo.InvariantCulture);
            }
            catch (Exception failed) when (failed is InvalidCastException or OverflowException or FormatException)
            {
                return default;
            }
        }

        return default;
    }
}
