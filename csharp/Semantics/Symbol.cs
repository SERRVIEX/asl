#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>What a symbol declares.</summary>
public enum SymbolKind : byte
{
    /// <summary>A module.</summary>
    Module,

    /// <summary>A class, struct, interface, enum or delegate.</summary>
    Type,

    /// <summary>A generic parameter.</summary>
    TypeParameter,

    /// <summary>A field.</summary>
    Field,

    /// <summary>A method.</summary>
    Method,

    /// <summary>A constructor.</summary>
    Constructor,

    /// <summary>An operator overload.</summary>
    Operator,

    /// <summary>A user-defined conversion.</summary>
    Conversion,

    /// <summary>One name in an enumeration. (8 is no kind: ASLX stores the kinds by number, and it was a signal's,
    /// which the language no longer has.)</summary>
    EnumMember = 9,

    /// <summary>A parameter.</summary>
    Parameter,

    /// <summary>A local variable.</summary>
    Local,
}

/// <summary>
/// Which sort of aggregate a type symbol is.
/// </summary>
/// <remarks>
/// Five sorts, one symbol class. They differ in semantics and share almost everything structural — a
/// name, a scope, type parameters, members, an access, a base and an interface list — so five
/// parallel classes would be five copies of the same lookup and the same generic machinery.
/// </remarks>
public enum AggregateKind : byte
{
    /// <summary>A reference type.</summary>
    Class,

    /// <summary>A value type.</summary>
    Struct,

    /// <summary>A contract.</summary>
    Interface,

    /// <summary>An enumeration.</summary>
    Enum,

    /// <summary>A named function type.</summary>
    Delegate,
}

/// <summary>Anything with a name that something else can refer to.</summary>
public abstract class Symbol
{
    /// <summary>What this declares.</summary>
    public SymbolKind Kind { get; }

    /// <summary>Its name.</summary>
    public string Name { get; }

    /// <summary>What contains it.</summary>
    public Symbol? Container { get; set; }

    /// <summary>Where it was declared.</summary>
    public Span Span { get; set; }

    /// <summary>The file it was declared in, so a note can point at it from another one.</summary>
    public SourceFile? File { get; set; }

    /// <summary>Its modifiers.</summary>
    public Modifier Modifiers { get; set; }

    /// <summary>The attributes written above it, as syntax.</summary>
    /// <remarks>
    /// Kept as written rather than folded into values, because most of them are read by a tool in
    /// another process: what an attribute means is the reader's question, and the compiler's job is
    /// only to carry it. The handful the compiler itself acts on — <c>Sequential</c>, <c>Obsolete</c>
    /// — ask by name.
    /// </remarks>
    public IReadOnlyList<AttributeSyntax> Attributes { get; set; } = [];

    /// <summary>True when it belongs to the type rather than to an instance.</summary>
    public bool IsStatic => (Modifiers & Modifier.Static) != 0;

    /// <summary>
    /// Its name qualified by everything containing it.
    /// </summary>
    /// <remarks>
    /// What a diagnostic prints and what metadata records, so a name is unambiguous across modules.
    /// </remarks>
    public string QualifiedName => Container is null or ModuleSymbol { Name.Length: 0 }
        ? Name
        : Container.QualifiedName + "." + Name;

    /// <summary>Creates a symbol.</summary>
    /// <param name="kind">What it declares.</param>
    /// <param name="name">Its name.</param>
    protected Symbol(SymbolKind kind, string name)
    {
        Kind = kind;
        Name = name;
    }

    /// <summary>Whether an attribute of this name was written.</summary>
    /// <param name="name">The attribute's name, without the <c>@</c>.</param>
    /// <returns>Whether it is there.</returns>
    public bool HasAttribute(string name)
        => Attributes.Any(a => a.Type is NamedTypeSyntax { Segments.Count: > 0 } named
            && string.Equals(named.Segments[^1].Name, name, StringComparison.Ordinal));

    /// <inheritdoc/>
    public override string ToString() => $"{Kind} {QualifiedName}";
}

/// <summary>A module: a named scope holding types.</summary>
public sealed class ModuleSymbol : Symbol
{
    private readonly Dictionary<string, List<TypeSymbol>> _types = new(StringComparer.Ordinal);

