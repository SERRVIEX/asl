#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using System.Globalization;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Exceptions in Forge: thrown objects on ASL's heap, caught where the interpreter catches them.</summary>
/// <remarks>
/// <para>
/// An instruction that can throw carries where its <c>try</c> catches, in its <c>NotTaken</c> (no branch
/// can throw, so the field is free on everything that can): a fault, or a throw inside a <c>try</c>, goes
/// there with the exception in the frame's caught word (<see cref="ForgeStack.ExceptionWord"/>), which is
/// what a landing pad reads. With nowhere to go in the frame, the exception leaves it in word 1, and the
/// call that made the frame throws it on in its own — the interpreter's unwinding, one frame at a time.
/// </para>
/// <para>
/// A fault the runtime raises itself (a null, an index outside an array, a division by zero) is an
/// object of the library's class for it, its <c>_message</c> the interpreter's own words, so a handler
/// that prints <c>e.Message</c> prints the same text either way.
/// </para>
/// </remarks>
internal static unsafe class ForgeExceptions
{
    /// <summary>The message an exception carries when Forge met something it does not run yet.</summary>
    public const string Unsupported = "Forge does not run this yet: ";

    // Each module's classes by name: two compilations each have their own System.Exception, and a fault
    // must be of the one the code catching it was compiled against
    private static readonly Dictionary<int, Dictionary<string, TypeSymbol>> Classes = [];
    private static readonly List<string> Names = [];
    private static readonly Dictionary<string, int> NameIds = new(StringComparer.Ordinal);

    /// <summary>Makes a module's classes known by name, for the faults that name one.</summary>
    public static void Register(int module, TypeSymbol type)
    {
        if (!Classes.TryGetValue(module, out Dictionary<string, TypeSymbol>? classes))
        {
            Classes[module] = classes = new Dictionary<string, TypeSymbol>(StringComparer.Ordinal);
        }

        classes.TryAdd(type.QualifiedName, type);
    }

    /// <summary>A module's class by its qualified name, or null.</summary>
    public static TypeSymbol? Class(int module, string name)
        => Classes.GetValueOrDefault(module)?.GetValueOrDefault(name);

    /// <summary>Forgets a module's classes (it is gone).</summary>
    public static void Forget(int module) => Classes.Remove(module);

    /// <summary>A name kept for messages (a field's, a method's), by number.</summary>
    public static int Name(string name)
    {
        if (!NameIds.TryGetValue(name, out int id))
        {
            id = Names.Count;
            Names.Add(name);
            NameIds[name] = id;
        }

        return id;
    }

    /// <summary>A name by its number.</summary>
    public static string NameOf(int id) => id >= 0 && id < Names.Count ? Names[id] : string.Empty;

    /// <summary>Raises a fault: an object of the named class, its message set, thrown from this instruction.</summary>
    public static ForgeInstruction* Raise(ForgeInstruction* ip, ulong* f, string type, string message)
        => Throw(ip, f, Make(f, type, message));

    /// <summary>Throws an exception from an instruction: to its catch in this frame, or out of the frame.</summary>
    public static ForgeInstruction* Throw(ForgeInstruction* ip, ulong* f, ulong* exception)
    {
        if (ip->NotTaken != null)
        {
            f[ForgeStack.ExceptionWord] = (ulong)exception;
            return ip->NotTaken;
        }

        f[1] = (ulong)exception;
        return null;
    }

    /// <summary>An exception object of the named class with this message (the class's own fields at their
    /// zero, as the interpreter's NewFault leaves them).</summary>
    public static ulong* Make(ulong* f, string type, string message)
    {
        int module = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
        Dictionary<string, TypeSymbol>? classes = Classes.GetValueOrDefault(module);
        TypeSymbol? symbol = null;
        if (classes is null || (!classes.TryGetValue(type, out symbol) && !classes.TryGetValue("System.Exception", out symbol)))
        {
            // No library: a bare object, its message lost, still something a handler can catch
            return Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindObject, 0));
        }

        RuntimeLayout layout = RuntimeLayout.Of(symbol);
        ulong* made = Sweeper.Allocate(f, 1 + layout.Shapes.Length, Sweeper.Header(Sweeper.KindObject, (ulong)ForgeTypes.Id(symbol)));
        int at = MessageIndex(layout);
        if (at >= 0)
        {
            ForgeTemporaries.Hold(made);
            made[1 + at] = (ulong)ForgeStrings.Make(f, message);
            ForgeTemporaries.Release(1);
        }

        return made;
    }

    /// <summary>What an uncaught exception says: its class, and its message.</summary>
    public static (string Type, string Message) Describe(ulong* exception)
    {
        if (exception == null || Sweeper.KindOf(*exception) != Sweeper.KindObject)
        {
            return ("System.Exception", string.Empty);
        }

        int id = (int)(*exception & 0xFFFFFFFF);
        if (id == 0)
        {
            return ("System.Exception", string.Empty);
        }

        TypeSymbol type = ForgeTypes.TypeOf(id);
        int at = MessageIndex(RuntimeLayout.Of(type));
        string message = at >= 0 && ForgeStrings.IsString((ulong*)exception[1 + at])
            ? ForgeStrings.Span((ulong*)exception[1 + at]).ToString()
            : string.Empty;
        return (type.QualifiedName, message);
    }

    /// <summary>The words "index 7 is outside an array of 3" are made from.</summary>
    public static string Outside(long index, long length, string what)
        => string.Create(CultureInfo.InvariantCulture, $"index {index} is outside {what} of {length}");

    private static int MessageIndex(RuntimeLayout layout)
    {
        foreach ((FieldSymbol field, int index) in layout.Indices)
        {
            if (string.Equals(field.Name, "_message", StringComparison.Ordinal))
            {
                return index;
            }
        }

        return -1;
    }
}
