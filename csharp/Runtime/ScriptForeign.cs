#nullable enable
namespace ASL.Runtime;

using ASL.Semantics;

/// <summary>An object belonging to the host, held by a script that cannot see inside it.</summary>
/// <remarks>
/// <para>
/// A script says <c>GameObject thing = Scene.Find("Player")</c> and then reads <c>thing.Name</c>, and
/// nothing in the language knows what a <c>GameObject</c> is. It does not have to: the type is
/// declared in ASL with every member <c>extern</c>, so the compiler type-checks the script against a
/// shape, and at run time each of those members is a host function that takes this object as its
/// receiver and does the real work in the host.
/// </para>
/// <para>
/// <b>Why not reflection.</b> Asking a <c>Type</c> for a property at run time is the obvious way and
/// it cannot be shipped: a phone forbids it, and a trimmer removes the member nobody appears to call.
/// So every member is a delegate somebody registered, which is a little more to write and works
/// everywhere. Writing them is a job for a generator, not a person.
/// </para>
/// </remarks>
public sealed class ScriptForeign : ScriptObject
{
    /// <inheritdoc/>
    public override ObjectKind Kind => ObjectKind.Foreign;

    /// <summary>What it is.</summary>
    public object Target { get; }

    /// <summary>Wraps one host object.</summary>
    /// <param name="target">The object.</param>
    /// <param name="type">The ASL type standing for it, when one was declared.</param>
    public ScriptForeign(object target, TypeSymbol? type = null)
    {
        Target = target;
        Type = type;
    }

    /// <inheritdoc/>
    public override string ToString() => Target.ToString() ?? Type?.Name ?? "foreign";
}
