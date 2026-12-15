#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Works out what one method body means: syntax in, a bound tree out.</summary>
/// <remarks>
/// <para>
/// Binding is resolving every name to the declaration it refers to, giving every expression a type,
/// choosing which overload each call means, inserting the conversions the language implies but nobody
/// wrote, and reporting the mistakes that only become visible once types are known.
/// </para>
/// <para>
/// One binder per body, because everything it carries — the local scopes, whether it is inside a
/// loop, whether it has seen a <c>yield</c> — belongs to that body and to nothing else. Bodies are
/// independent of one another by construction, which is what makes this the phase that could run in
/// parallel.
/// </para>
/// </remarks>
public sealed partial class Binder
{
    private readonly Compilation _compilation;
    private readonly TypeSystem _types;
    private readonly Conversions _conversions;
    private readonly TypeSymbol? _type;
    private readonly MethodSymbol? _method;
    private readonly ParsedFile _file;
    private readonly List<List<LocalSymbol>> _scopes = [];
    private readonly List<LocalSymbol> _allLocals = [];
    private readonly bool _isStatic;

    private int _loopDepth;
    private int _switchDepth;
    private int _catchDepth;
    private bool _sawYield;
    private bool _usesSelf;

    // The names an anonymous function in the body being bound shares with it (see SharedVariables)
    private HashSet<string> _shared = [];

    /// <summary>Whether the body yielded, and so is an iterator.</summary>
    public bool IsIterator => _sawYield;

    /// <summary>Whether the body read <c>self</c>.</summary>
    /// <remarks>
    /// What lets a method that never touches the instance be called without loading one.
    /// </remarks>
    public bool UsesSelf => _usesSelf;

    /// <summary>Every local declared anywhere in the body, in declaration order.</summary>
    /// <remarks>
    /// Kept past the scope that declared it because an iterator turns every local into a field of its
    /// state machine, and by then the frame it lived in is gone.
    /// </remarks>
    public IReadOnlyList<LocalSymbol> Locals => _allLocals;

    /// <summary>Creates a binder for one body.</summary>
    /// <param name="compilation">Everything being compiled.</param>
    /// <param name="file">The file the body was written in.</param>
    /// <param name="type">The type it belongs to, if any.</param>
    /// <param name="method">The method it belongs to, if any.</param>
    public Binder(Compilation compilation, ParsedFile file, TypeSymbol? type, MethodSymbol? method)
    {
        _compilation = compilation;
        _types = compilation.Types;
        _conversions = new Conversions(compilation.Types);
        _file = file;
        _type = type;
        _method = method;
        _isStatic = method is { IsStatic: true };
    }

    private void PushScope() => _scopes.Add([]);

    private void PopScope() => _scopes.RemoveAt(_scopes.Count - 1);

    private LocalSymbol? FindLocal(string name)
    {
        // Innermost first, so an inner block's local shadows an outer one.
        for (int i = _scopes.Count - 1; i >= 0; i--)
        {
            foreach (LocalSymbol local in _scopes[i])
            {
                if (string.Equals(local.Name, name, StringComparison.Ordinal))
                {
                    return local;
                }
            }
        }

        return null;
    }

    /// <summary>
    /// Declares a local in the innermost scope.
    /// </summary>
    /// <remarks>
    /// A local may shadow an <b>outer</b> local — that is what nested scopes are for — but not one in
    /// the same block, and not a parameter, which would make the parameter unreachable for the rest
    /// of the body.
    /// </remarks>
    private LocalSymbol DeclareLocal(string name, ASLType type, Span span, bool isConst = false, bool standsForParameter = false)
    {
        if (_scopes.Count > 0)
        {
            foreach (LocalSymbol existing in _scopes[^1])
            {
                if (string.Equals(existing.Name, name, StringComparison.Ordinal))
                {
                    Report(DiagId.DuplicateLocal, span, $"'{name}' is already declared in this block")
                        .Add(new Note(existing.Span, "the first declaration") { File = existing.File });
                    break;
                }
            }
        }

        // A shared parameter's box takes its name on purpose: from then on the name means the box
        if (_method is not null && !standsForParameter)
        {
            foreach (ParameterSymbol parameter in _method.Parameters)
            {
                if (string.Equals(parameter.ScopeName, name, StringComparison.Ordinal))
                {
                    Report(DiagId.DuplicateLocal, span, $"'{name}' is already a parameter")
                        .Add(new Note(parameter.Span, "declared here") { File = parameter.File });
                    break;
                }
            }
        }

        var local = new LocalSymbol(name, type)
        {
            Container = _method,
            Span = span,
            File = _file.File,
            IsConst = isConst,
        };

        if (_scopes.Count > 0)
        {
            _scopes[^1].Add(local);
        }

        _allLocals.Add(local);
        return local;
    }

    private List<Note> Report(DiagId id, Span span, string message)
        => _compilation.Diagnostics.Report(id, span, message, _file.File);

    // Whether the lint that needs types runs here: the file is the user's, not the library's (loaded as the library, or
    // compiled from its sources, as the editor does when one of its files is open)
    private bool Linting => _compilation.Lint && !StandardLibrary.Owns(_file.File) && !Linter.IsLibrary(_file.Unit);

