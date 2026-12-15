#nullable enable
using System;

namespace ASL;

/// <summary>Says a script may hold one of these, or reach one of its members.</summary>
/// <remarks>
/// <para>
/// <b>Opt in, and at whichever grain suits.</b> On a class or a struct it exposes the type; on a
/// member it exposes that member. Marking only the type takes every public member, which is what most
/// types want; marking members instead — with <see cref="Members"/> set to
/// <see cref="ASLMembers.Marked"/> — exposes exactly the ones named, which is what a type with a large
/// surface and a small useful part wants.
/// </para>
/// <para>
/// <b>A boundary that exposed everything by default would not be a boundary.</b> What a script may
/// reach for is a decision, and this is where it is written. The binding generator reads these and
/// writes the registrations, so nothing about a marked type is discovered at run time and the host
/// still publishes ahead of time and survives trimming.
/// </para>
/// <para>
/// <b>Declared here rather than emitted by the generator.</b> A generator that writes its own marker
/// puts a copy in every assembly that uses it — an editor and the host it references would each
/// declare one, and a type marked in one would carry a different attribute from the one the other
/// looks for. One declaration, in the assembly everything already references, cannot go wrong that way.
/// </para>
/// </remarks>
/// <example>
/// <code>
/// [ASLExpose(Module = "UI")]
/// public sealed class Button : Native
/// {
///     [ASLExpose(Name = "Of")]
///     public Button(string caption) =&gt; Caption = caption;
///
///     public string Caption { get; set; }
///
///     [ASLIgnore]
///     public Action&lt;Element&gt; Apply { get; set; }
/// }
/// </code>
/// </example>
/// <remarks>
/// <para>
/// <b>Constructors are opt-in even on an all-public type.</b> A widget has half a dozen of them and the
/// script side has one name per argument count, so which of them a script may call is a choice — and
/// unlike a property there is no name to tell them apart by, which is why the mark carries one.
/// </para>
/// </remarks>
[AttributeUsage(
    AttributeTargets.Class | AttributeTargets.Struct | AttributeTargets.Constructor
        | AttributeTargets.Method | AttributeTargets.Property | AttributeTargets.Field,
    Inherited = false)]
public sealed class ASLExposeAttribute : Attribute
{
    /// <summary>Gets or sets what the script calls it, if not its own name.</summary>
    /// <remarks>
    /// A constructor has no name of its own, so it becomes a static factory called <c>New</c> unless
    /// this says otherwise — <c>Of</c>, <c>From</c>, whatever reads best at the call site.
    /// </remarks>
    public string? Name { get; set; }

    /// <summary>Gets or sets which script module the type belongs to.</summary>
    /// <remarks>
    /// Meaningless on a member, which belongs to whatever module its type was put in. Left unset, the
    /// type lands in the registry's own module rather than in its host namespace — a script's modules are
    /// named for what a script should see, and that is rarely the same shape as an assembly's.
    /// </remarks>
    public string? Module { get; set; }

    /// <summary>Gets or sets which of a type's members are exposed.</summary>
    public ASLMembers Members { get; set; } = ASLMembers.Public;

    /// <summary>Gets or sets whether the script may write to it as well as read it.</summary>
    /// <remarks>
    /// <b>Read-only where a setter would be a lie.</b> A property a script can set but the host
    /// ignores is worse than one it cannot set at all, because the script has no way to find out.
    /// </remarks>
    public bool ReadOnly { get; set; }
}

/// <summary>Which of a type's members a script may reach.</summary>
public enum ASLMembers
{
    /// <summary>Every public property, method and field.</summary>
    /// <remarks>What most types want: the public surface is already the decision about what is usable.</remarks>
    Public,

    /// <summary>Only the ones carrying <see cref="ASLExposeAttribute"/> themselves.</summary>
    /// <remarks>
    /// For a type whose public surface is large and whose useful part is small — a control with thirty
    /// properties of which a script has business with four.
    /// </remarks>
    Marked,
}

/// <summary>Keeps one member out of what a script can reach.</summary>
/// <remarks>
/// <b>For the members that cannot cross.</b> A delegate a script has no way to build, a type the
/// registry does not know, something whose setter has an order it must be called in — leaving these to
/// be generated produces either code that does not compile or a member that misbehaves the first time
/// a script touches it. Marking them says so once, next to the member, where the person adding the
/// next one will see it.
/// </remarks>
[AttributeUsage(
    AttributeTargets.Method | AttributeTargets.Property | AttributeTargets.Field,
    Inherited = false)]
public sealed class ASLIgnoreAttribute : Attribute
{
}
