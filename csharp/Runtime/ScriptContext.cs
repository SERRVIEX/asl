#nullable enable
using System;
using System.Collections.Generic;
using System.IO;

namespace ASL.Runtime;

using ASL.Semantics;

/// <summary>What a script runs in, whichever engine runs it: what it was compiled from, where it
/// prints, and the host functions its <c>extern</c> methods call.</summary>
/// <remarks>
/// A host function is handed this, not the engine: what it needs from a run is the same on all of
/// them — the output to write to, the types to make objects of — and none of it is how the engine
/// executes.
/// </remarks>
public abstract class ScriptContext
{
    /// <summary>What the script was compiled from.</summary>
    public Compilation Compilation { get; }

    /// <summary>Where what a script prints is written.</summary>
    public TextWriter Output { get; set; } = Console.Out;

    /// <summary>What the host implements for the methods a script declares <c>extern</c>.</summary>
    public HostFunctions Host { get; } = new();

    /// <summary>Starts a context over a compilation.</summary>
    /// <param name="compilation">What the script was compiled from.</param>
    protected ScriptContext(Compilation compilation)
    {
        ArgumentNullException.ThrowIfNull(compilation);
        Compilation = compilation;
    }

    /// <summary>Calls something callable the script made — a delegate or closure handed to the host.</summary>
    /// <param name="callable">The delegate.</param>
    /// <param name="arguments">What to pass it.</param>
    /// <returns>What it returned.</returns>
    /// <remarks>
    /// Re-entrant: a host function can call script the same way script calls script.
    /// </remarks>
    public abstract Value Invoke(ScriptObject? callable, params Value[] arguments);

    /// <summary>Invokes a callback with arguments borrowed for this call. Forge reads them directly from the span.</summary>
    /// <remarks>Use this to pass a slice of a native's arguments or a short collection expression without a params array.</remarks>
    public virtual Value InvokeSpan(ScriptObject? callable, ReadOnlySpan<Value> arguments)
        => Invoke(callable, arguments.ToArray());

    /// <summary>A new object of a type the script declared.</summary>
    /// <param name="qualifiedName">The type's name.</param>
    /// <returns>The object, or null when nothing declares that name.</returns>
    public ScriptInstance? New(string qualifiedName)
        => NewInstance(Compilation.FindType(qualifiedName));

    /// <summary>Finds a type the compilation declares.</summary>
    /// <param name="qualifiedName">Its name.</param>
    /// <returns>The type, or null.</returns>
    public TypeSymbol? FindType(string qualifiedName) => Compilation.FindType(qualifiedName);

    /// <summary>Reads one field of an object by name.</summary>
    /// <param name="instance">The object.</param>
    /// <param name="field">Which field.</param>
    /// <returns>Its value, or nothing when the type has no such field.</returns>
    public static Value Read(ScriptInstance? instance, string field)
    {
        if (instance?.Type is not { } type || FieldOf(type, field) is not { } declared)
        {
            return default;
        }

        return instance.Read(RuntimeLayout.IndexOf(type, declared));
    }

    /// <summary>Writes one field of an object by name.</summary>
    /// <param name="instance">The object.</param>
    /// <param name="field">Which field.</param>
    /// <param name="value">What to put in it.</param>
    /// <returns>Whether the type has a field of that name.</returns>
    public static bool Set(ScriptInstance? instance, string field, Value value)
    {
        if (instance?.Type is not { } type || FieldOf(type, field) is not { } declared)
        {
            return false;
        }

        instance.Write(RuntimeLayout.IndexOf(type, declared), value);
        return true;
    }

    /// <summary>A string, as a value.</summary>
    /// <param name="text">Its text.</param>
    /// <returns>The value.</returns>
    public static Value Text(string text) => Value.Ref(new ScriptString(text));

    /// <summary>An array of references, as a value.</summary>
    /// <param name="elements">What goes in it.</param>
    /// <returns>The value.</returns>
    public static Value Array(IReadOnlyList<Value> elements)
    {
        ArgumentNullException.ThrowIfNull(elements);

        var array = new ScriptArray(elements.Count, FieldShape.Full);
        for (int i = 0; i < elements.Count; i++)
        {
            array.Write(i, elements[i]);
        }

        return Value.Ref(array);
    }

    /// <summary>A new instance, its struct fields already the zeroed structs they must be.</summary>
    /// <remarks>
    /// A struct field holds a struct from the moment the object exists — that is what a value type
    /// means, and it is why nothing ever has to check for one before reaching through it. Recursive,
    /// because a struct holding a struct is the same question one level down.
    /// </remarks>
    internal static ScriptInstance? NewInstance(TypeSymbol? type)
    {
        if (type is null)
        {
            return null;
        }

        return NewInstance(type, RuntimeLayout.Of(type));
    }

    /// <summary>The same, when the layout is already to hand.</summary>
    /// <param name="type">The type.</param>
    /// <param name="layout">Its layout.</param>
    /// <returns>The instance.</returns>
    internal static ScriptInstance NewInstance(TypeSymbol type, RuntimeLayout layout)
    {
        var instance = new ScriptInstance(type, layout.Shapes);

        for (int i = 0; i < layout.StructFields.Length; i++)
        {
            if (layout.StructFields[i] is { } nested)
            {
                instance.Write(i, Value.Ref(NewInstance(nested)));
            }
        }

        return instance;
    }

    /// <summary>Finds a field by name, anywhere in the chain.</summary>
    /// <remarks>
    /// Up the chain and not only on the type itself: a message on Exception is a field an
    /// OutOfRangeException has, and looking only at what the derived type declares finds nothing
    /// and writes nowhere.
    /// </remarks>
    internal static FieldSymbol? FieldOf(TypeSymbol? type, string field)
    {
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            foreach (Symbol member in at.Members)
            {
                if (member is FieldSymbol declared && declared.Name == field)
                {
                    return declared;
                }
            }
        }

        return null;
    }
}
