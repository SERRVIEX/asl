#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Runtime;

using ASL.Semantics;

/// <summary>A host value type, mirrored as a struct of the language's own.</summary>
/// <remarks>
/// <para>
/// A handle is the wrong shape for a <c>Vector3</c> twice over. Value semantics go first: assigning
/// one has to copy, and a reference to a boxed struct does not — writing through it changes a copy
/// that was unboxed on the way in, so a setter appears to work and does nothing. And then speed:
/// every <c>v.X</c> through a handle is a call out to the host, which for the type a program touches
/// most is the wrong thing to make expensive.
/// </para>
/// <para>
/// So it is copied instead. The script gets a struct with the same fields, laid out and assigned by
/// the language's own rules, and reading <c>v.x</c> is a field load like any other. The crossing is
/// where the copy happens — once per value handed over, rather than once per member touched.
/// </para>
/// <para>
/// Operations belong on the script side. <c>Length</c>, <c>Dot</c>, <c>Normalized</c> written in ASL
/// run on the fields that are already there; the same three written as externs would copy a vector
/// out and back for every one of them.
/// </para>
/// </remarks>
public sealed class ForeignValue
{
    private readonly List<(string Name, Type Type)> _fields = [];
    private TypeSymbol? _resolved;

    /// <summary>The host type.</summary>
    public Type Target { get; }

    /// <summary>What a script calls it.</summary>
    public string Name { get; }

    /// <summary>Which ASL module it is declared in.</summary>
    public string Module { get; }

    /// <summary>What it is called, module and all.</summary>
    public string QualifiedName => Module + "." + Name;

    /// <summary>Reads the host's value into the fields a script will see.</summary>
    public Func<object, Value[]>? Read { get; internal set; }

    /// <summary>Builds the host's value back out of them.</summary>
    public Func<Value[], object>? Write { get; internal set; }

    /// <summary>How many fields it has.</summary>
    public int Count => _fields.Count;

    internal ForeignRegistry Registry { get; }

    internal ForeignValue(ForeignRegistry registry, Type target, string name, string module)
    {
        Registry = registry;
        Target = target;
        Name = name;
        Module = module;
    }

    /// <summary>Declares one field, in the order the marshallers use.</summary>
    /// <param name="name">Its name in the script.</param>
    /// <param name="type">What it is.</param>
    /// <returns>This, so fields chain.</returns>
    public ForeignValue Field(string name, Type type)
    {
        _fields.Add((name, type));
        return this;
    }

    /// <summary>Says how to copy the host's value in and out.</summary>
    /// <param name="read">Reads the host's value into field values, in declaration order.</param>
    /// <param name="write">Builds the host's value from them.</param>
    /// <returns>This.</returns>
    public ForeignValue Marshal(Func<object, Value[]> read, Func<Value[], object> write)
    {
        Read = read;
        Write = write;
        return this;
    }

    /// <summary>The host's value, as one of the script's structs.</summary>
    /// <param name="context">What the script runs in: where the struct's type is found.</param>
    /// <param name="value">The host's value.</param>
    /// <returns>The script value, or nothing when the type was never resolved.</returns>
    public Value From(ScriptContext context, object value)
    {
        ArgumentNullException.ThrowIfNull(context);

        if (Read is null || Resolve(context) is not { } type)
        {
            return default;
        }

        ScriptInstance? instance = ScriptContext.NewInstance(type);
        if (instance is null)
        {
            return default;
        }

        Value[] fields = Read(value);
        for (int i = 0; i < fields.Length && i < _fields.Count; i++)
        {
            ScriptContext.Set(instance, _fields[i].Name, fields[i]);
        }

        return Value.Ref(instance);
    }

    /// <summary>One of the script's structs, as the host's value.</summary>
    /// <param name="value">The script value.</param>
    /// <returns>The host's value, or null when it was not one of these.</returns>
    public object? To(Value value)
    {
        if (Write is null || value.Object is not ScriptInstance instance)
        {
            return null;
        }

        var fields = new Value[_fields.Count];
        for (int i = 0; i < _fields.Count; i++)
        {
            fields[i] = ScriptContext.Read(instance, _fields[i].Name);
        }

        return Write(fields);
    }

    internal void Declare(System.Text.StringBuilder text)
    {
        // A struct, and its fields are the script's own — nothing here is extern, because the data
        // really is on this side once it has crossed.
        text.Append("    public struct ").AppendLine(Name).AppendLine("    {");
        foreach ((string field, Type type) in _fields)
        {
            text.Append("        public ").Append(Registry.Spell(type)).Append(' ')
                .Append(field).AppendLine(";");
        }

        text.AppendLine("    }").AppendLine();
    }

    private TypeSymbol? Resolve(ScriptContext context)
        => _resolved ??= context.FindType(QualifiedName);
}
