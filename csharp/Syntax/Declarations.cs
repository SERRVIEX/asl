#nullable enable
using System.Collections.Generic;

namespace ASL.Syntax;

using ASL.Lexing;

/// <summary>One argument to an attribute.</summary>
public sealed class AttributeArgumentSyntax : Node
{
    /// <summary>The name, or empty when positional.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>The value.</summary>
    public Expression? Value { get; set; }
}

/// <summary>An attribute on a declaration.</summary>
public sealed class AttributeSyntax : Node
{
    /// <summary>Which attribute.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>Its arguments.</summary>
    public IReadOnlyList<AttributeArgumentSyntax> Arguments { get; set; } = [];
}

/// <summary>One parameter of a method, constructor, operator or delegate.</summary>
public sealed class ParameterSyntax : Node
{
    /// <summary>Attributes on the parameter.</summary>
    public IReadOnlyList<AttributeSyntax> Attributes { get; set; } = [];

    /// <summary>How it is passed.</summary>
    public ParameterMode Mode { get; set; } = ParameterMode.Value;

    /// <summary>Whether it takes the rest of the arguments.</summary>
    public bool IsVarargs { get; set; }

    /// <summary>Whether it must be given by name.</summary>
    public bool IsNamed { get; set; }

    /// <summary>Which labelled group it belongs to.</summary>
    public byte Group { get; set; }

    /// <summary>The group's label.</summary>
    public string GroupLabel { get; set; } = string.Empty;

    /// <summary>Its value when the caller gives none.</summary>
    public Expression? DefaultValue { get; set; }

    /// <summary>Its type.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>For one taken out of a destructured parameter (<c>{ label, disabled = false }: Props</c>): the type it is
    /// a field of, its own type that field's.</summary>
    public TypeSyntax? FieldOf { get; set; }

    /// <summary>Its name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>
    /// For a field taken out of destructured props under another name (<c>{ "aria-label": ariaLabel }: ViewProps</c>): the
    /// name the body knows it by, the field's being <see cref="Name"/>; empty when they are the same.
    /// </summary>
    public string LocalName { get; set; } = string.Empty;

    /// <summary>
    /// The rest of destructured props (<c>{ style, ...rest }: ViewProps</c>): an object of every field given that no other
    /// member of the group takes.
    /// </summary>
    public bool IsPropsRest { get; set; }

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }
}

/// <summary>One type parameter, with whatever it is constrained to.</summary>
public sealed class TypeParameterSyntax : Node
{
    /// <summary>Its name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>The type it must extend, if any.</summary>
    public TypeSyntax? BaseConstraint { get; set; }

    /// <summary>The interfaces it must implement.</summary>
    public IReadOnlyList<TypeSyntax> InterfaceConstraints { get; set; } = [];
}

/// <summary>Anything declared inside a module or a type.</summary>
public abstract class MemberDeclaration : Node
{
    /// <summary>Its modifiers.</summary>
    public Modifier Modifiers { get; set; } = Modifier.None;

    /// <summary>Its name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>Attributes on it.</summary>
    public IReadOnlyList<AttributeSyntax> Attributes { get; set; } = [];

    /// <summary>The module it was declared in.</summary>
    public IReadOnlyList<string> ModuleName { get; set; } = [];
}

/// <summary>One or more fields sharing a type.</summary>
public sealed class FieldDeclaration : MemberDeclaration
{
    /// <summary>Their type.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>Whether its type is its initializer's (no type written: <c>const Styles = StyleSheet.Create(...)</c>).</summary>
    public bool Inferred { get; set; }

    /// <summary>A script's own `let`: its value only says its type, the script sets it where the line stands.</summary>
    public bool SetByScript { get; set; }

    /// <summary>A shape's field that may be left out of an object literal (<c>price?: int</c>): its default then.</summary>
    public bool Optional { get; set; }

    /// <summary>The names being declared.</summary>
    public IReadOnlyList<VariableDeclarator> Declarators { get; set; } = [];
}

/// <summary>A method, or one half of a property.</summary>
public sealed class MethodDeclaration : MemberDeclaration
{
    /// <summary>Whether this is the generated body of a file's top-level statements.</summary>
    public bool IsScriptBody { get; set; }

    /// <summary>Whether this is a property's getter.</summary>
    public bool IsPropertyGet { get; set; }

    /// <summary>Whether this is a property's setter.</summary>
    public bool IsPropertySet { get; set; }

    /// <summary>What it returns.</summary>
    public TypeSyntax? ReturnType { get; set; }

    /// <summary>Whether its return type was left out to be taken from what it returns.</summary>
    public bool InfersReturn { get; set; }

    /// <summary>Its type parameters.</summary>
    public IReadOnlyList<TypeParameterSyntax> TypeParameters { get; set; } = [];

    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];

    /// <summary>Its body, or null when abstract or on an interface.</summary>
    public BlockStatement? Body { get; set; }
}

/// <summary>A constructor.</summary>
public sealed class ConstructorDeclaration : MemberDeclaration
{
    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];

    /// <summary>Its body.</summary>
    public BlockStatement? Body { get; set; }
}

/// <summary>An operator overload.</summary>
public sealed class OperatorDeclaration : MemberDeclaration
{
    /// <summary>Which operator.</summary>
    public TokenKind Operator { get; set; } = TokenKind.Plus;