    /// <summary>Every type it declares, in declaration order within each name.</summary>
    public IEnumerable<TypeSymbol> Types => _types.Values.SelectMany(t => t);

    /// <summary>How many types it declares.</summary>
    public int TypeCount => _types.Values.Sum(t => t.Count);

    /// <summary>Creates a module.</summary>
    /// <param name="name">Its dotted name.</param>
    public ModuleSymbol(string name)
        : base(SymbolKind.Module, name)
    {
    }

    /// <summary>Declares a type in this module.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it was added; false when one of the same name and arity is already here.</returns>
    /// <remarks>
    /// A name may be declared more than once, at different arities: <c>Task</c> and
    /// <c>Task&lt;T&gt;</c> are two types with one name, and the standard library depends on it —
    /// a task is a task whether or not its body brought something back. A table keyed by name alone
    /// makes the second one a duplicate.
    /// </remarks>
    public bool Declare(TypeSymbol type)
    {
        if (!_types.TryGetValue(type.Name, out List<TypeSymbol>? overloads))
        {
            _types[type.Name] = [type];
            return true;
        }

        if (overloads.Any(t => t.OwnArity == type.OwnArity))
        {
            return false;
        }

        overloads.Add(type);
        return true;
    }

    /// <summary>Finds a type by name, and optionally by how many arguments were written.</summary>
    /// <param name="name">The simple name.</param>
    /// <param name="arity">How many type arguments; -1 to take whichever is declared.</param>
    /// <returns>The type, or null.</returns>
    /// <remarks>
    /// An arity of -1 prefers the non-generic one, because that is what a bare name most often means
    /// and because an arity mismatch is reported where the arguments were written rather than here.
    /// </remarks>
    public TypeSymbol? Find(string name, int arity = -1)
    {
        if (!_types.TryGetValue(name, out List<TypeSymbol>? overloads))
        {
            return null;
        }

        if (arity >= 0)
        {
            // What the writer counted is only what the type declares for itself: a nested type's
            // first parameters come from its enclosing type and are never written.
            return overloads.FirstOrDefault(t => t.OwnArity == arity) ?? overloads[0];
        }

        return overloads.FirstOrDefault(t => t.OwnArity == 0) ?? overloads[0];
    }
}

/// <summary>A generic parameter.</summary>
public sealed class TypeParameterSymbol : Symbol
{
    /// <summary>Its position in its owner's list.</summary>
    public int Ordinal { get; }

    /// <summary>What it must extend, if anything.</summary>
    public ASLType? BaseConstraint { get; set; }

    /// <summary>What it must implement.</summary>
    public IReadOnlyList<ASLType> InterfaceConstraints { get; set; } = [];

    /// <summary>Creates a type parameter.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="ordinal">Its position in the list, which is how substitution finds it.</param>
    public TypeParameterSymbol(string name, int ordinal)
        : base(SymbolKind.TypeParameter, name) => Ordinal = ordinal;
}

/// <summary>A class, struct, interface, enum or delegate.</summary>
public sealed class TypeSymbol : Symbol
{
    /// <summary>Which sort of aggregate it is.</summary>
    public AggregateKind AggregateKind { get; }

    /// <summary>Its generic parameters.</summary>
    /// <remarks>
    /// A nested type's begin with its enclosing type's — see <see cref="InheritedTypeParameters"/>.
    /// </remarks>
    public IReadOnlyList<TypeParameterSymbol> TypeParameters { get; set; } = [];

    /// <summary>
    /// How many of <see cref="TypeParameters"/> came from the enclosing type.
    /// </summary>
    /// <remarks>
    /// <para>
    /// <c>class Pair</c> inside <c>class Box&lt;T&gt;</c> is not one type — it is one per <c>T</c>,
    /// because its members can say <c>T</c>. So <c>Box&lt;int&gt;.Pair</c> and
    /// <c>Box&lt;string&gt;.Pair</c> are different types, and the only way to say that is for
    /// <c>Pair</c> to have a <c>T</c> of its own that the enclosing type supplies.
    /// </para>
    /// <para>
    /// Nobody ever writes them: inside <c>Box&lt;T&gt;</c>, <c>Pair</c> already means
    /// <c>Box&lt;T&gt;.Pair</c>, and from outside <c>Box&lt;int&gt;.Pair</c> says it once at the
    /// front. They are supplied where a name is resolved, which is why this count has to survive.
    /// </para>
    /// </remarks>
    public int InheritedTypeParameters { get; set; }

