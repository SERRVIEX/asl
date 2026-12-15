#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Resolves a written type to a real one, in the scope of one file and one type.</summary>
/// <remarks>
/// <para>
/// A name is looked for in a fixed order: the type parameters in scope, then the members of the
/// enclosing type and its bases, then the aliases the file declared, then the file's own module,
/// then whatever it imported. The order is what decides which <c>List</c> a file means when two
/// modules offer one, and putting the nearest scope first is what makes a type parameter shadow a
/// type of the same name rather than the other way round.
/// </para>
/// <para>
/// A name that resolves to nothing reports once and yields the error type, which absorbs everything
/// done to it afterwards — so a misspelled type produces one diagnostic rather than one per use.
/// </para>
/// </remarks>
public sealed class TypeScope
{
    private readonly Compilation _compilation;
    private readonly ParsedFile _file;
    private readonly TypeSymbol? _type;
    private readonly MethodSymbol? _method;
    private readonly List<IReadOnlyList<TypeParameterSymbol>> _typeParameters = [];

    /// <summary>The file the name was written in.</summary>
    public SourceFile File => _file.File;

    /// <summary>The type it resolves names in, or null at a module's top.</summary>
    public TypeSymbol? Container => _type;

    /// <summary>Creates a scope.</summary>
    /// <param name="compilation">Everything being compiled.</param>
    /// <param name="file">The file the name was written in.</param>
    /// <param name="type">The type it was written inside, if any.</param>
    /// <param name="method">
    /// The method it was written inside, if any, so that method's own type parameters are in scope.
    /// </param>
    public TypeScope(
        Compilation compilation, ParsedFile file, TypeSymbol? type, MethodSymbol? method = null)
    {
        _compilation = compilation;
        _file = file;
        _type = type;
        _method = method;
    }

    /// <summary>Runs something with extra type parameters in scope.</summary>
    /// <param name="parameters">The parameters to add.</param>
    /// <remarks>
    /// For a method's own parameters, and for a type's while its constraints are being resolved —
    /// the point at which the type does not yet carry them. Anything the enclosing types declare is
    /// found without this.
    /// </remarks>
    /// <param name="body">What to run.</param>
    public void WithTypeParameters(IReadOnlyList<TypeParameterSymbol> parameters, Action body)
    {
        if (parameters.Count == 0)
        {
            body();
            return;
        }

        _typeParameters.Add(parameters);
        try
        {
            body();
        }
        finally
        {
            _typeParameters.RemoveAt(_typeParameters.Count - 1);
        }
    }

    /// <summary>Looks a type name up without reporting when it finds nothing.</summary>
    /// <param name="name">The simple or dotted name.</param>
    /// <returns>The type, or null.</returns>
    /// <remarks>
    /// For the places that are asking a question rather than resolving a type: whether a bare name is
    /// a type before deciding it is a module, and whether it is one before reporting it unknown.
    /// </remarks>
    public TypeSymbol? FindTypeSilently(string name)
        => Find([new NameSegment(name, default, [])]);

    /// <summary>Resolves a bare name used as a type, arguments and all.</summary>
    /// <param name="name">The name as written.</param>
    /// <param name="typeArguments">What was written between the angle brackets.</param>
    /// <param name="span">Where, for a diagnostic.</param>
    /// <returns>The definition and the instantiation, or null when the name is not a type.</returns>
    /// <remarks>
    /// The arguments are part of the question, not decoration on the answer: <c>Task</c> and
    /// <c>Task&lt;T&gt;</c> are two types with one name, so resolving the name and then applying the
    /// arguments picks the wrong one and instantiates it with arguments it does not take.
    /// </remarks>
    public (TypeSymbol Definition, ASLType Type)? FindTypeUse(
        string name, IReadOnlyList<TypeSyntax> typeArguments, Span span)
    {
        var syntax = new NamedTypeSyntax
        {
            Segments = [new NameSegment(name, span, typeArguments)],
            Span = span,
        };

        if (Find(syntax.Segments) is not { } found)
        {
            return null;
        }

        // An alias in an expression is the type it names: `type Clock = System.DateTime;` then
        // `Clock.fromUnixMilliseconds(0)` reaches DateTime's static members
        if (found.Declaration?.AliasOf is not null
            || found.Declaration is null && _compilation.KnownAlias(found) is not null)
        {
            if (ResolveNamed(syntax) is AggregateType aliased)
            {
                return (aliased.Definition, aliased);
            }
        }

        // Written with no arguments where it takes some: the name means the type as it stands, which
        // is what `Context.s_next` inside `Context<T>` says. An arity mistake in an expression is
        // reported where a type is written, not where one is named.
        return (found, typeArguments.Count == 0 && found.Arity > 0
            ? _compilation.Types.SelfType(found)
            : Instantiate(found, syntax));
    }

