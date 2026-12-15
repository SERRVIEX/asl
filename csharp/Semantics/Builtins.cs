#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>An operation the runtime performs itself rather than one written in ASL.</summary>
/// <remarks>
/// The value is what the generator emits and what the VM switches on, so a method carrying one is
/// never given a body and never gets a frame. Everything here is either impossible to write in the
/// language — <c>GetType</c> has no value to read it from — or quadratic if written in it:
/// <c>Join</c> and <c>Split</c> are one pass and one allocation, where the same loop in script
/// concatenates a string per element.
/// </remarks>
public enum Intrinsic : byte
{
    /// <summary>An ordinary method, with a body.</summary>
    None,

    /// <summary>Text for a value.</summary>
    ToString,

    /// <summary>Value equality.</summary>
    Equals,

    /// <summary>A hash consistent with <see cref="Equals"/>.</summary>
    GetHashCode,

    /// <summary>The runtime type handle.</summary>
    GetType,

    /// <summary><c>string.ToUpper()</c>.</summary>
    ToUpper,

    /// <summary><c>string.ToLower()</c>.</summary>
    ToLower,

    /// <summary><c>string.Substring(start, count)</c>.</summary>
    Substring,

    /// <summary><c>string.IndexOf(text)</c>.</summary>
    IndexOf,

    /// <summary><c>string.Contains(text)</c>.</summary>
    Contains,

    /// <summary><c>string.StartsWith(text)</c>.</summary>
    StartsWith,

    /// <summary><c>string.EndsWith(text)</c>.</summary>
    EndsWith,

    /// <summary><c>string.Trim()</c>.</summary>
    Trim,

    /// <summary><c>string.Replace(from, to)</c>.</summary>
    Replace,

    /// <summary><c>separator.Join(parts)</c>.</summary>
    Join,

    /// <summary><c>text.Split(separator)</c>.</summary>
    Split,

    /// <summary><c>string.CharAt(index)</c>.</summary>
    CharAt,

    /// <summary><c>JSON.parse(text)</c>: objects, arrays and numbers, as an <c>any</c>.</summary>
    JSONParse,

    /// <summary><c>JSON.stringify(value, keys?, space?)</c>.</summary>
    JSONStringify,

    /// <summary><c>Object.keys(o)</c>.</summary>
    ObjectKeys,

    /// <summary>Ordering: negative, zero or positive. Numbers and strings answer it themselves; a
    /// class answers with its own <c>CompareTo</c>.</summary>
    CompareTo,
}

/// <summary>
/// The types the language declares for itself, so no file has to be compiled for them to exist.
/// </summary>
/// <remarks>
/// <para>
/// A few things live here, for one reason each. <c>any</c> is the root every class without an
/// <c>extends</c> gets, which is what makes <c>ToString</c> a virtual a type can replace rather than
/// an operation the runtime performs on a value. <c>Type</c> is what <c>GetType</c> hands back.
/// <c>String</c> is the class behind the <c>string</c> keyword: the keyword is the spelling, the class
/// is where the members live, and there is exactly one type either way. <c>JSON</c> and <c>Object</c> are
/// the two built-in holders of statics.
/// </para>
/// <para>
/// They are described as a table and installed by walking it, rather than built one statement at a
/// time. The shape of a built-in is then the same shape a reader sees for every other one, and
/// adding an intrinsic is a row rather than a paragraph.
/// </para>
/// </remarks>
public static class Builtins
{
    /// <summary>The module every built-in that is reachable unqualified also lives in.</summary>
    public const string GlobalModule = "";

    /// <summary>The module the built-in classes are declared in.</summary>
    public const string SystemModule = "System";

    /// <summary>The root class of every reference type.</summary>
    public const string RootName = "any";

    /// <summary>The runtime type handle.</summary>
    public const string TypeHandleName = "Type";

    /// <summary>The class behind the <c>string</c> keyword.</summary>
    public const string StringName = "String";

    /// <summary><c>JSON</c>.</summary>
    public const string JSONName = "JSON";

    /// <summary><c>Object</c>.</summary>
    public const string ObjectName = "Object";

    private static readonly Param[] None = [];

