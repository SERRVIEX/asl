//! In the C# these are attributes a binding generator reads off host types. Rust has no
//! attributes of that kind (and no reflection), so they are plain values: what a
//! host's registration code, written or generated, says of a type or a member.

/// Says a script may hold one of these, or reach one of its members.
///
/// **Opt in, and at whichever grain suits.** On a class or a struct it exposes the type; on a
/// member it exposes that member. Marking only the type takes every public member, which is what most
/// types want; marking members instead — with [`ASLExposeAttribute::members`] set to
/// [`ASLMembers::Marked`] — exposes exactly the ones named, which is what a type with a large
/// surface and a small useful part wants.
///
/// **A boundary that exposed everything by default would not be a boundary.** What a script may
/// reach for is a decision, and this is where it is written. The binding generator reads these and
/// writes the registrations, so nothing about a marked type is discovered at run time and the host
/// still publishes ahead of time and survives trimming.
///
/// **Declared here rather than emitted by the generator.** A generator that writes its own marker
/// puts a copy in every assembly that uses it — an editor and the host it references would each
/// declare one, and a type marked in one would carry a different attribute from the one the other
/// looks for. One declaration, in the assembly everything already references, cannot go wrong that way.
///
/// ```text
/// [ASLExpose(Module = "UI")]
/// public sealed class Button : Native
/// {
///     [ASLExpose(Name = "Of")]
///     public Button(string caption) => Caption = caption;
///
///     public string Caption { get; set; }
///
///     [ASLIgnore]
///     public Action<Element> Apply { get; set; }
/// }
/// ```
///
/// **Constructors are opt-in even on an all-public type.** A widget has half a dozen of them and the
/// script side has one name per argument count, so which of them a script may call is a choice — and
/// unlike a property there is no name to tell them apart by, which is why the mark carries one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ASLExposeAttribute {
    /// Gets or sets what the script calls it, if not its own name.
    ///
    /// A constructor has no name of its own, so it becomes a static factory called `New` unless
    /// this says otherwise — `Of`, `From`, whatever reads best at the call site.
    pub name: Option<String>,

    /// Gets or sets which script module the type belongs to.
    ///
    /// Meaningless on a member, which belongs to whatever module its type was put in. Left unset, the
    /// type lands in the registry's own module rather than in its host namespace — a script's modules are
    /// named for what a script should see, and that is rarely the same shape as an assembly's.
    pub module: Option<String>,

    /// Gets or sets which of a type's members are exposed.
    pub members: ASLMembers,

    /// Gets or sets whether the script may write to it as well as read it.
    ///
    /// **Read-only where a setter would be a lie.** A property a script can set but the host
    /// ignores is worse than one it cannot set at all, because the script has no way to find out.
    pub read_only: bool,
}

impl ASLExposeAttribute {
    /// Makes one with nothing set: its own name, the registry's module, every public member, writable.
    pub fn new() -> ASLExposeAttribute {
        ASLExposeAttribute::default()
    }
}

crate::asl_named_enum! {
    /// Which of a type's members a script may reach.
    pub enum ASLMembers: i32 {
        /// Every public property, method and field.
        ///
        /// What most types want: the public surface is already the decision about what is usable.
        Public,

        /// Only the ones carrying [`ASLExposeAttribute`] themselves.
        ///
        /// For a type whose public surface is large and whose useful part is small — a control with thirty
        /// properties of which a script has business with four.
        Marked,
    }
}

/// Keeps one member out of what a script can reach.
///
/// **For the members that cannot cross.** A delegate a script has no way to build, a type the
/// registry does not know, something whose setter has an order it must be called in — leaving these to
/// be generated produces either code that does not compile or a member that misbehaves the first time
/// a script touches it. Marking them says so once, next to the member, where the person adding the
/// next one will see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ASLIgnoreAttribute;

impl ASLIgnoreAttribute {
    /// Makes one.
    pub fn new() -> ASLIgnoreAttribute {
        ASLIgnoreAttribute
    }
}
