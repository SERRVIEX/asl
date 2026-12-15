#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Runtime;

using System.Text;

/// <summary>The host types a script may see, and what they are called there.</summary>
/// <remarks>
/// <para>
/// One place to say <c>this host type is that ASL type</c>. The name is separate from the type on
/// purpose: <c>Game.Object</c> cannot be <c>Object</c> in a language that already has one, and
/// a host should be able to say so without renaming its own class.
/// </para>
/// <para>
/// <b>It writes the declaration as well as the binding.</b> A registration knows the member's name,
/// what it returns and what it takes, which is everything the ASL declaration needs — so the
/// declaration is generated from it rather than written beside it. Two hand-written descriptions of
/// one API disagree eventually, and the disagreement shows up as a script that compiles and then
/// calls something that is not there.
/// </para>
/// <para>
/// <c>typeof</c> is used for identity and for naming types in signatures. Nothing ever asks a
/// <see cref="Type"/> what its members are — that is reflection, which a phone forbids and a trimmer
/// removes. The members are the delegates registered here, and for the host's own types a
/// generator will write them.
/// </para>
/// </remarks>
public sealed class ForeignRegistry
{
    private readonly Dictionary<Type, ForeignEntry> _entries = [];
    private readonly List<ForeignEntry> _order = [];
    private readonly Dictionary<Type, ForeignValue> _values = [];
    private ScriptContext? _bound;

    /// <summary>Which ASL module the declarations go in.</summary>
    public string Module { get; }

    /// <summary>The runtime this was bound to, or null before it has been.</summary>
    /// <remarks>
    /// <b>So a host function can call back into script.</b> A handler written in a script arrives here
    /// as a delegate and has to be run when the thing it was given to happens, which means reaching the
    /// runtime from inside a registration. <see cref="ScriptContext.Invoke"/> is re-entrant, so calling in
    /// from a host function is the same arrangement as script calling script.
    /// </remarks>
    public ScriptContext? Bound => _bound;

    /// <summary>Creates a registry for one module.</summary>
    /// <param name="module">The ASL module the types are declared in.</param>
    public ForeignRegistry(string module = "Host") => Module = module;

    /// <summary>Registers a host type.</summary>
    /// <typeparam name="T">The type.</typeparam>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module it goes in, or null for its host namespace.</param>
    /// <returns>Somewhere to declare its members.</returns>
    public ForeignEntry Add<T>(string? name = null, string? module = null)
        where T : class
        => Add(typeof(T), name, module);

    /// <summary>Registers a host type.</summary>
    /// <param name="type">The type.</param>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module it goes in, or null for its host namespace.</param>
    /// <returns>Somewhere to declare its members.</returns>
    /// <remarks>
    /// <para>
    /// The namespace comes across by default, which is usually the answer to a name that collides:
    /// <c>Game.Object</c> becomes <c>Game.Object</c> and never meets the language's own
    /// <c>Object</c> at all. Renaming stays available for when two namespaces are not enough.
    /// </para>
    /// <para>
    /// A value type is refused. Not because it could not be supported, but because the way everything
    /// else here works — hold the object, reach members through delegates — is wrong for one: mutating
    /// a boxed struct through a delegate changes the copy that was unboxed, so a setter would appear
    /// to work and do nothing. Registering one needs marshalling by value, and until that exists the
    /// honest answer is to say so here rather than at three in the morning.
    /// </para>
    /// </remarks>
    public ForeignEntry Add(Type type, string? name = null, string? module = null)
    {
        ArgumentNullException.ThrowIfNull(type);

        if (_entries.TryGetValue(type, out ForeignEntry? already))
        {
            return already;
        }

        if (_values.ContainsKey(type))
        {
            throw new ArgumentException(
                $"'{type.Name}' is already registered as a value type, which is copied across rather "
                + "than held. It cannot also be held by reference.",
                nameof(type));
        }

        if (type.IsValueType)
        {
            throw new ArgumentException(
                $"'{type.Name}' is a value type. Holding one by reference would make its setters "
                + "silently write to a copy - register it with AddValue, which mirrors it as a "
                + "struct of the language's own and copies it across.",
                nameof(type));
        }

        var entry = new ForeignEntry(this, type, name ?? type.Name, module ?? type.Namespace ?? Module);
        _entries[type] = entry;
        _order.Add(entry);
        return entry;
    }

    /// <summary>Registers a host value type, mirrored as a struct on the script side.</summary>
    /// <param name="type">The type.</param>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module, or null for the host namespace.</param>
    /// <returns>Somewhere to declare its fields and say how it is copied.</returns>
    public ForeignValue AddValue(Type type, string? name = null, string? module = null)
    {
        ArgumentNullException.ThrowIfNull(type);

        if (_values.TryGetValue(type, out ForeignValue? already))
        {
            return already;
        }

        var mirror = new ForeignValue(this, type, name ?? type.Name, module ?? type.Namespace ?? Module);
        _values[type] = mirror;
        return mirror;
    }

    /// <summary>Registers a host value type, mirrored as a struct on the script side.</summary>
    /// <typeparam name="T">The type.</typeparam>
    /// <param name="name">What a script calls it, or null for the host's name.</param>
    /// <param name="module">Which ASL module, or null for the host namespace.</param>
    /// <returns>Somewhere to declare its fields and say how it is copied.</returns>
    public ForeignValue AddValue<T>(string? name = null, string? module = null)
        where T : struct
        => AddValue(typeof(T), name, module);