    /// <summary>Every built-in type, in the order they must be created.</summary>
    /// <remarks>
    /// <c>Type</c> comes first because the root's <c>GetType</c> returns one, and a member's type has
    /// to exist before the member does.
    /// </remarks>
    private static readonly Builtin[] Table =
    [
        new(TypeHandleName, GlobalModule, Reach.Qualified, Modifier.Public | Modifier.Final,
        [
            // Fields rather than properties: nothing is computed, and a handle is read far more often
            // than it is made.
            new("name", Slot.String, Modifiers: Modifier.Public | Modifier.Final),
            new("qualifiedName", Slot.String, Modifiers: Modifier.Public | Modifier.Final),
            // What kind of type it is, as C#'s Type says: set when the handle is made, so asking is reading a field
            new("isClass", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isStruct", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isEnum", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isInterface", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isArray", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isPrimitive", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isValueType", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
            new("isGeneric", Slot.Bool, Modifiers: Modifier.Public | Modifier.Final),
        ]),

        new(StringName, SystemModule, Reach.Unqualified, Modifier.Public | Modifier.Final,
        [
            new("toUpper", Slot.String, Intrinsic.ToUpper),
            new("toLower", Slot.String, Intrinsic.ToLower),
            new("trim", Slot.String, Intrinsic.Trim),
            new("substring", Slot.String, Intrinsic.Substring, Parameters: [new("start", Slot.Int)]),
            new("substring", Slot.String, Intrinsic.Substring,
                Parameters: [new("start", Slot.Int), new("count", Slot.Int)]),
            new("indexOf", Slot.Int, Intrinsic.IndexOf, Parameters: [new("text", Slot.String)]),
            new("contains", Slot.Bool, Intrinsic.Contains, Parameters: [new("text", Slot.String)]),
            new("startsWith", Slot.Bool, Intrinsic.StartsWith, Parameters: [new("text", Slot.String)]),
            new("endsWith", Slot.Bool, Intrinsic.EndsWith, Parameters: [new("text", Slot.String)]),
            new("replace", Slot.String, Intrinsic.Replace,
                Parameters: [new("from", Slot.String), new("to", Slot.String)]),
            new("join", Slot.String, Intrinsic.Join, Parameters: [new("parts", Slot.StringArray)]),
            new("split", Slot.StringArray, Intrinsic.Split, Parameters: [new("text", Slot.String)]),
            new("charAt", Slot.Char, Intrinsic.CharAt, Parameters: [new("index", Slot.Int)]),
        ]),

        // JSON.parse(text) makes objects (an `any`), JSON.stringify(value) writes them
        new(JSONName, SystemModule, Reach.Unqualified, Modifier.Public | Modifier.Final,
        [
            new("parse", Slot.Any, Intrinsic.JSONParse, Modifier.Public | Modifier.Static, [new("text", Slot.String)]),
            new("stringify", Slot.String, Intrinsic.JSONStringify, Modifier.Public | Modifier.Static, [new("value", Slot.Any)]),
            new("stringify", Slot.String, Intrinsic.JSONStringify, Modifier.Public | Modifier.Static,
                [new("value", Slot.Any), new("keys", Slot.StringArray), new("space", Slot.Any, Optional: true)]),
        ]),

        new(ObjectName, SystemModule, Reach.Unqualified, Modifier.Public | Modifier.Final,
        [
            new("keys", Slot.StringArray, Intrinsic.ObjectKeys, Modifier.Public | Modifier.Static, [new("o", Slot.Any)]),
        ]),

        new(RootName, GlobalModule, Reach.Qualified, Modifier.Public,
        [
            // Virtual, so a type can replace them and a call through a base reaches the replacement.
            // That is the whole reason `any` is a class rather than a bare primitive.
            new("toString", Slot.String, Intrinsic.ToString, Modifier.Public | Modifier.Virtual),
            new("getHashCode", Slot.Int, Intrinsic.GetHashCode, Modifier.Public | Modifier.Virtual),
            new("getType", Slot.TypeHandle, Intrinsic.GetType, Modifier.Public | Modifier.Virtual),
            new("equals", Slot.Bool, Intrinsic.Equals, Modifier.Public | Modifier.Virtual,
                [new("other", Slot.Any)]),
            new("compareTo", Slot.Int, Intrinsic.CompareTo, Modifier.Public | Modifier.Virtual,
                [new("other", Slot.Any)]),
        ]),
    ];

    /// <summary>Declares every built-in type into a compilation.</summary>
    /// <param name="types">The type system to intern with.</param>
    /// <param name="module">Finds or creates a module by its dotted name.</param>
    /// <returns>The types created, by name.</returns>
    /// <remarks>
    /// A built-in never conflicts with a library file: <c>module System { }</c> in the standard
    /// library resolves to the same module symbol, and its own types are added beside these.
    /// </remarks>
    public static IReadOnlyDictionary<string, TypeSymbol> Declare(
        TypeSystem types, Func<string, ModuleSymbol> module)
    {
        ArgumentNullException.ThrowIfNull(types);
        ArgumentNullException.ThrowIfNull(module);

        var created = new Dictionary<string, TypeSymbol>(StringComparer.Ordinal);

        foreach (Builtin builtin in Table)
        {
            ModuleSymbol owner = module(builtin.Module);
            var type = new TypeSymbol(builtin.Name, AggregateKind.Class)
            {
                Container = owner,
                Modifiers = builtin.Modifiers,
                IsBuiltIn = true,
            };

            owner.Declare(type);
            if (builtin.Reach == Reach.Unqualified)
            {
                // The keyword spelling always reaches it, so the class spelling must too — one symbol
                // in two places, never two symbols that could disagree.
                module(GlobalModule).Declare(type);
            }

            created[builtin.Name] = type;

            foreach (Member member in builtin.Members)
            {
                type.Members.Add(Declare(member, type, types, created));
            }
        }

        return created;
    }

    private static Symbol Declare(
        Member member,
        TypeSymbol owner,
        TypeSystem types,
        IReadOnlyDictionary<string, TypeSymbol> created)
    {
        ASLType type = Resolve(member.Type, types, created);

        if (member.Intrinsic == Intrinsic.None && member.Parameters is null)
        {
            return new FieldSymbol(member.Name, type)
            {
                Container = owner,
                Modifiers = member.Modifiers,
            };
        }

        var method = new MethodSymbol(SymbolKind.Method, member.Name)
        {
            Container = owner,
            Modifiers = member.Modifiers,
            ReturnType = type,
            Intrinsic = member.Intrinsic,
        };

        Param[] parameters = member.Parameters ?? None;
        method.Parameters =
        [
            .. parameters.Select((p, i) => new ParameterSymbol(p.Name, Resolve(p.Type, types, created), i)
            {
                Container = method,
                DefaultValue = p.Optional ? new LiteralExpression { Literal = Lexing.TokenKind.Null, Text = "null" } : null,
            }),
        ];

        return method;
    }

    private static ASLType Resolve(
        Slot slot, TypeSystem types, IReadOnlyDictionary<string, TypeSymbol> created) => slot switch
        {
            Slot.Bool => types.Bool,
            Slot.Int => types.Int,
            Slot.Char => types.Char,
            Slot.String => types.String,
            Slot.Any => types.Any,
            Slot.StringArray => types.Array(types.String),
            Slot.TypeHandle => types.Aggregate(created[TypeHandleName]),
            _ => types.Void,
        };

    /// <summary>Where a built-in type is reachable from.</summary>
    private enum Reach
    {
        /// <summary>Only by the module it names.</summary>
        Qualified,

        /// <summary>By its module and unqualified, because a keyword always is.</summary>
        Unqualified,
    }

    /// <summary>How a built-in member's type is spelled without a <see cref="TypeSystem"/> to hand.</summary>
    private enum Slot
    {
        /// <summary>No type; a constructor-like member.</summary>
        Void,

        /// <summary><c>bool</c>.</summary>
        Bool,

        /// <summary><c>int</c>.</summary>
        Int,

        /// <summary><c>char</c>.</summary>
        Char,

        /// <summary><c>string</c>.</summary>
        String,

        /// <summary><c>any</c>.</summary>
        Any,

        /// <summary><c>string[]</c>.</summary>
        StringArray,

        /// <summary>The runtime type handle.</summary>
        TypeHandle,
    }

    private sealed record Param(string Name, Slot Type, bool Optional = false);

    private sealed record Member(
        string Name,
        Slot Type,
        Intrinsic Intrinsic = Intrinsic.None,
        Modifier Modifiers = Modifier.Public,
        Param[]? Parameters = null);

    private sealed record Builtin(
        string Name,
        string Module,
        Reach Reach,
        Modifier Modifiers,
        Member[] Members);
}