    /// <summary>Whether it is the indexer.</summary>
    public bool IsIndexer { get; set; }

    /// <summary>Whether it is the indexer's setter.</summary>
    public bool IsIndexerSet { get; set; }

    /// <summary>Whether it is the in-place form, such as <c>+=</c>.</summary>
    public bool IsCompound { get; set; }

    /// <summary>What it returns.</summary>
    public TypeSyntax? ReturnType { get; set; }

    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];

    /// <summary>Its body.</summary>
    public BlockStatement? Body { get; set; }
}

/// <summary>A user-defined conversion.</summary>
public sealed class ConversionDeclaration : MemberDeclaration
{
    /// <summary>Whether it applies without being asked for.</summary>
    public bool IsImplicit { get; set; } = true;

    /// <summary>What it converts to.</summary>
    public TypeSyntax? TargetType { get; set; }

    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];

    /// <summary>Its body.</summary>
    public BlockStatement? Body { get; set; }
}

/// <summary>What kind of type a declaration introduces.</summary>
public enum TypeDeclarationKind : byte
{
    /// <summary>A reference type.</summary>
    Class,

    /// <summary>A value type.</summary>
    Struct,

    /// <summary>A contract.</summary>
    Interface,
}

/// <summary>A class, struct or interface.</summary>
public sealed class TypeDeclaration : MemberDeclaration
{
    /// <summary>Which of the three it is.</summary>
    public TypeDeclarationKind Kind { get; set; } = TypeDeclarationKind.Class;

    /// <summary>Its type parameters.</summary>
    public IReadOnlyList<TypeParameterSyntax> TypeParameters { get; set; } = [];

    /// <summary>What it extends; classes only.</summary>
    public TypeSyntax? BaseType { get; set; }

    /// <summary>What it implements, or what an interface extends.</summary>
    public IReadOnlyList<TypeSyntax> Interfaces { get; set; } = [];

    /// <summary>Its members, in source order.</summary>
    public IReadOnlyList<MemberDeclaration> Members { get; set; } = [];

    /// <summary>
    /// Written as a shape: <c>type Card = { title: string, price?: int };</c> — a class of public fields that
    /// an object literal written where one is wanted becomes (<c>const card: Card = { title: "Wheat" };</c>).
    /// </summary>
    public bool IsShape { get; set; }

    /// <summary>
    /// For a type alias, <c>type Direction = "row" | "column";</c>: the type it names. It declares nothing of
    /// its own; its name means that type.
    /// </summary>
    public TypeSyntax? AliasOf { get; set; }

    /// <summary>
    /// For a shape written with others (<c>type PressableProps = Omit&lt;ViewProps, "style"&gt; &amp; { onPress?: Handler };</c>):
    /// the types whose fields it has as well as its own (its own winning over theirs).
    /// </summary>
    public IReadOnlyList<TypeSyntax> Includes { get; set; } = [];
}

/// <summary>One name in an enumeration.</summary>
public sealed class EnumMemberSyntax : Node
{
    /// <summary>Attributes on it.</summary>
    public IReadOnlyList<AttributeSyntax> Attributes { get; set; } = [];

    /// <summary>Its name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>Its value, or null to follow on from the one before.</summary>
    public Expression? Value { get; set; }
}

/// <summary>An enumeration.</summary>
public sealed class EnumDeclaration : MemberDeclaration
{
    /// <summary>Whether its members combine as a set of bits.</summary>
    public bool IsFlags { get; set; }

    /// <summary>What its values are stored as.</summary>
    public TypeSyntax? BackingType { get; set; }

    /// <summary>Its members, in source order.</summary>
    public IReadOnlyList<EnumMemberSyntax> Members { get; set; } = [];
}

/// <summary>A named function type.</summary>
public sealed class DelegateDeclaration : MemberDeclaration
{
    /// <summary>What it returns.</summary>
    public TypeSyntax? ReturnType { get; set; }

    /// <summary>Its type parameters.</summary>
    public IReadOnlyList<TypeParameterSyntax> TypeParameters { get; set; } = [];

    /// <summary>Its parameters.</summary>
    public IReadOnlyList<ParameterSyntax> Parameters { get; set; } = [];
}

/// <summary>Bringing another module's names into scope.</summary>
public sealed class ImportSyntax : Node
{
    /// <summary>The module's dotted name.</summary>
    public IReadOnlyList<string> Parts { get; set; } = [];

    /// <summary>The specific names imported, or empty for all of them.</summary>
    public IReadOnlyList<string> Names { get; set; } = [];

    /// <summary>Where the name list sits.</summary>
    public Span NamesSpan { get; set; }
}

/// <summary>One source file, parsed.</summary>
public sealed class CompilationUnitSyntax : Node
{
    /// <summary>The module it declares.</summary>
    public IReadOnlyList<string> ModuleName { get; set; } = [];

    /// <summary>Where the module name sits.</summary>
    public Span ModuleSpan { get; set; }

    /// <summary>Its imports.</summary>
    public IReadOnlyList<ImportSyntax> Imports { get; set; } = [];

    /// <summary>The types it declares.</summary>
    public IReadOnlyList<MemberDeclaration> Types { get; set; } = [];
}