    /// <summary>Resolves a written type.</summary>
    /// <param name="syntax">What was written.</param>
    /// <returns>The type, or the error type when it did not resolve.</returns>
    public ASLType ResolveType(TypeSyntax syntax)
    {
        TypeSystem types = _compilation.Types;

        switch (syntax)
        {
            case PredefinedTypeSyntax predefined:
                return Predefined(predefined.Keyword);

            case TupleTypeSyntax tuple:
                return types.Tuple([.. tuple.Items.Select(ResolveType)]);

            case ArrayTypeSyntax array:
                return types.Array(array.Element is null ? types.Error : ResolveType(array.Element), array.Rank);

            case NullableTypeSyntax nullable:
                return types.Nullable(nullable.Element is null ? types.Error : ResolveType(nullable.Element));

            case NamedTypeSyntax named:
                return ResolveNamed(named);

            case LiteralTypeSyntax literal:
                return literal.Literal switch
                {
                    TokenKind.StringLiteral => types.Literal(types.String, Literals.Text(literal.Text), literal.Text),
                    TokenKind.IntLiteral => types.Literal(types.Int, Literals.Integer(literal.Text).Value, literal.Text),
                    TokenKind.DoubleLiteral => types.Literal(types.Double, Literals.Real(literal.Text), literal.Text),
                    TokenKind.True => types.Literal(types.Bool, true, "true"),
                    TokenKind.False => types.Literal(types.Bool, false, "false"),
                    _ => types.Null,
                };

            case UnionTypeSyntax union:
                return types.Union(union.Members.Select(ResolveType));

            // `keyof Card`: the names of its fields, `"title" | "price"`
            case KeyofTypeSyntax keyof:
                {
                    ASLType of = ResolveType(keyof.Type);
                    if (of.IsError) return of;
                    if (of is RecordType record) return record.Key;
                    if (of is AggregateType { Definition: var definition } && definition.AggregateKind is not AggregateKind.Delegate
                        && definition.Members.Where(m => !m.IsStatic && (m.Modifiers & Modifier.Public) != 0 && m is FieldSymbol or MethodSymbol { IsPropertyGet: true })
                            .Select(m => m.Name).Distinct().ToList() is { Count: > 0 } names)
                    {
                        return types.Union(names.Select(n => types.Literal(types.String, n, "\"" + n + "\"")));
                    }

                    _compilation.Diagnostics.Error(DiagId.CannotConvert, keyof.Span, $"'{of}' has no fields to name", File);
                    return types.Error;
                }

            // `x is Card`: a bool, saying what x is when it is true (the method keeps that)
            case PredicateTypeSyntax:
                return types.Bool;

            case IntersectionTypeSyntax:
                return _compilation.ObjectTypeOf(syntax, this, _type);

            case ObjectTypeSyntax shape:
                return types.Aggregate(_compilation.ObjectType(
                    [.. shape.Fields.Select(f => (f.Name, f.Optional, ResolveType(f.Type)))], _type, _file.File));

            default:
                return types.Error;
        }
    }

    /// <summary>
    /// Whether a name is one of TypeScript's utility types over object types (<c>Omit&lt;T, K&gt;</c>, <c>Pick&lt;T, K&gt;</c>,
    /// <c>Partial&lt;T&gt;</c>, <c>Required&lt;T&gt;</c>), and not a type of that name in scope.
    /// </summary>
    internal bool IsUtilityType(TypeSyntax syntax)
        => syntax is NamedTypeSyntax { Segments: [{ Name: var name, TypeArguments: var arguments }] } named
           && (name is "Omit" or "Pick" && arguments.Count == 2 || name is "Partial" or "Required" && arguments.Count == 1)
           && FindTypeParameter(name) is null && Find(named.Segments) is null;

    private ASLType Predefined(TokenKind keyword) => keyword switch
    {
        TokenKind.Void => _compilation.Types.Void,
        TokenKind.Bool => _compilation.Types.Bool,
        TokenKind.Byte => _compilation.Types.Byte,
        TokenKind.Int => _compilation.Types.Int,
        TokenKind.Long => _compilation.Types.Long,
        TokenKind.Float => _compilation.Types.Float,
        TokenKind.Double => _compilation.Types.Double,
        TokenKind.Char => _compilation.Types.Char,
        TokenKind.String => _compilation.Types.String,
        TokenKind.Any => _compilation.Types.Any,
        TokenKind.ObjectKeyword => _compilation.Types.Object,

        // `auto` is not a type; it is a request to infer one, and it reaches here only where the
        // grammar allowed it and the binder has not yet replaced it.
        _ => _compilation.Types.Error,
    };