    private BoundError MakeError(Span span) => new() { Type = _types.Error, Span = span };

    private ASLType ResolveTypeSyntax(TypeSyntax? syntax)
        => syntax is null
            ? _types.Error
            : new TypeScope(_compilation, _file, _type, _method).ResolveType(syntax);

    /// <summary>
    /// A literal or union value as the plain type it is held as, for operators and tests: <c>"row" | "column"</c> is a
    /// string, <c>1 | 2</c> an int. A union held as any is left as it is (it has to be narrowed first).
    /// </summary>
    private BoundExpression Plain(BoundExpression value)
    {
        if (value.Type is LiteralType literal)
        {
            return new BoundConversion { Operand = value, Type = literal.Base, Span = value.Span };
        }

        if (value.Type is UnionType union && union.Kind != TypeKind.Any)
        {
            return new BoundConversion { Operand = value, Type = _types.PrimitiveOf(union.Kind), Span = value.Span };
        }

        return value;
    }

    /// <summary>Whether a type is a literal type or a union (checked by value as well as by type).</summary>
    private static bool IsUnionLike(ASLType type) => type is LiteralType or UnionType;

    /// <summary>The types a literal type or a union is made of (any other type: itself).</summary>
    private static IReadOnlyList<ASLType> MembersOf(ASLType type)
        => type is UnionType union ? union.Members : [type];

    /// <summary>Whether a constant is a literal type's value.</summary>
    private static bool IsLiteral(BoundLiteral constant, LiteralType literal) => literal.Value switch
    {
        string text => constant.Type.Kind == TypeKind.String && constant.TextValue == text,
        long whole => constant.Type.IsIntegral && constant.IntValue == whole,
        double real => (constant.Type.IsFloatingPoint && constant.RealValue == real) || (constant.Type.IsIntegral && constant.IntValue == real),
        bool flag => constant.Type.Kind == TypeKind.Bool && constant.BoolValue == flag,
        _ => false,
    };

    /// <summary>Whether a type (a member of a union, perhaps) fits another without its value being known.</summary>
    private bool TypeFits(ASLType from, ASLType to)
    {
        if (ReferenceEquals(from, to)) return true;
        if (from.IsNull) return to.IsNull || (to is not LiteralType && to.IsReferenceType);
        if (to is LiteralType || to.IsNull) return false;
        if (to is UnionType union) return union.Members.Any(m => TypeFits(from, m));
        ASLType plain = from is LiteralType literal ? literal.Base : from;
        return _conversions.ClassifyFromLiteral(plain, to, false, 0).IsImplicit;
    }