    /// <summary>How many type arguments it takes in total.</summary>
    public int Arity => TypeParameters.Count;

    /// <summary>The generic this is one instantiation of, when it is one.</summary>
    /// <remarks>
    /// <c>Map&lt;int, string&gt;</c> is a type of its own, not the generic seen through a lens. An
    /// object records the type it was made from, and one <c>Map</c> for every set of arguments means
    /// a field declared <c>TKey</c> is read as whatever the generic said rather than as what it
    /// holds — and means a type test cannot tell one instantiation from another, because there is
    /// only one.
    /// </remarks>
    public TypeSymbol? InstantiatedFrom { get; set; }

    /// <summary>What its parameters were given, when it is an instantiation.</summary>
    public IReadOnlyList<ASLType> TypeArguments { get; set; } = [];

    /// <summary>
    /// The type it is, when that is not simply itself at its own parameters.
    /// </summary>
    /// <remarks>
    /// Set only on an instantiation, where the answer is the closed aggregate it was made for.
    /// </remarks>
    public AggregateType? ConstructedSelf
    {
        get => _constructedSelf;
        set
        {
            _constructedSelf = value;
            if (value is not null) value.Constructed = this;
        }
    }

    private AggregateType? _constructedSelf;

    /// <summary>
    /// How many type parameters it declares for itself, as written.
    /// </summary>
    /// <remarks>
    /// Read off the syntax, before any of them exist as symbols, because two things need it before
    /// then: telling <c>Task</c> from <c>Task&lt;T&gt;</c> when they are declared, and finding which
    /// of the two a name means. It is also what a use site counts, since the inherited ones are
    /// never written.
    /// </remarks>
    public int OwnArity { get; set; }

    /// <summary>Whether the language declared it rather than a source file.</summary>
    /// <remarks>
    /// It has no syntax, so every pass that walks a declaration must skip it — and a diagnostic
    /// pointing at it has nowhere to point.
    /// </remarks>
    public bool IsBuiltIn { get; init; }

    /// <summary>What it extends, if anything.</summary>
    public ASLType? BaseType { get; set; }

    /// <summary>What it implements.</summary>
    public IReadOnlyList<ASLType> Interfaces { get; set; } = [];

    /// <summary>What an enum stores its values as.</summary>
    public ASLType? BackingType { get; set; }

    /// <summary>Whether it is a <c>flags</c> enum: its members are bits, combined with <c>|</c>, <c>&amp;</c>, <c>^</c> and <c>~</c>.</summary>
    public bool IsFlags { get; set; }

    /// <summary>Its members, in declaration order.</summary>
    public List<Symbol> Members { get; } = [];

    /// <summary>The syntax it was declared by, kept so bodies can be bound after every name is known.</summary>
    public TypeDeclaration? Declaration { get; set; }

    /// <summary>Whether it is an object type: a shape declared (<c>type Card = { ... };</c>) or an object
    /// literal's own (<c>let a = { d: 23 };</c>).</summary>
    public bool IsShape { get; set; }

    /// <summary>
    /// The declaration in whatever form it took, including the ones that are not class bodies.
    /// </summary>
    /// <remarks>
    /// A generic delegate has type parameters and no member list, so a field typed only for class
    /// declarations skips it — and its parameters are then never declared, which shows up much later
    /// as `T does not name a type`.
    /// </remarks>
    public MemberDeclaration? Syntax { get; set; }

    /// <summary>The symbol this extends, when it extends an aggregate.</summary>
    public TypeSymbol? BaseSymbol => (BaseType as AggregateType)?.Definition;

    /// <summary>Creates a type.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="aggregateKind">Which sort it is.</param>
    public TypeSymbol(string name, AggregateKind aggregateKind)
        : base(SymbolKind.Type, name) => AggregateKind = aggregateKind;