    private ASLType ResolveNamed(NamedTypeSyntax syntax)
    {
        if (syntax.Segments.Count == 0)
        {
            return _compilation.Types.Error;
        }

        NameSegment first = syntax.Segments[0];

        if (syntax.Segments.Count == 1 && FindTypeParameter(first.Name) is { } parameter)
        {
            return _compilation.Types.Parameter(parameter);
        }

        if (IsUtilityType(syntax))
        {
            return _compilation.ObjectTypeOf(syntax, this, _type);
        }

        // `Record<string, int>`: fields named when it runs, each an int (and not a type of that name in scope)
        if (first is { Name: "Record", TypeArguments.Count: 2 } && syntax.Segments.Count == 1 && Find(syntax.Segments) is null)
        {
            ASLType key = ResolveType(first.TypeArguments[0]), value = ResolveType(first.TypeArguments[1]);
            if (key.IsError || value.IsError) return _compilation.Types.Error;
            if (key.Kind != TypeKind.String)
            {
                _compilation.Diagnostics.Error(DiagId.CannotConvert, first.TypeArguments[0].Span,
                    $"a Record is keyed by text: 'string', or a union of texts, not '{key}'", File);
                return _compilation.Types.Error;
            }

            return _compilation.Types.Record(key, value);
        }

        TypeSymbol? found = Find(syntax.Segments);
        if (found is null)
        {
            string written = string.Join('.', syntax.Segments.Select(s => s.Name));
            _compilation.Diagnostics.Error(
                DiagId.UnresolvedName, syntax.Span, $"'{written}' does not name a type", File);
            return _compilation.Types.Error;
        }

        // An alias means the type it names
        if (found.Declaration?.AliasOf is { } aliased)
        {
            return _compilation.AliasTarget(found, aliased);
        }

        if (found.Declaration is null && _compilation.KnownAlias(found) is { } known)
        {
            return known;
        }

        // `Promise<void>`: a promise with no value is the Promise with no type argument
        if (found.Arity == 1 && found.QualifiedName == "System.Promise"
            && syntax.Segments[^1].TypeArguments is [var only] && ResolveType(only).IsVoid
            && _compilation.FindType("System.Promise", 0) is { } plain)
        {
            return _compilation.Types.Aggregate(plain, []);
        }

        return Instantiate(found, syntax);
    }

    /// <summary>Applies the arguments a name was written with, and the ones it never writes.</summary>
    /// <remarks>
    /// A nested type's first parameters are its enclosing type's, and a name never writes those:
    /// inside <c>Box&lt;T&gt;</c>, <c>Pair</c> already means <c>Box&lt;T&gt;.Pair</c>, and from
    /// outside <c>Box&lt;int&gt;.Pair</c> says it once at the front. So they are supplied here rather
    /// than demanded of the writer.
    /// </remarks>
    private ASLType Instantiate(TypeSymbol found, NamedTypeSyntax syntax)
    {
        var arguments = new List<ASLType>(found.Arity);

        if (found.InheritedTypeParameters > 0)
        {
            arguments.AddRange(OuterArguments(found, syntax));
        }

        arguments.AddRange(syntax.Segments[^1].TypeArguments.Select(ResolveType));

        if (arguments.Count != found.Arity)
        {
            // Reported once with both counts. A generic named without its arguments is the common
            // mistake, and "takes 2, found 0" is the whole of what the writer needs.
            _compilation.Diagnostics.Error(
                DiagId.TypeArgumentCount,
                syntax.Span,
                $"'{found.Name}' takes {found.Arity} type argument"
                    + $"{(found.Arity == 1 ? "" : "s")}, found {arguments.Count}",
                File);

            // Padded with the error type, so one arity mistake does not become a second diagnostic at
            // every use of the result.
            while (arguments.Count < found.Arity)
            {
                arguments.Add(_compilation.Types.Error);
            }

            arguments.RemoveRange(found.Arity, arguments.Count - found.Arity);
        }

        _compilation.NoteConstrained(found, arguments, syntax.Span, File);
        return _compilation.Types.Aggregate(found, arguments);
    }

    private IEnumerable<ASLType> OuterArguments(TypeSymbol found, NamedTypeSyntax syntax)
    {
        // Written as `Box<int>.Pair`: the segment before the last carries them.
        if (syntax.Segments.Count > 1
            && syntax.Segments[^2].TypeArguments.Count == found.InheritedTypeParameters)
        {
            return syntax.Segments[^2].TypeArguments.Select(ResolveType);
        }

        // Written from inside the enclosing type, or one nested in it: its own parameters are what
        // the bare name means there.
        for (TypeSymbol? enclosing = _type; enclosing is not null; enclosing = enclosing.Container as TypeSymbol)
        {
            if (enclosing.TypeParameters.Count >= found.InheritedTypeParameters)
            {
                return enclosing.TypeParameters
                    .Take(found.InheritedTypeParameters)
                    .Select(_compilation.Types.Parameter);
            }
        }

        return Enumerable.Repeat(_compilation.Types.Error, found.InheritedTypeParameters);
    }

