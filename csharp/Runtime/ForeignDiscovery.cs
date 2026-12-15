#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Runtime;

using System.Diagnostics.CodeAnalysis;
using System.Reflection;

/// <summary>Registering everything a host type has, by looking.</summary>
/// <remarks>
/// <para>
/// <b>Where this may run.</b> On the machine somebody is working on — in the editor, and in the step
/// that prepares a build. Not on a device: asking a type for its members is exactly what a phone
/// forbids and a trimmer undoes, and this file is the one place in ASL that does it.
/// </para>
/// <para>
/// That is not the limitation it sounds like, because the answer does not change between the two.
/// The same walk that registers members live can print the registrations as host code, and that code is
/// compiled into the application ahead of time. The developer writes <c>AddAll(typeof(Player))</c>
/// once and gets reflection while editing and no reflection at all in the build.
/// </para>
/// <para>
/// Calls go through <see cref="MethodBase.Invoke(object, object[])"/>, which is slow next to a
/// delegate and fine for what this is for. The generated form calls the method directly.
/// </para>
/// </remarks>
public static class ForeignDiscovery
{
    private const BindingFlags Public = BindingFlags.Public | BindingFlags.Instance;
    private const BindingFlags Shared = BindingFlags.Public | BindingFlags.Static;

    /// <summary>Registers a type and everything public on it.</summary>
    /// <param name="registry">Where it goes.</param>
    /// <param name="type">The type.</param>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module, or null for the host namespace.</param>
    /// <returns>The entry, so anything discovery got wrong can be added to by hand.</returns>
    [RequiresUnreferencedCode("Walks a type's members, which a trimmer cannot follow. Editor and "
        + "build-time only; a shipped application uses the registrations this generates.")]
    public static ForeignEntry AddAll(
        this ForeignRegistry registry,
        Type type,
        string? name = null,
        string? module = null)
    {
        ArgumentNullException.ThrowIfNull(registry);
        ArgumentNullException.ThrowIfNull(type);

        ForeignEntry entry = registry.Add(type, name, module);

        foreach (PropertyInfo property in type.GetProperties(Public))
        {
            if (property.GetIndexParameters().Length > 0 || !Supported(registry, property.PropertyType))
            {
                continue;
            }

            if (property.GetMethod is { IsPublic: true })
            {
                PropertyInfo read = property;
                entry.Get(read.Name, read.PropertyType, self => registry.From(read.GetValue(self)));
            }

            if (property.SetMethod is { IsPublic: true })
            {
                PropertyInfo write = property;
                entry.Set(
                    write.Name,
                    write.PropertyType,
                    (self, v) => write.SetValue(self, registry.To(v, write.PropertyType)));
            }
        }

        foreach (FieldInfo field in type.GetFields(Public))
        {
            if (!Supported(registry, field.FieldType))
            {
                continue;
            }

            FieldInfo read = field;
            entry.Get(read.Name, read.FieldType, self => registry.From(read.GetValue(self)));
            if (!read.IsInitOnly)
            {
                entry.Set(read.Name, read.FieldType, (self, v) => read.SetValue(self, registry.To(v, read.FieldType)));
            }
        }

        // A static property reads like a method to a script, because a script has no way to say
        // `Type.Thing` without calling something.
        foreach (PropertyInfo property in type.GetProperties(Shared))
        {
            if (property.GetMethod is not { IsPublic: true } || !Supported(registry, property.PropertyType))
            {
                continue;
            }

            PropertyInfo read = property;
            entry.Static(read.Name, read.PropertyType, [], _ => registry.From(read.GetValue(null)));
        }

        // A constructor becomes a static called `New`. `new Vector3(...)` in a script would
        // allocate one of the script's own objects, which is not what the host has; asking the host
        // to make it is both honest and the only thing that can work.
        var built = new HashSet<int>();
        foreach (ConstructorInfo made in type.GetConstructors(Public))
        {
            ParameterInfo[] parameters = made.GetParameters();
            if (Array.Exists(parameters, p => !Supported(registry, p.ParameterType)) || !built.Add(parameters.Length))
            {
                continue;
            }

            Type[] takes = Array.ConvertAll(parameters, p => p.ParameterType);
            ConstructorInfo call = made;
            entry.Static(
                "New",
                type,
                takes,
                a => registry.From(call.Invoke(Unpack(registry, a, takes))),
                Array.ConvertAll(parameters, p => p.Name ?? "a"));
        }

        // Two methods of one name taking the same number of arguments are one binding, and there is
        // no honest way to choose between them here — the first is kept and the other is left for
        // whoever registers it by hand under a name of its own.
        var taken = new HashSet<(string Name, int Arity)>();
        foreach (MethodInfo method in type.GetMethods(Public | BindingFlags.Static))
        {
            if (method.IsSpecialName || method.IsGenericMethod || method.DeclaringType == typeof(object))
            {
                continue;
            }

            ParameterInfo[] parameters = method.GetParameters();
            if (!Supported(registry, method.ReturnType) || Array.Exists(parameters, p => !Supported(registry, p.ParameterType)))
            {
                continue;
            }

            Type[] takes = Array.ConvertAll(parameters, p => p.ParameterType);
            string[] names = Array.ConvertAll(parameters, p => p.Name ?? "a");
            int arity = takes.Length + (method.IsStatic ? 0 : 1);
            if (!taken.Add((method.Name, arity)))
            {
                continue;
            }

            MethodInfo called = method;
            if (called.IsStatic)
            {
                entry.Static(
                    called.Name,
                    called.ReturnType,
                    takes,
                    a => registry.From(called.Invoke(null, Unpack(registry, a, takes))),
                    names);
            }
            else
            {
                entry.Method(
                    called.Name,
                    called.ReturnType,
                    takes,
                    (self, a) => registry.From(called.Invoke(self, Unpack(registry, a, takes))),
                    names);
            }
        }

        return entry;
    }

    /// <summary>Registers a type and everything public on it.</summary>
    /// <typeparam name="T">The type.</typeparam>
    /// <param name="registry">Where it goes.</param>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module, or null for the host namespace.</param>
    /// <returns>The entry.</returns>
    [RequiresUnreferencedCode("Walks a type's members. Editor and build-time only.")]
    public static ForeignEntry AddAll<T>(
        this ForeignRegistry registry, string? name = null, string? module = null)
        where T : class
        => AddAll(registry, typeof(T), name, module);

    /// <summary>Whether a script can be given one of these at all.</summary>
    /// <remarks>
    /// A value type that is not a number is out, for the reason the registry gives: held by
    /// reference its setters would write to a copy. <c>void</c> is in, because a method may return
    /// nothing. Anything else is an object, which a script can hold and hand back whether or not
    /// anybody registered it.
    /// </remarks>
    private static bool Supported(ForeignRegistry registry, Type type)
        => registry.Mirrors(type)
            || (type.IsArray && type.GetArrayRank() == 1
                && Supported(registry, type.GetElementType()!))
            || Supported(type);

    private static bool Supported(Type type)
        => type == typeof(void)
            || type == typeof(string)
            || type.IsEnum
            || !type.IsValueType
            || Type.GetTypeCode(type) is not (TypeCode.Object or TypeCode.DateTime or TypeCode.Decimal);

    private static object?[] Unpack(ForeignRegistry registry, Value[] arguments, Type[] wanted)
    {
        var unpacked = new object?[wanted.Length];
        for (int i = 0; i < wanted.Length; i++)
        {
            unpacked[i] = registry.To(i < arguments.Length ? arguments[i] : default, wanted[i]);
        }

        return unpacked;
    }
}