    /// <summary>
    /// Indexes a member that belongs to another type.
    /// </summary>
    /// <param name="member">The member.</param>
    /// <remarks>
    /// An instantiation shares the generic's members: a field is the same field, and only what it
    /// MEANS differs — its meaning being the arguments this type records, which the layout reads.
    /// Shared rather than copied, because the bound body names those symbols and a clone would leave
    /// every reference in it pointing at something nothing runs.
    /// </remarks>
    public void ShareMember(Symbol member) => Members.Add(member);

    /// <summary>
    /// The members of one name, including the ones inherited.
    /// </summary>
    /// <remarks>
    /// Walks the base chain and stops at the first type that declares the name, rather than
    /// gathering every match. A derived member hides a base one of the same name, and returning both
    /// would make overload resolution consider a member the language says is not visible.
    /// </remarks>
    /// <param name="name">The name to look for.</param>
    /// <returns>The matching members, or empty.</returns>
    public IReadOnlyList<Symbol> Lookup(string name)
    {
        for (TypeSymbol? type = this; type is not null; type = type.BaseSymbol)
        {
            var found = type.Members.Where(m => string.Equals(m.Name, name, StringComparison.Ordinal)).ToList();
            if (found.Count > 0)
            {
                return found;
            }
        }

        return [];
    }

    /// <summary>Whether this type is, or descends from, another.</summary>
    /// <param name="other">The type to test against.</param>
    /// <returns>Whether it is assignable to it by inheritance.</returns>
    public bool DerivesFrom(TypeSymbol other)
    {
        for (TypeSymbol? type = this; type is not null; type = type.BaseSymbol)
        {
            if (ReferenceEquals(type, other))
            {
                return true;
            }

            if (type.Interfaces.OfType<AggregateType>().Any(i => i.Definition.DerivesFrom(other)))
            {
                return true;
            }
        }

        return false;
    }
}

/// <summary>A field.</summary>
public sealed class FieldSymbol : Symbol
{
    /// <summary>Its type.</summary>
    public ASLType Type { get; set; }

    /// <summary>Its initial value, if it was given one.</summary>
    public Expression? Initializer { get; set; }

    /// <summary>A shape's field an object literal may leave out (<c>price?: int</c>): its default then.</summary>
    public bool IsOptional { get; set; }

    /// <summary>Whether its type is its initializer's (none was written), worked out before the bodies are bound.</summary>
    public bool IsInferred { get; set; }

    /// <summary>A script's own `let`: set where its line stands in the script, its initializer only its type.</summary>
    public bool SetByScript { get; set; }

    /// <summary>An inferred field's initializer, bound once to find the type and kept for the initializer itself.</summary>
    public BoundExpression? InferredInitializer { get; set; }

    /// <summary>
    /// What a <c>const</c> comes to, worked out once and written into every place that reads it.
    /// </summary>
    /// <remarks>
    /// Its storage still exists, so a library compiled against it and anything reflecting on it still
    /// find it — what changes is that no expression in this compilation loads it. A const in a loop
    /// is then an operand rather than a static slot resolved and read once per iteration.
    /// </remarks>
    public BoundLiteral? Constant { get; set; }

    /// <summary>Whether it was declared <c>const</c>.</summary>
    public bool IsConstant => (Modifiers & Modifier.Const) != 0;

    /// <summary>Where its storage sits in an instance, or among the statics.</summary>
    public int SlotIndex { get; set; } = -1;

    /// <summary>Creates a field.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="type">Its type.</param>
    public FieldSymbol(string name, ASLType type)
        : base(SymbolKind.Field, name) => Type = type;
}

/// <summary>One name in an enumeration.</summary>
public sealed class EnumMemberSymbol : Symbol
{
    /// <summary>Its value.</summary>
    public long Value { get; set; }

    /// <summary>Creates an enum member.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="value">Its value.</param>
    public EnumMemberSymbol(string name, long value)
        : base(SymbolKind.EnumMember, name) => Value = value;
}

/// <summary>A parameter.</summary>
public sealed class ParameterSymbol : Symbol
{
    /// <summary>Its type.</summary>
    public ASLType Type { get; set; }

    /// <summary>Its position in the list.</summary>
    public int Ordinal { get; }

    /// <summary>How it is passed.</summary>
    public ParameterMode Mode { get; set; }

    /// <summary>Whether it takes the rest of the arguments.</summary>
    public bool IsVarargs { get; set; }