    /// <remarks>
    /// The enclosing types are read at the moment of the lookup rather than copied when the scope was
    /// made. That is not a style choice: a type's own parameters are created by the very pass that
    /// then resolves its base list, so a scope holding a snapshot would resolve
    /// <c>class Labelled&lt;T&gt; extends Box&lt;T&gt;</c> against a list that was empty when it was
    /// taken. Reading through also gives a nested type its outer type's parameters for free, with no
    /// dependency on which of the two was declared first. The method's own list comes first of all,
    /// so a method's <c>T</c> shadows its type's.
    /// </remarks>
    private TypeParameterSymbol? FindTypeParameter(string name)
    {
        // Innermost first, so a method's parameter shadows its type's of the same name.
        for (int i = _typeParameters.Count - 1; i >= 0; i--)
        {
            if (Match(_typeParameters[i], name) is { } pushed)
            {
                return pushed;
            }
        }

        if (_method is not null && Match(_method.TypeParameters, name) is { } own)
        {
            return own;
        }

        for (Symbol? owner = _type; owner is not null; owner = owner.Container)
        {
            if (owner is TypeSymbol enclosing && Match(enclosing.TypeParameters, name) is { } declared)
            {
                return declared;
            }
        }

        return null;
    }

    private static TypeParameterSymbol? Match(IReadOnlyList<TypeParameterSymbol> parameters, string name)
    {
        foreach (TypeParameterSymbol parameter in parameters)
        {
            if (string.Equals(parameter.Name, name, StringComparison.Ordinal))
            {
                return parameter;
            }
        }

        return null;
    }

    /// <summary>Resolves a written name, following the dots into nested types.</summary>
    /// <remarks>
    /// A dotted name is either a type nested in a type or a name qualified by its module, and which
    /// one it is depends only on whether the head names a type. Without the nested walk a dotted name
    /// silently resolves to its <em>first</em> segment, so <c>Events.HandlerOf</c> means
    /// <c>Events</c> — and the mistake surfaces far away, as a conversion failure at every call that
    /// passes one.
    /// </remarks>
    private TypeSymbol? Find(IReadOnlyList<NameSegment> segments)
    {
        if (segments.Count == 1)
        {
            return FindHead(segments);
        }


        // The nested reading first: `Events.HandlerOf` names a type inside a type, and the head has
        // to BE a type for that to mean anything. When it is not — `System.Exception` — the head is a
        // module and the whole thing is one qualified name.
        TypeSymbol? nested = FindHead([segments[0]]);
        for (int i = 1; i < segments.Count && nested is not null; i++)
        {
            nested = nested.Members.OfType<TypeSymbol>().FirstOrDefault(
                t => string.Equals(t.Name, segments[i].Name, StringComparison.Ordinal));
        }

        return nested ?? FindHead(segments);
    }

    private TypeSymbol? FindHead(IReadOnlyList<NameSegment> segments)
    {
        string simple = segments[0].Name;
        int arity = segments[^1].TypeArguments.Count;
        string qualified = string.Join('.', segments.Select(s => s.Name));

        // A nested type of the enclosing type, or of one of its bases.
        for (TypeSymbol? enclosing = _type; enclosing is not null; enclosing = enclosing.BaseSymbol)
        {
            if (enclosing.Members.OfType<TypeSymbol>()
                .FirstOrDefault(t => string.Equals(t.Name, simple, StringComparison.Ordinal)) is { } nested)
            {
                return nested;
            }
        }

        // The file's own module, before anything it imported: a type declared beside you wins over
        // one you asked for.
        string ownModule = string.Join('.', _file.Unit.ModuleName);
        if (_compilation.Modules.TryGetValue(ownModule, out ModuleSymbol? module)
            && module.Find(simple, arity) is { } own)
        {
            return own;
        }

        foreach (ImportSyntax import in _file.Unit.Imports)
        {
            string imported = string.Join('.', import.Parts);

            // `import { A, B } from M` brings in exactly those names; `import M` brings in the lot.
            if (import.Names.Count > 0
                && !import.Names.Any(n => string.Equals(n, simple, StringComparison.Ordinal)))
            {
                continue;
            }

            if (_compilation.Modules.TryGetValue(imported, out ModuleSymbol? source)
                && source.Find(simple, arity) is { } type)
            {
                return type;
            }
        }

        return _compilation.FindType(qualified, arity) ?? _compilation.FindType(simple, arity);
    }
}