    /// <summary>
    /// Whether a value may be given where a literal type or a union is wanted: one of its members takes it — a literal by
    /// the value being that constant, any other by its type fitting; a union's or literal's value when all of what it may
    /// hold fits.
    /// </summary>
    private bool UnionAccepts(BoundExpression value, ASLType target)
    {
        // An `any` goes in as TypeScript's does: what it holds is its own affair (ConvertUnion holds it as the union is)
        if (ReferenceEquals(value.Type, _types.Any)) return true;

        // `c ? "auto" : "none"`: each branch is what is wanted, as TypeScript checks it
        if (value is BoundConditional conditional)
        {
            (BoundExpression WhenTrue, BoundExpression WhenFalse) written = _unionBranches.TryGetValue(conditional, out var kept)
                ? kept
                : (conditional.WhenTrue, conditional.WhenFalse);
            return UnionAccepts(written.WhenTrue, target) && UnionAccepts(written.WhenFalse, target);
        }

        if (IsUnionLike(value.Type))
        {
            return MembersOf(value.Type).All(m => TypeFits(m, target));
        }

        BoundLiteral? constant = FoldConstant(value);
        foreach (ASLType wanted in MembersOf(target))
        {
            if (wanted is LiteralType literal)
            {
                if (constant is not null && !constant.IsNull && IsLiteral(constant, literal)) return true;
            }
            else if (wanted.IsNull)
            {
                if (value.Type.IsNull) return true;
            }
            else if (ConvertsImplicitly(value, wanted))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// A conversion into or out of a literal type or a union. In: checked against its members, then held as it is held
    /// (a string for a union of strings, else boxed as any). Out: only when everything it may hold fits the target
    /// (<c>"row" | "column"</c> is a string); else it has to be narrowed first (<c>if (size is int n)</c>).
    /// </summary>
    private BoundExpression ConvertUnion(BoundExpression value, ASLType target, Span span)
    {
        if (IsUnionLike(target))
        {
            if (!UnionAccepts(value, target))
            {
                string what = FoldConstant(value) is { IsNull: false } constant && constant.Type.Kind == TypeKind.String
                    ? $"\"{constant.TextValue}\"" : value.Type.ToString();
                Report(DiagId.CannotConvert, span, $"{what} is not '{target}'");
                return MakeError(span);
            }

            // An `any` first as what the union is held as (a string for a union of strings): it is unboxed when it runs
            if (ReferenceEquals(value.Type, _types.Any))
            {
                ASLType held = target is LiteralType literal ? literal.Base : _types.PrimitiveOf(target.Kind);
                if (held.Kind != TypeKind.Any) value = Convert(value, held, span);
            }

            return new BoundConversion { Operand = value, Type = target, Span = span };
        }

        if (MembersOf(value.Type).All(m => TypeFits(m, target)))
        {
            return new BoundConversion { Operand = value, Type = target, Span = span };
        }

        Report(DiagId.CannotConvert, span, $"'{value.Type}' may not be '{target}'")
            .Add(new Note(default, $"narrow it first: 'if (value is {target} it) {{ ... }}'"));
        return MakeError(span);
    }

    /// <summary>
    /// A value as a declaration with no type takes it: an object literal is an object of its own
    /// type (<c>{ d: 23, asd: "asd" }</c> a <c>{ d: int, asd: string }</c>), an array literal an array of what its items
    /// are; anything else as it is.
    /// </summary>
    private BoundExpression Natural(BoundExpression value)
    {
        if (value is BoundObjectLiteral or BoundArrayLiteral && NaturalType(value) is { } type)
        {
            return Convert(value, type, value.Span);
        }

        return value;
    }

    /// <summary>The type a literal has standing alone, or null when it cannot have one (it names a type parameter, or
    /// holds a function with no types).</summary>
    private ASLType? NaturalType(BoundExpression value)
    {
        switch (value)
        {
            case BoundObjectLiteral literal:
                {
                    var fields = new List<(string Name, ASLType Type)>(literal.Members.Count);
                    foreach ((string key, BoundExpression member) in literal.Members)
                    {
                        if (NaturalType(member) is not { } type) return null;
                        fields.Add((key, type));
                    }

                    return ObjectType(fields);
                }

            case BoundArrayLiteral listed:
                {
                    // A common element type when all items fit it and lose nothing in it; otherwise the union of their types.
                    if (listed.SplicesArrays) return null;
                    var types = new List<ASLType>(listed.Elements.Count);
                    for (int i = 0; i < listed.Elements.Count; i++)
                    {
                        BoundExpression element = listed.Elements[i];
                        if (IsSpread(listed, i)) { types.Add(SpreadItem(element)); continue; }
                        if ((element.Type.IsNull ? _types.Null : NaturalType(element)) is not { } type) return null;
                        types.Add(type);
                    }

                    ASLType common = types.FirstOrDefault(t => types.All(item => Keeps(item, t)) && ItemsFit(listed, t))
                        ?? (types.Count == 0 ? _types.Any : _types.Union(types));
                    return _types.Array(common);
                }

            // A function whose parameters are typed has its own type, as a declaration gives it (`{ twice: (x: int) =>
            // x * 2 }`); one whose parameters have none cannot say
            case BoundAnonymousMethod { Type.Kind: TypeKind.Any } anonymous:
                return NaturalDelegate(anonymous);

            case BoundUntypedLambda lambda:
                return DynamicLambda(lambda).Type;
        }

        // `{ a: null }`: nothing says what it will hold
        if (value.Type.IsNull) return _types.Any;
        if (value.Type.IsVoid || value.Type.IsError || HasTypeParameter(value.Type)) return null;
        return value.Type;
    }

    private static bool HasTypeParameter(ASLType type) => type switch
    {
        TypeParameterType => true,
        ArrayType array => HasTypeParameter(array.Element),
        NullableType nullable => HasTypeParameter(nullable.Element),
        AggregateType aggregate => aggregate.TypeArguments.Any(HasTypeParameter),
        _ => false,
    };

    /// <summary>The object type with these fields, a member of the type that first makes one (as a closure's type is: what
    /// makes it part of the program).</summary>
    private AggregateType ObjectType(IReadOnlyList<(string Name, ASLType Type)> fields)
        => ObjectType([.. fields.Select(f => (f.Name, false, f.Type))]);

    private AggregateType ObjectType(IReadOnlyList<(string Name, bool Optional, ASLType Type)> fields)
    {
        TypeSymbol shape = _compilation.ObjectType(fields, _type, _file.File);
        if (_trial == 0 && _type is not null && _compilation.UnplacedObjectTypes.Remove(shape))
        {
            shape.Container = _type;
            _type.Members.Add(shape);
        }

        return _types.Aggregate(shape);
    }

    /// <summary>Whether an object type has what another needs: every field it may not leave out, of a type that goes
    /// into the other's; null when it does, else what is wrong.</summary>
    private string? ShapeFits(ASLType given, ASLType wanted, int depth)
    {
        if (ShapeOf(given) is not { } givenShape || ShapeOf(wanted) is not { } wantedShape)
        {
            return "it is not an object type";
        }

        // A field's type as this instance has it: `Box<int>`'s `value: T` an int
        ASLType FieldType(FieldSymbol field, ASLType owner)
            => owner is AggregateType { TypeArguments.Count: > 0 } generic ? Substituted(field.Type, generic) : field.Type;

        foreach (FieldSymbol field in wantedShape.Members.OfType<FieldSymbol>())
        {
            FieldSymbol? found = givenShape.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == field.Name);
            if (found is null)
            {
                if (field.IsOptional) continue;
                return $"it has no '{field.Name}'";
            }

            ASLType has = FieldType(found, given);
            ASLType needs = FieldType(field, wanted);
            if (ReferenceEquals(has, needs) || _conversions.HasImplicit(has, needs)) continue;
            if (depth < 8 && ShapeOf(has) is not null && ShapeOf(needs) is not null && ShapeFits(has, needs, depth + 1) is null) continue;
            if (depth < 8 && has is ArrayType { Element: var from } && needs is ArrayType { Element: var to }
                && ShapeOf(from) is not null && ShapeOf(to) is not null && ShapeFits(from, to, depth + 1) is null) continue;
            return $"its '{field.Name}' is a '{has}', not a '{needs}'";
        }

        return null;
    }

    // Whether an object going into another object type keeps every field it has (`{ width, color }` in a `{ color }` is
    // without its width); what is no object loses nothing
    private static bool Keeps(ASLType given, ASLType wanted, int depth = 0)
    {
        if (ReferenceEquals(given, wanted) || depth >= 8) return true;
        if (given is NullableType { Element: var value }) return Keeps(value, wanted, depth);
        if (wanted is NullableType { Element: var held }) return Keeps(given, held, depth);
        if (given is ArrayType { Element: var from } && wanted is ArrayType { Element: var to }) return Keeps(from, to, depth + 1);
        if (ShapeOf(given) is not { } givenShape || ShapeOf(wanted) is not { } wantedShape) return true;
        var fields = wantedShape.Members.OfType<FieldSymbol>().ToList();
        return givenShape.Members.OfType<FieldSymbol>()
            .All(has => fields.Find(f => f.Name == has.Name) is { } field && Keeps(has.Type, field.Type, depth + 1));
    }

    // A value as an array: itself when it is one, an array literal made the array of its own type; null for anything else
    private BoundExpression? ArrayFor(BoundExpression value) => value switch
    {
        BoundArrayLiteral { SplicesArrays: false } listed when NaturalType(listed) is ArrayType natural => MakeArray(listed, natural),
        _ when value.Type is ArrayType { Rank: 1 } => value,
        _ => null,
    };

    // Whether every item of an array literal is a `type` (a spread one's items)
    private bool ItemsFit(BoundArrayLiteral listed, ASLType type)
        => listed.Elements.Select((e, i) => IsSpread(listed, i)
            ? e.IsError || _conversions.HasImplicit(SpreadItem(e), type)
            : ConvertsImplicitly(e, type)).All(fits => fits);

    /// <summary>An array literal made the array wanted, each item converted to what it holds; one with spread elements
    /// made by <c>Arrays.spread</c>, each item converted to it here.</summary>
    private BoundExpression MakeArray(BoundArrayLiteral listed, ArrayType array)
    {
        if (array.Items is { } items)
        {
            // A tuple: as many items as it has, each its own type (held as the array of their union)
            if (listed.Spreads.Contains(true) || listed.Elements.Count != items.Count)
            {
                Report(DiagId.CannotConvert, listed.Span, listed.Spreads.Contains(true)
                    ? $"a '{array}' is written item by item, not spread"
                    : $"a '{array}' has {items.Count} item{(items.Count == 1 ? "" : "s")}, and this has {listed.Elements.Count}");
                return MakeError(listed.Span);
            }

            return new BoundArrayCreation
            {
                ElementType = array.Element,
                Elements = [.. listed.Elements.Select((e, i) => Convert(Convert(e, items[i], e.Span), array.Element, e.Span))],
                Length = new BoundLiteral { Type = _types.Int, IntValue = items.Count, Span = listed.Span },
                Type = array, Span = listed.Span,
            };
        }

        if (!listed.Spreads.Contains(true)) return MakeItems(listed, array);
        var parts = new List<BoundExpression>(listed.Elements.Count);
        for (int i = 0; i < listed.Elements.Count; i++)
        {
            BoundExpression element = listed.Elements[i];
            if (!IsSpread(listed, i))
            {
                parts.Add(Convert(Convert(element, array.Element, element.Span), _types.Any, element.Span));
                continue;
            }

            if (!element.IsError && !_conversions.HasImplicit(SpreadItem(element), array.Element))
            {
                Report(DiagId.CannotConvert, element.Span, $"the items of '{element.Type}' are not '{array.Element}'");
                return MakeError(listed.Span);
            }

            parts.Add(Convert(element, _types.Any, element.Span));
        }

        if (ArrayMethods("spread") is not [MethodSymbol spread, ..]) return MakeError(listed.Span);
        BoundExpression Items(ASLType type, IReadOnlyList<BoundExpression> items) => new BoundArrayCreation
        {
            ElementType = type, Elements = items, Type = _types.Array(type), Span = listed.Span,
            Length = new BoundLiteral { Type = _types.Int, IntValue = items.Count, Span = listed.Span },
        };

        return new BoundCall
        {
            Method = spread, MethodTypeArguments = [array.Element], StaticOwner = _types.Aggregate((TypeSymbol)spread.Container!, []),
            Arguments = [new BoundArgument(Items(_types.Any, parts), ParameterMode.Value),
                new BoundArgument(Items(_types.Bool, [.. listed.Elements.Select((_, i) => (BoundExpression)new BoundLiteral
                    { Type = _types.Bool, BoolValue = IsSpread(listed, i), Span = listed.Span })]), ParameterMode.Value)],
            Type = array, Span = listed.Span,
        };
    }

    private BoundExpression MakeItems(BoundArrayLiteral listed, ArrayType array) => new BoundArrayCreation
    {
        ElementType = array.Element,
        Elements = [.. listed.Elements.Select(e => Convert(e, array.Element, e.Span))],
        Length = new BoundLiteral { Type = _types.Int, IntValue = listed.Elements.Count, Span = listed.Span },
        Type = array,
        Span = listed.Span,
    };

    /// <summary>A literal standing alone: of its own type (<see cref="NaturalType"/>), with what it is made as kept for
    /// when nothing converts it (<c>{ a: 1 }.a</c>, <c>"" + [1, 2]</c>); <c>any</c> when it cannot have one.</summary>
    private BoundExpression Typed(BoundExpression literal)
    {
        literal.Type = _types.Any;
        if (NaturalType(literal) is { } natural)
        {
            literal.Type = natural;
            BoundExpression made = literal switch
            {
                BoundObjectLiteral written when natural is AggregateType aggregate => MakeShape(written, aggregate, aggregate.Definition),
                BoundArrayLiteral listed when natural is ArrayType array => MakeArray(listed, array),
                _ => literal,
            };
            if (literal is BoundObjectLiteral o) o.Natural = made;
            if (literal is BoundArrayLiteral a) a.Natural = made;
        }

        return literal;
    }

    /// <summary>The shape a type is (<c>type Card = { ... };</c>), or null.</summary>
    private static TypeSymbol? ShapeOf(ASLType type)
        => type is AggregateType { Definition: { IsShape: true } shape } ? shape : null;

    /// <summary>Whether an object literal makes a shape: each of its keys one of the shape's fields, its value fitting
    /// that field, and every field that may not be left out given.</summary>
    // `target` is the shape as it is wanted: a generic one's fields are read at its arguments (`Job<string>`'s `item: T`
    // is a string)
    private bool FitsShape(BoundObjectLiteral literal, TypeSymbol shape, ASLType target, Func<BoundExpression, ASLType, bool> fits)
    {
        var fields = shape.Members.OfType<FieldSymbol>().ToList();
        IReadOnlyList<ASLType> arguments = target is AggregateType { TypeArguments.Count: > 0 } generic ? generic.TypeArguments : [];
        foreach ((string key, BoundExpression value) in literal.Members)
        {
            if (fields.Find(f => f.Name == key) is not { } field
                || !fits(value, arguments.Count > 0 ? _types.Substitute(field.Type, arguments) : field.Type)) return false;
        }

        return fields.All(f => f.IsOptional || literal.Members.Any(m => m.Key == f.Name));
    }

    /// <summary>
    /// An object literal made into a shape: a new one, each given field set to its value (converted to the field's type);
    /// a key that is no field and a field that may not be left out and is are reported.
    /// </summary>
    private BoundExpression MakeShape(BoundObjectLiteral literal, AggregateType target, TypeSymbol shape)
    {
        var fields = shape.Members.OfType<FieldSymbol>().ToList();
        var receiver = new BoundConditionalReceiver { Type = target, Span = literal.Span, Category = ValueCategory.Variable };
        var actions = new List<BoundExpression>(literal.Members.Count);
        bool failed = false;
        foreach ((string key, BoundExpression value) in literal.Members)
        {
            if (fields.Find(f => f.Name == key) is not { } field)
            {
                Report(DiagId.UnknownMember, value.Span, $"'{shape.Name}' has no field '{key}'")
                    .Add(new Note(default, $"its fields: {string.Join(", ", fields.Select(f => f.Name + (f.IsOptional ? "?" : "")))}"));
                failed = true;
                continue;
            }

            // A generic one's fields as this instance has them (`Box<int>`'s `value: T` an int)
            ASLType fieldType = target.TypeArguments.Count > 0 ? Substituted(field.Type, target) : field.Type;
            actions.Add(new BoundAssignment
            {
                Target = new BoundFieldAccess { Target = receiver, Field = field, Type = fieldType, Span = value.Span, Category = ValueCategory.Variable },
                Value = Convert(value, fieldType, value.Span),
                Type = fieldType,
                Span = value.Span,
            });
        }

        foreach (FieldSymbol missing in fields.Where(f => !f.IsOptional && !literal.Members.Any(m => m.Key == f.Name)))
        {
            Report(DiagId.CannotConvert, literal.Span, $"'{shape.Name}' needs '{missing.Name}'")
                .Add(new Note(default, $"give it, or make it one that may be left out: '{missing.Name}?: {missing.Type}'"));
            failed = true;
        }

        if (failed) return MakeError(literal.Span);
        return new BoundInitializedCreation
        {
            Creation = new BoundObjectCreation { Type = target, Span = literal.Span },
            Receiver = receiver,
            Actions = actions,
            Type = target,
            Span = literal.Span,
        };
    }

    /// <summary>
    /// Applies an implicit conversion, or reports why it could not.
    /// </summary>
    /// <remarks>
    /// Always returns a node of the target type, so a failure costs one diagnostic and never changes
    /// the shape of the tree — every caller can go on reading the result as if it had worked.
    /// </remarks>
    // The function types a union (or a nullable one) may hold, in the order written
    private static List<ASLType>? FunctionChoices(ASLType target)
    {
        ASLType held = target is NullableType nullable ? nullable.Element : target;
        if (held is not UnionType union) return null;
        List<ASLType> functions = [.. union.Members.Where(m => m is AggregateType { Definition.AggregateKind: AggregateKind.Delegate })];
        // (one is enough beside other types: `PressableStyle | any`, a function of its state or a style)
        return functions.Count > 1 || (functions.Count == 1 && union.Members.Count > 1) ? functions : null;
    }

    // Whether a union of functions holds `any` too, which a function that is none of them still is
    private static bool FunctionChoicesHoldAny(ASLType target)
        => (target is NullableType nullable ? nullable.Element : target) is UnionType union && union.Members.Any(m => m.Kind == TypeKind.Any);

    private BoundExpression Convert(BoundExpression value, ASLType target, Span span)
    {
        if (value.IsError || target.IsError)
        {
            return value;
        }

        // Into a Record<string, V> and out of one (BinderRecords)
        if (!ReferenceEquals(value.Type, target) && (target is RecordType || value.Type is RecordType))
        {
            return ConvertRecord(value, target, span);
        }

        // An object or array literal put in an `any` (or an `object`) is an object of its own type
        if (target.Kind == TypeKind.Any && value is BoundObjectLiteral or BoundArrayLiteral && !(value is BoundArrayLiteral { SplicesArrays: true })
            && !(value is BoundObjectLiteral && target is UnionType { Members: var members } && members.Any(m => ShapeOf(m) is not null)))
        {
            if (NaturalType(value) is not { } natural)
            {
                Report(DiagId.CannotConvert, value.Span, "this object's type cannot be told: a function in it has no type of its own")
                    .Add(new Note(default, "type the function's parameters, or give the object a type: 'const o: Handlers = { ... };'"));
                return MakeError(span);
            }

            return Convert(Convert(value, natural, span), target, span);
        }

        // An element's children put in an `any` (`children?: any`): an `any[]`, as they are where an `any[]` is wanted,
        // what takes them spreading the lists among them
        if (target.Kind == TypeKind.Any && value is BoundArrayLiteral { SplicesArrays: true } children)
        {
            return Convert(MakeArray(children, _types.Array(_types.Any)), target, span);
        }

        // A function written in place where a union of function types is wanted (`((e: Event) => void) | TextHandler`):
        // the first of them it is, so `is` tells them apart (TypeScript would give it the type they share)
        if ((value is BoundUntypedLambda or BoundAnonymousMethod { Type.Kind: TypeKind.Any }
                || value.Type is AggregateType { Definition.AggregateKind: AggregateKind.Delegate })
            && FunctionChoices(target) is { Count: > 0 } functions && !functions.Contains(value.Type))
        {
            // (one written in place is given the type again: an object literal gives its functions their own first)
            BoundExpression Into(ASLType choice)
                => value is BoundAnonymousMethod written ? BindAnonymousMethodTo(written, choice, span) : Convert(value, choice, span);

            // A function value that already is one of them, but for its name (`(e: any) => void` where `HandlerOf` is
            // one), stays that one: it is not made to take what the first of them passes
            if (value is not (BoundUntypedLambda or BoundAnonymousMethod)
                && functions.FirstOrDefault(f => _conversions.SameFunctionFrame(value.Type, f)) is { } same)
            {
                // (made that one through an `any`: a delegate keeps the type it was made as, which is what `is` tests)
                BoundExpression made = ReferenceEquals(value.Type, same) ? value : Convert(Convert(value, _types.Any, span), same, span);
                return new BoundConversion { Operand = made, Type = target, Span = span };
            }

            // (one whose parameters are written as a member's is that member before one an `any` parameter only takes:
            // `(e: any) => e.layout` is the `HandlerOf` of `LayoutHandler | HandlerOf`)
            foreach (ASLType choice in functions.OrderBy(f => DelegateInvokeOf(f) is { } takes && ParametersFit(value, takes, f, strict: true) ? 0 : 1))
            {
                int reported = _compilation.Diagnostics.Count;
                _trial++;
                bool clean;
                try
                {
                    clean = !Into(choice).IsError && _compilation.Diagnostics.Count == reported;
                }
                finally
                {
                    _trial--;
                    _compilation.Diagnostics.TruncateTo(reported);
                }

                if (clean)
                {
                    return new BoundConversion { Operand = Into(choice), Type = target, Span = span };
                }
            }

            // None of them, where the union holds `any` too (Pressable's `style`: a function of its state or a style): that
            if (!FunctionChoicesHoldAny(target))
            {
                Report(DiagId.HandlerMismatch, span, $"this function is none of '{target}'");
                return MakeError(span);
            }
        }

        // An anonymous method has no type until it meets a delegate; this is where it gets one.
        if (value is BoundAnonymousMethod anonymous && value.Type.Kind == TypeKind.Any)
        {
            if (target.Kind == TypeKind.Any) return Convert(DynamicAnonymous(anonymous), target, span);

            return BindAnonymousMethodTo(anonymous, target, span);
        }

        if (value is BoundUntypedLambda lambda)
        {
            if (_dynamicLambdas.TryGetValue(lambda, out BoundAnonymousMethod? made) && ReferenceEquals(made.Type, target)) return made;
            return target.Kind == TypeKind.Any
                ? Convert(DynamicLambda(lambda), target, span)
                : BindUntypedLambdaTo(lambda, target, span);
        }

        // `[a, b]` where an array is wanted is that array: dependencies (`any[]`), each item
        // converted to the element type
        // (An element's children, which splice, only where the items are `any`: what takes them spreads
        // lists itself.)
        if (value is BoundArrayLiteral listed && target is ArrayType array
            && (!listed.SplicesArrays || array.Element.Kind == TypeKind.Any))
        {
            return MakeArray(listed, array);
        }

        // `c ? "column" : "row"` where a union or an object type is wanted: each branch is what is wanted,
        // so two literals are the union's members and two object literals its shape, not first the string or the
        // object type the two had in common
        if (value is BoundConditional conditional && !ReferenceEquals(value.Type, target)
            && (IsUnionLike(target) || target is NullableType || ShapeOf(target) is not null))
        {
            // Two object types made their union: each branch as it was written, to be what is wanted
            (BoundExpression WhenTrue, BoundExpression WhenFalse) written = _unionBranches.Remove(conditional, out var kept)
                ? kept
                : (conditional.WhenTrue, conditional.WhenFalse);
            BoundExpression whenTrue = Convert(written.WhenTrue, target, span);
            BoundExpression whenFalse = Convert(written.WhenFalse, target, span);
            if (whenTrue.IsError || whenFalse.IsError)
            {
                return MakeError(span);
            }

            conditional.WhenTrue = whenTrue;
            conditional.WhenFalse = whenFalse;
            conditional.Type = target;
            return conditional;
        }

        // `{ kind: "a", x: 1 }` where an `A | B` of object types is wanted: the first of them it makes, without a mistake
        if (value is BoundObjectLiteral objectLiteral && target is UnionType { Members: var choices }
            && choices.Any(c => ShapeOf(c) is not null))
        {
            foreach (ASLType choice in choices.Where(c => ShapeOf(c) is not null))
            {
                int reported = _compilation.Diagnostics.Count;
                BoundExpression made = Convert(objectLiteral, choice, span);
                bool clean = !made.IsError && _compilation.Diagnostics.Count == reported;
                _compilation.Diagnostics.TruncateTo(reported);
                if (clean)
                {
                    return new BoundConversion { Operand = made, Type = target, Span = span };
                }
            }

            Report(DiagId.CannotConvert, span, $"this object is none of '{target}'")
                .Add(new Note(default, "it has to be one of them: every field it needs, of its type, and no other"));
            return MakeError(span);
        }

        // An array where an Iterable is wanted (`Query.where(xs, ...)`): the array's items, as the language gives them
        if (target is AggregateType { Definition.AggregateKind: AggregateKind.Interface } face && ArrayFor(value) is { } items
            && ArrayAsItems(items) is { } iterable && _conversions.HasImplicit(iterable.Type, face))
        {
            return Convert(iterable, target, span);
        }

        // Into a literal type or a union: only what it may hold; out of one: when everything it may hold fits
        if (!ReferenceEquals(value.Type, target) && (IsUnionLike(target) || IsUnionLike(value.Type)))
        {
            return ConvertUnion(value, target, span);
        }

        // `{ title: "Wheat", price: 3 }` where a shape is wanted is that shape
        if (value is BoundObjectLiteral literal && ShapeOf(target) is { } shape)
        {
            return MakeShape(literal, (AggregateType)target, shape);
        }

        // An object of one object type where another is wanted: an object type is its fields, so it is that
        // type when it has every field the other needs (made it when it runs)
        if (!ReferenceEquals(value.Type, target) && ShapeOf(value.Type) is not null && ShapeOf(target) is not null)
        {
            if (ShapeFits(value.Type, target, 0) is { } missing)
            {
                Report(DiagId.CannotConvert, span, $"'{value.Type}' is not a '{target}': {missing}");
                return MakeError(span);
            }

            return ConvertExplicit(Convert(value, _types.Any, span), target, span);
        }

        // And so does a method named but not called.
        if (value is BoundMethodReference reference)
        {
            return BindMethodReferenceTo(reference, target, span);
        }

        // `const half: double = count / 2`: whole numbers divided, the fraction gone before the value widens
        if (Linting && target.IsFloatingPoint && value is BoundBinary { Operator: TokenKind.Slash, Method: null } division
            && division.Left.Type.IsIntegral && division.Right.Type.IsIntegral)
        {
            Report(DiagId.IntegerDivision, value.Span.Length == 0 ? span : value.Span,
                $"whole numbers divided: the fraction is dropped before it becomes '{target}'")
                .Add(new Note(default, "make one of them a double ('count / 2.0', or '(double)count / 2') to keep it"));
        }

        bool isIntegerLiteral = value is BoundLiteral && value.Type.IsIntegral;
        long literalValue = isIntegerLiteral ? ((BoundLiteral)value).IntValue : 0;

        if (isIntegerLiteral && target.Kind == TypeKind.Long && ((BoundLiteral)value).IsWideBitPattern)
        {
            // Reported at the literal rather than at whatever it is being assigned to: the literal is
            // the thing to change.
            Report(
                DiagId.BitPatternWidened,
                value.Span.Length == 0 ? span : value.Span,
                $"this is an int bit pattern, and widens to {literalValue} as a 'long'")
                .Add(new Note(default, "add 'L' to spell the value the digits read as, or cast if the bits are the point"));
        }

        ConversionInfo conversion =
            _conversions.ClassifyFromLiteral(value.Type, target, isIntegerLiteral, literalValue);

        if (conversion.IsIdentity || conversion.Kind == ConversionKind.ErrorTolerant)
        {
            return value;
        }

        // An `any` goes wherever it is put, checked when it runs as a cast is; an `object` must be narrowed
        if (!conversion.IsImplicit && conversion.Exists && ReferenceEquals(value.Type, _types.Any))
        {
            return ConvertExplicit(value, target, span);
        }

        if (!conversion.IsImplicit)
        {
            // A conversion that EXISTS but has to be asked for is a different mistake from one that
            // does not exist, and the fix is different too — so they are different diagnostics.
            if (conversion.Exists)
            {
                Report(
                    DiagId.NeedsCast,
                    span,
                    $"'{value.Type}' does not convert to '{target}' on its own")
                    .Add(new Note(default, $"write '({target})' to convert it explicitly"));
            }
            else
            {
                Report(DiagId.CannotConvert, span, $"cannot convert '{value.Type}' to '{target}'");
            }

            return MakeError(span);
        }

        return Fold(new BoundConversion
        {
            Operand = value,
            Type = target,
            Span = span,
            Method = conversion.Method,
            IsBoxing = conversion.Kind == ConversionKind.Boxing,
            IsStringToChars = conversion.Kind == ConversionKind.StringToChars,
            IsCharsToString = conversion.Kind == ConversionKind.CharsToString,
        });
    }

    /// <summary>Applies a conversion the source asked for with a cast.</summary>
    private BoundExpression ConvertExplicit(BoundExpression value, ASLType target, Span span)
    {
        if (value.IsError || target.IsError)
        {
            return value;
        }

        ConversionInfo conversion = _conversions.Classify(value.Type, target);
        if (conversion.IsIdentity || conversion.Kind == ConversionKind.ErrorTolerant)
        {
            return value;
        }

        if (!conversion.Exists)
        {
            Report(
                DiagId.CannotConvert,
                span,
                $"there is no conversion from '{value.Type}' to '{target}', with or without a cast");
            return MakeError(span);
        }

        return Fold(new BoundConversion
        {
            Operand = value,
            Type = target,
            Span = span,
            Method = conversion.Method,
            IsExplicit = true,
            IsBoxing = conversion.Kind == ConversionKind.Boxing,
            IsUnboxing = conversion.Kind == ConversionKind.Unboxing,
            IsStringToChars = conversion.Kind == ConversionKind.StringToChars,
            IsCharsToString = conversion.Kind == ConversionKind.CharsToString,
        });
    }

    /// <summary>Requires a condition to be a <c>bool</c>.</summary>
    /// <remarks>
    /// There is no conversion from a number, which is what makes <c>if (n = 0)</c> a diagnostic here
    /// rather than a bug that runs.
    /// </remarks>
    private BoundExpression RequireBool(BoundExpression value, string context)
    {
        value = Plain(value);
        if (value.IsError || value.Type.Kind == TypeKind.Bool)
        {
            return value;
        }

        // An `any` is true or false: null, false, 0, NaN and "" are false, anything else true
        if (ReferenceEquals(value.Type, _types.Any))
        {
            return new BoundDynamicTruthy { Value = value, Type = _types.Bool, Span = value.Span };
        }

        // A `bool?` (an optional flag, `rare?: bool`) is true only when it holds true: `value ?? false`
        if (value.Type is NullableType { Element.Kind: TypeKind.Bool })
        {
            return new BoundBinary
            {
                Operator = Lexing.TokenKind.QuestionQuestion,
                Left = value,
                Right = new BoundLiteral { Type = _types.Bool, BoolValue = false, Span = value.Span },
                Type = _types.Bool,
                Span = value.Span,
            };
        }

        Report(
            DiagId.ConditionNotBool,
            value.Span,
            $"the {context} must be 'bool', and this is '{value.Type}'")
            .Add(new Note(default, "there is no implicit conversion from a number to 'bool'"));
        return MakeError(value.Span);
    }
}