    /// <summary>Whether it must be given by name.</summary>
    public bool IsNamed { get; set; }

    /// <summary>Which <c>{ }</c> group it belongs to, counted from one; zero is positional.</summary>
    public byte Group { get; set; }

    /// <summary>The labelled group it belongs to.</summary>
    public string GroupLabel { get; set; } = string.Empty;

    /// <summary>Its value when the caller gives none.</summary>
    public Expression? DefaultValue { get; set; }

    /// <summary>The name its body knows it by: a destructured field's own (<c>{ "aria-label": ariaLabel }</c>), or its name.</summary>
    public string LocalName { get; set; } = string.Empty;

    /// <summary>The name in scope in its body.</summary>
    public string ScopeName => LocalName.Length > 0 ? LocalName : Name;

    /// <summary>
    /// The rest of destructured props (<c>{ style, ...rest }: ViewProps</c>): an object of the fields given that no other
    /// member of its group takes, the others not there (null).
    /// </summary>
    public bool IsPropsRest { get; set; }

    /// <summary>
    /// The object type a destructured parameter's group is (<c>ViewProps</c> of <c>{ style }: ViewProps</c>): a field of
    /// it no member of the group takes may still be given, as TypeScript lets a function take only some of its props.
    /// </summary>
    public ASLType? GroupProps { get; set; }

    /// <summary>Creates a parameter.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="type">Its type.</param>
    /// <param name="ordinal">Its position.</param>
    public ParameterSymbol(string name, ASLType type, int ordinal)
        : base(SymbolKind.Parameter, name)
    {
        Type = type;
        Ordinal = ordinal;
    }
}

/// <summary>A local variable.</summary>
public sealed class LocalSymbol : Symbol
{
    /// <summary>Its type.</summary>
    public ASLType Type { get; set; }

    /// <summary>Whether its value is folded into every use.</summary>
    public bool IsConst { get; set; }

    /// <summary>Whether it has been given a value.</summary>
    public bool IsAssigned { get; set; }

    /// <summary>How many times the body writes to it.</summary>
    /// <remarks>
    /// Counted so a closure can refuse to capture something that is assigned afterwards: a capture is
    /// by value, so a later write would not be seen inside and an earlier one would change what was
    /// captured depending on where the closure sits.
    /// </remarks>
    public int WriteCount { get; set; }

    /// <summary>Which slot holds it in the frame.</summary>
    public int SlotIndex { get; set; } = -1;

    /// <summary>For a variable an anonymous function shares: the <c>Value</c> field of the
    /// <c>Captured&lt;T&gt;</c> it lives in (its <see cref="Type"/>); every use reads or writes that.</summary>
    public FieldSymbol? SharedValue { get; set; }

    /// <summary>For a shared variable, the type it holds.</summary>
    public ASLType? SharedType { get; set; }

    /// <summary>Whether it is a ref local (<c>ref p = ref items[i];</c>): another name for a variable, not one of its own.</summary>
    public bool IsRef { get; set; }

    /// <summary>Whether it is a <c>ref final</c> local: it reads through and is never written.</summary>
    public bool IsRefFinal { get; set; }

    /// <summary>Creates a local.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="type">Its type.</param>
    public LocalSymbol(string name, ASLType type)
        : base(SymbolKind.Local, name) => Type = type;
}

/// <summary>A method, constructor, operator or conversion.</summary>
/// <remarks>
/// One class for all four, because all four overload and so all four are compared by signature
/// rather than by name.
/// </remarks>
public sealed class MethodSymbol : Symbol
{
    private ASLType _returnType = null!;

    /// <summary>
    /// The classes an extern may make and answer with no <c>new</c> anywhere (<c>TOML.parse</c>'s <c>TomlTable</c>): those
    /// its answer is, holds as an array's items or names in a union. None for a method with a body.
    /// </summary>
    public IEnumerable<TypeSymbol> MadeByExtern()
    {
        if ((Modifiers & Modifier.Extern) == 0) yield break;
        var pending = new Stack<ASLType>();
        pending.Push(ReturnType);
        while (pending.Count > 0)
        {
            switch (pending.Pop())
            {
                case AggregateType { Definition: { AggregateKind: AggregateKind.Class, IsShape: false } made }:
                    yield return made;
                    break;
                case ArrayType array:
                    pending.Push(array.Element);
                    break;
                case NullableType nullable:
                    pending.Push(nullable.Element);
                    break;
                case UnionType union:
                    foreach (ASLType member in union.Members) pending.Push(member);
                    break;
            }
        }
    }