    /// <summary>A host value, as a script value, copying it if it is a mirrored struct.</summary>
    /// <param name="value">The value, or null.</param>
    /// <returns>The script value.</returns>
    public Value From(object? value)
    {
        if (value is null)
        {
            return Value.Null;
        }

        if (_bound is not null && _values.TryGetValue(value.GetType(), out ForeignValue? mirror))
        {
            return mirror.From(_bound, value);
        }

        // An array crosses as an array. Held as a handle it would be something a script can carry
        // and not index, which is the one thing anybody wants an array for.
        if (value is Array array && array.Rank == 1)
        {
            Type element = value.GetType().GetElementType()!;
            var copy = new ScriptArray(array.Length, Foreign.ShapeOf(element));
            for (int i = 0; i < array.Length; i++)
            {
                copy.Write(i, From(array.GetValue(i)));
            }

            return Value.Ref(copy);
        }

        return Foreign.From(value);
    }

    /// <summary>A script value as the host type wanted, copying it if it is a mirrored struct.</summary>
    /// <param name="value">The value.</param>
    /// <param name="wanted">What it has to be.</param>
    /// <returns>The host value.</returns>
    public object? To(Value value, Type wanted)
    {
        ArgumentNullException.ThrowIfNull(wanted);

        if (_values.TryGetValue(wanted, out ForeignValue? mirror))
        {
            return mirror.To(value);
        }

        if (wanted.IsArray && wanted.GetArrayRank() == 1)
        {
            if (value.Object is not ScriptArray given)
            {
                return null;
            }

            Type element = wanted.GetElementType()!;
            Array made = Array.CreateInstance(element, given.Length);
            for (int i = 0; i < given.Length; i++)
            {
                made.SetValue(To(given.Read(i), element), i);
            }

            return made;
        }

        return Foreign.To(value, wanted);
    }

    /// <summary>Whether this type crosses as a copy rather than as a handle.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it is mirrored.</returns>
    public bool Mirrors(Type type) => type is not null && _values.ContainsKey(type);

    /// <summary>What a script calls this type, or null when it was never registered.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its script name, or null.</returns>
    /// <remarks>
    /// The difference from <see cref="Spell"/> is that this says "not registered" rather than
    /// answering <c>any</c>. Walking a base chain needs to tell those apart.
    /// </remarks>
    public string? Names(Type type)
    {
        ArgumentNullException.ThrowIfNull(type);

        if (_entries.TryGetValue(type, out ForeignEntry? entry))
        {
            return entry.Name;
        }

        return _values.TryGetValue(type, out ForeignValue? mirror) ? mirror.Name : null;
    }

    /// <summary>What a script calls this type.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its ASL spelling.</returns>
    /// <remarks>
    /// The machine types map to the language's own; anything registered maps to the name it was given;
    /// anything else is <c>any</c>, which is honest — a script can hold it and hand it back, and that
    /// is all it can do until somebody registers it.
    /// </remarks>
    public string Spell(Type type)
    {
        ArgumentNullException.ThrowIfNull(type);

        if (_entries.TryGetValue(type, out ForeignEntry? entry))
        {
            return entry.Name;
        }

        if (_values.TryGetValue(type, out ForeignValue? mirror))
        {
            return mirror.Name;
        }

        if (type.IsArray && type.GetArrayRank() == 1)
        {
            return Spell(type.GetElementType()!) + "[]";
        }

        return Type.GetTypeCode(type) switch
        {
            TypeCode.Boolean => "bool",
            TypeCode.Byte or TypeCode.SByte => "byte",
            TypeCode.Int16 or TypeCode.UInt16 or TypeCode.Int32 or TypeCode.UInt32 => "int",
            TypeCode.Int64 or TypeCode.UInt64 => "long",
            TypeCode.Single => "float",
            TypeCode.Double => "double",
            TypeCode.String => "string",
            TypeCode.Empty => "void",
            _ => type == typeof(void) ? "void" : "any",
        };
    }

    /// <summary>Binds every member into what a script runs in.</summary>
    /// <param name="context">The script's context (a Forge script, or an interpreter).</param>
    /// <remarks>
    /// The context is kept, not just its host table: copying a mirrored struct across means making
    /// one of the script's objects, and only the context knows the types those are made of.
    /// </remarks>
    public void BindTo(ScriptContext context)
    {
        ArgumentNullException.ThrowIfNull(context);

        _bound = context;
        foreach (ForeignEntry entry in _order)
        {
            entry.BindTo(context.Host);
        }
    }

    /// <summary>The ASL that declares what was registered.</summary>
    /// <returns>Source a compilation can be given like any other.</returns>
    public string Declare()
    {
        var text = new StringBuilder();
        text.Append("// Generated from the host's registrations. Do not edit: what a script may reach")
            .AppendLine()
            .AppendLine("// is decided in the host, and this is that decision written where a script can read it.");

        // Grouped, because a module is written once however many of its types were registered, and
        // in the order they were registered so the file is stable between runs.
        IEnumerable<string> modules = _order.Select(e => e.Module)
            .Concat(_values.Values.Select(v => v.Module))
            .Distinct(StringComparer.Ordinal);

        foreach (string module in modules)
        {
            text.AppendLine().Append("module ").AppendLine(module).AppendLine("{");

            // Structs first: a class declaring a field of one reads better when the struct is above
            // it, and the compiler does not care either way.
            foreach (ForeignValue mirror in _values.Values.Where(
                v => string.Equals(v.Module, module, StringComparison.Ordinal)))
            {
                mirror.Declare(text);
            }

            foreach (ForeignEntry entry in _order.Where(
                e => string.Equals(e.Module, module, StringComparison.Ordinal)))
            {
                entry.Declare(text);
            }

            text.AppendLine("}");
        }

        return text.ToString();
    }
}