    /// <summary>Whether this is the generated body of a file's top-level statements.</summary>
    public bool IsScriptBody { get; set; }

    /// <summary>What it says of one of its parameters when it returns true (<c>x is Card</c>): which one, and what it
    /// is then; null for most.</summary>
    public (int Parameter, ASLType Type)? Predicate { get; set; }

    /// <summary>What it returns: for a function written without it, worked out from its returns the first
    /// time it is asked.</summary>
    public ASLType ReturnType
    {
        get
        {
            if (InferReturn is { } infer)
            {
                // Asked again while working it out (it calls itself), it reads as what it was before: the error type
                InferReturn = null;
                _returnType = infer();
            }

            return _returnType;
        }
        set
        {
            InferReturn = null;
            _returnType = value;
        }
    }

    /// <summary>What works out the return type when it was not written; null once it has been.</summary>
    public Func<ASLType>? InferReturn { get; set; }

    /// <summary>The operation the runtime performs for it, if it is not written in ASL.</summary>
    public Intrinsic Intrinsic { get; init; }

    /// <summary>Whether it was made by monomorphisation rather than written.</summary>
    /// <remarks>
    /// It is a member of its type so a library can carry it, and it must never be a candidate for
    /// anything the source names — which its name, carrying angle brackets, already guarantees.
    /// </remarks>
    public bool IsInstantiation { get; set; }

    /// <summary>The generic this was made from, so dispatch can go the other way.</summary>
    public MethodSymbol? InstantiatedFrom { get; set; }

    /// <summary>The method's own concrete type arguments at a generic call site.</summary>
    public IReadOnlyList<ASLType> TypeArguments { get; set; } = [];

    /// <summary>Which operator this overloads, for <see cref="SymbolKind.Operator"/>.</summary>
    public TokenKind Operator { get; set; } = TokenKind.EndOfFile;

    /// <summary>Whether it is the indexer, <c>self[i]</c>.</summary>
    public bool IsIndexer { get; set; }

    /// <summary>Whether it is the indexer's setter.</summary>
    public bool IsIndexerSet { get; set; }

    /// <summary>Whether it is the in-place form of an operator, such as <c>+=</c>.</summary>
    public bool IsCompoundOperator { get; set; }

    /// <summary>Whether a conversion applies without being asked for.</summary>
    /// <remarks>
    /// Only ever true for <see cref="SymbolKind.Conversion"/>. An explicit one exists but is found
    /// only by a cast, which is what keeps a lossy conversion out of the middle of an expression.
    /// </remarks>
    public bool IsImplicitConversion { get; set; }

    /// <summary>Its generic parameters.</summary>
    public IReadOnlyList<TypeParameterSymbol> TypeParameters { get; set; } = [];

    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSymbol> Parameters { get; set; } = [];

    /// <summary>Whether it is a property's getter.</summary>
    public bool IsPropertyGet { get; set; }

    /// <summary>Whether it is a property's setter.</summary>
    public bool IsPropertySet { get; set; }

    /// <summary>The syntax of its body, bound after every name is known.</summary>
    public BlockStatement? Body { get; set; }

    /// <summary>Where its code sits once generated.</summary>
    public int MethodIndex { get; set; } = -1;

    /// <summary>
    /// The signature that decides whether two members are the same one.
    /// </summary>
    /// <remarks>
    /// Name and parameter types, not the return type. Two methods differing only in what they return
    /// cannot both be called from the same expression, so the language does not let them coexist —
    /// and a signature that included the return type would let them.
    /// </remarks>
    public string Signature => $"{Name}({string.Join(", ", Parameters.Select(p => p.Type))})";

    /// <summary>Creates a method-like symbol.</summary>
    /// <param name="kind">Which of the four it is.</param>
    /// <param name="name">Its name.</param>
    public MethodSymbol(SymbolKind kind, string name)
        : base(kind, name)
    {
    }
}
