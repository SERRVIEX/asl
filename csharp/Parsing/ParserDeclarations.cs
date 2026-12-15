#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Parsing;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Declarations: types and their members.</summary>
public sealed partial class Parser
{
    /// <summary>The type being read, for the members a property has to synthesise.</summary>
    private string _typeName = string.Empty;

    // Reading a function written in place's parameters: a name alone takes its type from the delegate, not `any`
    private bool _inFunctionParameters;

    /// <summary>
    /// Whether the type being read is an interface, where <c>get;</c> IS the declaration.
    /// </summary>
    /// <remarks>
    /// There is no body to write and no field to write it over, so the auto lowering must not run:
    /// an interface's property is a requirement, not storage.
    /// </remarks>
    private bool _inInterface;

    /// <summary>
    /// Reads one member and appends whatever it produced.
    /// </summary>
    /// <remarks>
    /// Appends rather than returns, because a property is one declaration and two members: its
    /// getter and its setter are ordinary methods once parsed, which is what lets everything
    /// downstream treat them as methods and know nothing about properties at all.
    /// </remarks>
    private void ParseMemberDeclaration(IReadOnlyList<string> moduleName, List<MemberDeclaration> into)
    {
        int start = _index;
        IReadOnlyList<AttributeSyntax> attributes = ParseAttributes();
        Modifier modifiers = ParseModifiers();

        if (StartsProperty())
        {
            ParseProperty(moduleName, attributes, modifiers, into, start);
            return;
        }

        MemberDeclaration? member = StartsShape() ? ParseShapeDeclaration() : Kind switch
        {
            TokenKind.Class => ParseTypeDeclaration(TypeDeclarationKind.Class),
            TokenKind.Struct => ParseTypeDeclaration(TypeDeclarationKind.Struct),
            TokenKind.Interface => ParseTypeDeclaration(TypeDeclarationKind.Interface),
            TokenKind.Enum or TokenKind.Flags => ParseEnumDeclaration(),
            TokenKind.Operator => ParseOperatorDeclaration(),
            TokenKind.Implicit or TokenKind.Explicit => ParseConversionDeclaration(),
            _ => ParseFieldOrMethod(),
        };

        if (member is null)
        {
            _index = start;
            return;
        }

        member.Attributes = attributes;
        member.Modifiers = modifiers;
        member.ModuleName = moduleName;
        member.Span = From(start);
        into.Add(member);
    }

    /// <summary>Whether a name and its type are followed by accessors.</summary>
    private bool StartsProperty()
    {
        if (At(TokenKind.Self) && Peek(1).Kind == TokenKind.LeftBracket) return true;
        if (!At(TokenKind.Identifier) || Peek(1).Kind != TokenKind.Colon) return false;
        int mark = _index;
        int errorsBefore = _diagnostics.Count;
        Advance();
        Advance();
        ParseType();
        bool property = At(TokenKind.LeftBrace);
        _index = mark;
        _diagnostics.TruncateTo(errorsBefore);
        return property;
    }

    /// <summary>Reads a property into its accessors.</summary>
    /// <remarks>
    /// <para>
    /// A property is one declaration and two members, and an <b>automatic</b> one is those two plus a
    /// field. <c>public width: int { get; set; }</c> becomes a private <c>&lt;width&gt;</c> and a pair
    /// of accessors that read and write it — angle brackets are not identifier characters, so no
    /// program can name that field and none can collide with it either.
    /// </para>
    /// <para>
    /// The bodies are built here rather than left to a later phase: they are ordinary bodies, and
    /// everything downstream then has one kind of accessor to handle instead of two.
    /// </para>
    /// </remarks>
    private void ParseProperty(
        IReadOnlyList<string> moduleName,
        IReadOnlyList<AttributeSyntax> attributes,
        Modifier modifiers,
        List<MemberDeclaration> into,
        int start)
    {
        Token name = At(TokenKind.Self) ? Advance() : Expect(TokenKind.Identifier, "a property name");

        bool isIndexer = name.Kind == TokenKind.Self;
        IReadOnlyList<ParameterSyntax> indexParameters = [];
        if (At(TokenKind.LeftBracket))
        {
            indexParameters = ParseIndexerParameters();
        }

        Expect(TokenKind.Colon, "':'");
        TypeSyntax type = ParseType();
        Expect(TokenKind.LeftBrace, "'{'");

        var accessors = new List<AccessorSyntax>(2);
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            Modifier accessorModifiers = ParseModifiers();

            bool isGet = At(TokenKind.Identifier) && TextOf(Current) == "get";
            bool isSet = At(TokenKind.Identifier) && TextOf(Current) == "set";

            if (!isGet && !isSet)
            {
                Error("expected 'get' or 'set'");
                Advance();
                continue;
            }

            Advance();

            BlockStatement? body = At(TokenKind.LeftBrace) ? ParseBlock() : null;
            if (body is null)
            {
                Match(TokenKind.Semicolon);
            }

            // The accessor's OWN access, not the property's. One that is read by everyone and
            // written only by its own type is the common case, and it is the reason the two halves
            // get separate modifiers at all.
            accessors.Add(new AccessorSyntax(
                isSet, accessorModifiers == Modifier.None ? modifiers : accessorModifiers, body));
        }

        Expect(TokenKind.RightBrace, "'}'");

        // `{ get; set; } = 3;`: where the field starts
        Expression? initial = null;
        if (Match(TokenKind.Equal))
        {
            initial = ParseExpression();
            Expect(TokenKind.Semicolon, "';'");
        }

        Build(moduleName, attributes, modifiers, into, type, name, isIndexer, indexParameters, accessors, initial);
        _ = start;
    }

    private void Build(
        IReadOnlyList<string> moduleName,
        IReadOnlyList<AttributeSyntax> attributes,
        Modifier modifiers,
        List<MemberDeclaration> into,
        TypeSyntax type,
        Token name,
        bool isIndexer,
        IReadOnlyList<ParameterSyntax> indexParameters,
        List<AccessorSyntax> accessors,
        Expression? initial)
    {
        AccessorSyntax? get = accessors.Cast<AccessorSyntax?>().FirstOrDefault(a => !a!.Value.IsSet);
        AccessorSyntax? set = accessors.Cast<AccessorSyntax?>().FirstOrDefault(a => a!.Value.IsSet);

        // In an interface, and on an abstract or extern member, `get;` IS the declaration: there is
        // no body to write and no field to write it over.
        bool bodiless = _inInterface
            || (modifiers & (Modifier.Abstract | Modifier.Extern)) != 0;
        bool autoGet = get is { Body: null };
        bool autoSet = set is { Body: null };
        bool anyAuto = !isIndexer && !bodiless && (autoGet || autoSet);

        if (anyAuto && ((get is { Body: not null }) || (set is { Body: not null })))
        {
            Error(
                DiagId.MixedAutoAccessor,
                name.Span,
                "a property is written either with bodies or with none, not one of each",
                "give both accessors a body, or end both with ';'");
        }

        // A `set;` with no `get;` writes a field that nothing can ever read: the field has no name a
        // program could use, and there is no accessor to return it. A set-only property with a BODY
        // is fine — the body decides what to do with the value.
        if (anyAuto && get is null)
        {
            Error(
                DiagId.WriteOnlyAuto,
                name.Span,
                "an automatic property needs a 'get' - nothing could ever read what this stores",
                "add 'get;', or give the 'set' a body that does something with the value");
        }

        string backing = string.Empty;
        if (anyAuto)
        {
            backing = "<" + TextOf(name) + ">";
            into.Add(new FieldDeclaration
            {
                Modifiers = Modifier.Private | (modifiers & Modifier.Static),
                Type = type,
                Name = backing,
                NameSpan = name.Span,
                Span = name.Span,
                ModuleName = moduleName,
                Declarators = [new VariableDeclarator(backing, name.Span, initial)],
            });
        }
        else if (initial is not null)
        {
            Error(DiagId.UnexpectedToken, initial.Span, "only an automatic property ('{ get; set; }') can start with a value",
                "give the value to the field the accessors use instead");
        }

        // A `get;`-only property still needs someone to fill the field in, and the field has no name
        // anyone could write. A private setter is that someone: the declaring type can assign the
        // property, and nothing outside it can tell the difference from a read-only one.
        if (anyAuto && autoGet && set is null)
        {
            set = new AccessorSyntax(true, Modifier.Private, null);
        }

        foreach (AccessorSyntax? accessor in new[] { get, set })
        {
            if (accessor is not { } written)
            {
                continue;
            }

            BlockStatement? body = written.Body
                ?? (anyAuto ? AutoBody(written.IsSet, backing, name, modifiers) : null);

            // The accessor's own access, and the property's everything else: a `public get` of a static
            // property is static (and of a virtual one virtual) — dropped, a static setter took an object
            // first and wrote the value somewhere else
            const Modifier Access = Modifier.Public | Modifier.Private | Modifier.Protected | Modifier.Internal;
            written = written with { Access = (written.Access & Access) | (modifiers & ~Access) };

            into.Add(MakeAccessor(
                moduleName, attributes, type, name, isIndexer, indexParameters, written, body));
        }
    }

    private MemberDeclaration MakeAccessor(
        IReadOnlyList<string> moduleName,
        IReadOnlyList<AttributeSyntax> attributes,
        TypeSyntax type,
        Token name,
        bool isIndexer,
        IReadOnlyList<ParameterSyntax> indexParameters,
        AccessorSyntax accessor,
        BlockStatement? body)
    {
        // The setter takes the index parameters and then the value, in that order, so a
        // one-dimensional indexer's setter reads `Set(index, value)`. The value arrives under the
        // name `value`, which a body refers to without ever declaring.
        IReadOnlyList<ParameterSyntax> parameters = accessor.IsSet
            ? [.. indexParameters, new ParameterSyntax { Type = type, Name = "value" }]
            : indexParameters;

        TypeSyntax returnType = accessor.IsSet
            ? new PredefinedTypeSyntax { Keyword = TokenKind.Void }
            : type;

        if (isIndexer)
        {
            // An indexer IS `operator []` — the same pair of accessors reached with brackets instead
            // of a name. Declaring it as one is what makes `a[i]` find it, since indexing looks up an
            // operator and never a property.
            return new OperatorDeclaration
            {
                Operator = TokenKind.LeftBracket,
                IsIndexer = true,
                IsIndexerSet = accessor.IsSet,
                Name = "operator[]" + (accessor.IsSet ? "=" : ""),
                NameSpan = name.Span,
                Span = name.Span,
                Attributes = attributes,
                Modifiers = accessor.Access,
                ModuleName = moduleName,
                ReturnType = returnType,
                Parameters = parameters,
                Body = body,
            };
        }

        return new MethodDeclaration
        {
            IsPropertyGet = !accessor.IsSet,
            IsPropertySet = accessor.IsSet,
            Name = TextOf(name),
            NameSpan = name.Span,
            Span = name.Span,
            Attributes = attributes,
            Modifiers = accessor.Access,
            ModuleName = moduleName,
            ReturnType = returnType,
            Parameters = parameters,
            Body = body,
        };
    }

    /// <summary><c>{ return self.&lt;Name&gt;; }</c> and <c>{ self.&lt;Name&gt; = value; }</c>.</summary>
    private BlockStatement AutoBody(bool isSet, string backing, Token name, Modifier modifiers)
    {
        // A static accessor has no `self` to read through, so the field is reached the way any static
        // member is: through the type that declares it.
        Expression owner = (modifiers & Modifier.Static) != 0
            ? new NameExpression { Name = _typeName, Span = name.Span }
            : new SelfExpression { Span = name.Span };

        var access = new MemberAccessExpression
        {
            Target = owner,
            Name = backing,
            NameSpan = name.Span,
            Span = name.Span,
        };

        Statement statement = isSet
            ? new ExpressionStatement
            {
                Expression = new AssignmentExpression
                {
                    Operator = TokenKind.Equal,
                    Target = access,
                    Value = new NameExpression { Name = "value", Span = name.Span },
                    Span = name.Span,
                },
                Span = name.Span,
            }
            : new ReturnStatement { Value = access, Span = name.Span };

        return new BlockStatement { Statements = [statement], Span = name.Span };
    }

    /// <summary>
    /// Reads any modifiers, in whatever order they were written.
    /// </summary>
    /// <remarks>
    /// Order is not enforced. <c>static public</c> and <c>public static</c> mean the same thing, and
    /// a compiler that rejected one of them would be enforcing a house style rather than a rule of
    /// the language. Whether the combination makes sense is the binder's question.
    /// </remarks>
    private Modifier ParseModifiers()
    {
        Modifier modifiers = Modifier.None;

        while (true)
        {
            Modifier one = Kind switch
            {
                TokenKind.Public => Modifier.Public,
                TokenKind.Private => Modifier.Private,
                TokenKind.Protected => Modifier.Protected,
                TokenKind.Internal => Modifier.Internal,
                TokenKind.Static => Modifier.Static,
                TokenKind.Abstract => Modifier.Abstract,
                TokenKind.Virtual => Modifier.Virtual,
                TokenKind.Override => Modifier.Override,
                TokenKind.Final => Modifier.Final,
                TokenKind.Const => Modifier.Const,
                TokenKind.Extern => Modifier.Extern,
                TokenKind.Async => Modifier.Async,
                _ => Modifier.None,
            };

            if (one == Modifier.None)
            {
                return modifiers;
            }

            const Modifier access = Modifier.Public | Modifier.Private | Modifier.Protected | Modifier.Internal;
            string written = TextOf(Current);
            if ((modifiers & one) != 0)
            {
                Error(DiagId.DuplicateModifier, Current.Span, $"'{written}' is written twice", "write it once");
            }
            else if ((one & access) != 0 && (modifiers & access) != 0)
            {
                Error(DiagId.ConflictingAccess, Current.Span, $"'{written}' after another access", "a member has one access: keep the one it needs");
            }

            Advance();
            modifiers |= one;
        }
    }

    private IReadOnlyList<AttributeSyntax> ParseAttributes()
    {
        if (!At(TokenKind.At))
        {
            return [];
        }

        var attributes = new List<AttributeSyntax>();
        while (At(TokenKind.At))
        {
            int start = _index;
            Advance();

            var attribute = new AttributeSyntax { Type = ParseType() };

            if (Match(TokenKind.LeftParen))
            {
                var arguments = new List<AttributeArgumentSyntax>();
                while (!At(TokenKind.RightParen) && !AtEnd)
                {
                    int argumentStart = _index;
                    var argument = new AttributeArgumentSyntax();

                    if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Colon)
                    {
                        Token name = Advance();
                        argument.Name = TextOf(name);
                        argument.NameSpan = name.Span;
                        Advance();
                    }

                    argument.Value = ParseExpression();
                    arguments.Add(Finish(argument, argumentStart));

                    if (!Match(TokenKind.Comma))
                    {
                        break;
                    }
                }

                Expect(TokenKind.RightParen, "')'");
                attribute.Arguments = arguments;
            }

            attributes.Add(Finish(attribute, start));
        }

        return attributes;
    }

    private TypeDeclaration ParseTypeDeclaration(TypeDeclarationKind kind)
    {
        int start = _index;
        Advance();

        var declaration = new TypeDeclaration { Kind = kind };
        Token name = Expect(TokenKind.Identifier, "a type name");
        declaration.Name = TextOf(name);
        declaration.NameSpan = name.Span;
        declaration.TypeParameters = ParseTypeParameters();

        if (Match(TokenKind.Extends))
        {
            // On a class this names the base type; on an interface it is a list of interfaces. One
            // keyword either way, because to a reader they are the same idea.
            if (kind == TypeDeclarationKind.Interface)
            {
                declaration.Interfaces = ParseTypeList();
            }
            else
            {
                declaration.BaseType = ParseType();
            }
        }

        if (Match(TokenKind.Implements))
        {
            declaration.Interfaces = ParseTypeList();
        }

        Expect(TokenKind.LeftBrace, "'{'");

        (string outerName, bool outerInterface) = (_typeName, _inInterface);
        _typeName = declaration.Name;
        _inInterface = kind == TypeDeclarationKind.Interface;

        var members = new List<MemberDeclaration>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int before = _index;
            ParseMemberDeclaration([], members);

            if (_index == before)
            {
                Error($"expected a member, found {Tokens.NameOf(Kind)}");
                Advance();
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        (_typeName, _inInterface) = (outerName, outerInterface);

        declaration.Members = members;
        return Finish(declaration, start);
    }

    private MemberDeclaration ParseEnumDeclaration()
    {
        int start = _index;
        bool isFlags = At(TokenKind.Flags);
        Advance();

        var declaration = new EnumDeclaration { IsFlags = isFlags };
        Token name = Expect(TokenKind.Identifier, "an enum name");
        declaration.Name = TextOf(name);
        declaration.NameSpan = name.Span;

        if (Match(TokenKind.Colon))
        {
            declaration.BackingType = ParseType();
        }

        Expect(TokenKind.LeftBrace, "'{'");

        var members = new List<EnumMemberSyntax>();
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int memberStart = _index;
            var member = new EnumMemberSyntax { Attributes = ParseAttributes() };

            Token memberName = Expect(TokenKind.Identifier, "an enum member name");
            member.Name = TextOf(memberName);
            member.NameSpan = memberName.Span;

            if (Match(TokenKind.Equal))
            {
                member.Value = ParseExpression();
            }

            members.Add(Finish(member, memberStart));

            if (!Match(TokenKind.Comma) || Stuck(memberStart))
            {
                break;
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
        declaration.Members = members;

        // `enum Mood { Calm = "calm", Angry = "angry" }`: its values are its texts, as TypeScript's. The type of them
        // (`"calm" | "angry"`, held as a string), each a constant of it: `Mood.Calm` is "calm", a Mood is a string
        static bool IsText(EnumMemberSyntax m) => m.Value is LiteralExpression { Literal: TokenKind.StringLiteral };
        if (members.Any(IsText) && !members.All(IsText))
        {
            Error(
                DiagId.NotConstant,
                members.First(m => !IsText(m)).NameSpan,
                "an enum's values are all texts or all numbers",
                "give every member a text (\"calm\"), or none");
        }
        else if (!isFlags && declaration.BackingType is null && members.Count > 0 && members.All(IsText))
        {
            var texts = members.Select(m => (LiteralExpression)m.Value!).ToList();
            var union = new UnionTypeSyntax
            {
                Members = [.. texts.Select(t => new LiteralTypeSyntax { Literal = TokenKind.StringLiteral, Text = t.Text, Span = t.Span })],
                Span = declaration.NameSpan,
            };
            return Finish(new TypeDeclaration
            {
                Kind = TypeDeclarationKind.Class,
                Name = declaration.Name,
                NameSpan = declaration.NameSpan,
                AliasOf = union,
                Members = [.. members.Select(m => (MemberDeclaration)new FieldDeclaration
                {
                    Name = m.Name,
                    NameSpan = m.NameSpan,
                    Attributes = m.Attributes,
                    Modifiers = Modifier.Public | Modifier.Static | Modifier.Const,
                    Type = new NamedTypeSyntax { Segments = [new NameSegment(declaration.Name, declaration.NameSpan, [])], Span = m.NameSpan },
                    Declarators = [new VariableDeclarator(m.Name, m.NameSpan, m.Value)],
                    Span = m.Span,
                })],
            }, start);
        }

        return Finish(declaration, start);
    }

    private OperatorDeclaration ParseOperatorDeclaration()
    {
        int start = _index;
        Advance();

        var declaration = new OperatorDeclaration();

        if (Match(TokenKind.LeftBracket))
        {
            Expect(TokenKind.RightBracket, "']'");
            declaration.IsIndexer = true;
            // Named by its token like every other operator, so one lookup finds them all. The set
            // side shares the token with the get side and is told apart by IsIndexerSet.
            declaration.Operator = TokenKind.LeftBracket;
            declaration.IsIndexerSet = Match(TokenKind.Equal);
            declaration.Name = declaration.IsIndexerSet ? "operator[]=" : "operator[]";
        }
        else
        {
            Token op = Advance();
            declaration.Operator = op.Kind;
            declaration.Name = "operator" + TextOf(op);
            declaration.NameSpan = op.Span;

            // The in-place form: `operator +=` is a separate member from `operator +`, so a type can
            // make the compound assignment cheaper than building a new value and storing it.
            declaration.IsCompound = op.Kind is TokenKind.PlusEqual or TokenKind.MinusEqual
                or TokenKind.StarEqual or TokenKind.SlashEqual or TokenKind.PercentEqual
                or TokenKind.AmpersandEqual or TokenKind.PipeEqual or TokenKind.CaretEqual;
        }

        declaration.Parameters = ParseParameterList();

        if (Match(TokenKind.Colon))
        {
            declaration.ReturnType = ParseType();
        }

        declaration.Body = At(TokenKind.LeftBrace) ? ParseBlock() : null;
        if (declaration.Body is null)
        {
            Match(TokenKind.Semicolon);
        }

        return Finish(declaration, start);
    }

    private ConversionDeclaration ParseConversionDeclaration()
    {
        int start = _index;
        bool isImplicit = At(TokenKind.Implicit);
        Advance();

        var declaration = new ConversionDeclaration { IsImplicit = isImplicit };
        Expect(TokenKind.Operator, "'operator'");
        declaration.Name = isImplicit ? "implicit" : "explicit";
        declaration.Parameters = ParseParameterList();
        Expect(TokenKind.Colon, "':'");
        declaration.TargetType = ParseType();
        declaration.Body = At(TokenKind.LeftBrace) ? ParseBlock() : null;

        if (declaration.Body is null)
        {
            Match(TokenKind.Semicolon);
        }

        return Finish(declaration, start);
    }

    /// <summary>
    /// Reads whatever a type or a field can start with, once the modifiers are out of the way.
    /// </summary>
    /// <remarks>
    /// A constructor is told apart by having a name and then a parenthesis where a type would be. A
    /// method from a field by a parenthesis after the name. Neither needs unbounded lookahead, which
    /// is the reason the grammar is shaped this way.
    /// </remarks>
    private MemberDeclaration? ParseFieldOrMethod()
    {
        int start = _index;

        // `function name(a: int): Type { }`, a constructor named as its type, and fields `name: Type = value;`, `name = value;`
        // A keyword names a method as well as anything (`promise.catch(...)`, `.finally(...)`)
        if (At(TokenKind.Identifier) && TextOf(Current) == "function"
            && (Peek(1).Kind == TokenKind.Identifier
                || Tokens.IsKeyword(Peek(1).Kind) && Peek(2).Kind is TokenKind.LeftParen or TokenKind.Less))
        {
            Advance();
            return ParseFunction(start);
        }

        // `heal() { }`: a method is written with `function`; read on as one, so what follows is checked
        if (At(TokenKind.Identifier) && TextOf(Current) != _typeName && TextOf(Current) != "constructor"
            && (Peek(1).Kind == TokenKind.LeftParen || (Peek(1).Kind == TokenKind.Less && GenericCallAhead())))
        {
            Error(DiagId.UnexpectedToken, Current.Span, "a method is written with 'function'", $"write 'function {TextOf(Current)}(...)'");
            return ParseFunction(start);
        }

        if (At(TokenKind.Identifier) && (Peek(1).Kind == TokenKind.Colon || Peek(1).Kind == TokenKind.Question && Peek(2).Kind == TokenKind.Colon)
            || At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Equal && TextOf(Current) != _typeName)
        {
            return ParseClassField(start);
        }

        // The enclosing type's name followed by its parameters is a constructor, as in C#; `constructor(...)` is
        // refused, and read on as one
        if (At(TokenKind.Identifier) && (TextOf(Current) == _typeName || TextOf(Current) == "constructor") && Peek(1).Kind == TokenKind.LeftParen)
        {
            if (TextOf(Current) != _typeName)
            {
                Error(DiagId.UnexpectedToken, Current.Span, "a constructor is named as its type, as in C#", $"write '{_typeName}(...)'");
            }

            var constructor = new ConstructorDeclaration();
            Token name = Advance();
            constructor.Name = TextOf(name);
            constructor.NameSpan = name.Span;
            constructor.Parameters = ParseParameterList();

            constructor.Body = At(TokenKind.LeftBrace) ? ParseBlock() : null;

            if (constructor.Body is null)
            {
                Match(TokenKind.Semicolon);
            }

            return Finish(constructor, start);
        }

        return null;
    }

    /// <summary><c>name&lt;T&gt;(params): Type { }</c>; the return type, left out, is what it returns.</summary>
    private MemberDeclaration ParseFunction(int start)
    {
        Token name = Advance();
        var method = new MethodDeclaration
        {
            Name = TextOf(name),
            NameSpan = name.Span,
            TypeParameters = ParseTypeParameters(),
        };

        method.Parameters = ParseParameterList();
        if (Match(TokenKind.Colon))
        {
            method.ReturnType = ParseReturnType();
        }
        else
        {
            method.InfersReturn = true;
        }

        method.Body = At(TokenKind.LeftBrace) ? ParseBlock() : null;
        if (method.Body is null)
        {
            // A body-less one (an interface's, an extern) says what it returns or returns nothing
            method.InfersReturn = false;
            Match(TokenKind.Semicolon);
        }

        return Finish(method, start);
    }

    /// <summary>A class's field: <c>name: Type = value;</c>, <c>name?: Type;</c>, <c>name = value;</c>.</summary>
    private MemberDeclaration ParseClassField(int start)
    {
        Token name = Advance();
        bool optional = Match(TokenKind.Question);
        TypeSyntax? type = Match(TokenKind.Colon) ? ParseType() : null;
        Expression? initializer = Match(TokenKind.Equal) ? ParseExpression() : null;
        Match(TokenKind.Semicolon);
        if (optional && type is not null && type is not NullableTypeSyntax)
        {
            type = new NullableTypeSyntax { Element = type, Span = type.Span };
        }

        return Finish(new FieldDeclaration
        {
            Type = type,
            Inferred = type is null,
            Optional = optional,
            Name = TextOf(name),
            NameSpan = name.Span,
            Declarators = [new VariableDeclarator(TextOf(name), name.Span, initializer)],
        }, start);
    }

    // `name<A, B>(`: a generic function's name, not a type's
    private bool GenericCallAhead()
    {
        int depth = 0;
        for (int i = _index + 1; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind == TokenKind.Less) depth++;
            else if (kind == TokenKind.Greater) { depth--; if (depth == 0) return _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind == TokenKind.LeftParen; }
            else if (kind is TokenKind.Semicolon or TokenKind.LeftBrace or TokenKind.Equal or TokenKind.EndOfFile) return false;
        }

        return false;
    }

    /// <summary>Reads an indexer's bracketed parameter list.</summary>
    private IReadOnlyList<ParameterSyntax> ParseIndexerParameters()
    {
        Expect(TokenKind.LeftBracket, "'['");
        var parameters = new List<ParameterSyntax>();

        while (!At(TokenKind.RightBracket) && !AtEnd)
        {
            int start = _index;
            parameters.Add(ParseOneParameter(named: false, group: 0));

            if (!Match(TokenKind.Comma) || Stuck(start))
            {
                break;
            }
        }

        Expect(TokenKind.RightBracket, "']'");
        return parameters;
    }

    private IReadOnlyList<TypeParameterSyntax> ParseTypeParameters()
    {
        if (!At(TokenKind.Less))
        {
            return [];
        }

        Advance();
        var parameters = new List<TypeParameterSyntax>();

        while (!At(TokenKind.Greater) && !AtEnd)
        {
            int start = _index;
            var parameter = new TypeParameterSyntax();
            Token name = Expect(TokenKind.Identifier, "a type parameter name");
            parameter.Name = TextOf(name);
            parameter.NameSpan = name.Span;

            // Constraints reuse the type declaration's own words rather than a punctuation mark, so
            // `<T implements IShaped>` reads the same way `class C implements IShaped` does.
            if (Match(TokenKind.Extends))
            {
                parameter.BaseConstraint = ParseType();
            }

            if (Match(TokenKind.Implements))
            {
                parameter.InterfaceConstraints = ParseTypeList();
            }

            parameters.Add(Finish(parameter, start));

            if (!Match(TokenKind.Comma) || Stuck(start))
            {
                break;
            }
        }

        Expect(TokenKind.Greater, "'>'");
        return parameters;
    }

    private IReadOnlyList<TypeSyntax> ParseTypeList()
    {
        var types = new List<TypeSyntax> { ParseType() };
        while (Match(TokenKind.Comma))
        {
            types.Add(ParseType());
        }

        return types;
    }

    private IReadOnlyList<ParameterSyntax> ParseParameterList()
    {
        if (!Match(TokenKind.LeftParen))
        {
            return [];
        }

        var parameters = new List<ParameterSyntax>();

        byte group = 0;

        while (!At(TokenKind.RightParen) && !AtEnd)
        {
            // A braced run is a named group: every parameter in it must be given by name, which is
            // what lets a call read `Format(text, width: 8)` without the reader counting positions.
            string label = string.Empty;
            if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Colon
                && Peek(2).Kind == TokenKind.LeftBrace && LabelledGroupAhead())
            {
                label = TextOf(Advance());
                Advance();
            }

            // Destructured props: `{ label, disabled = false }: Props` - a named group whose members are the
            // type's fields (their types read from it when the function is declared)
            if (At(TokenKind.LeftBrace))
            {
                group++;
                Advance();
                var taken = new List<ParameterSyntax>();
                while (!At(TokenKind.RightBrace) && !AtEnd)
                {
                    int memberStart = _index;

                    // `...rest`: an object of every field given that no other member takes
                    if (Match(TokenKind.Ellipsis))
                    {
                        Token restName = Expect(TokenKind.Identifier, "the rest's name");
                        taken.Add(Finish(new ParameterSyntax
                        {
                            Name = TextOf(restName), NameSpan = restName.Span, IsNamed = true, IsPropsRest = true, Group = group, GroupLabel = label,
                        }, memberStart));
                        if (!At(TokenKind.RightBrace))
                        {
                            Error("the rest ('...') is the last of destructured props");
                        }

                        break;
                    }

                    // A field, or a field under a name of the body's own: `{ "aria-label": ariaLabel = null, style: given }`
                    bool quoted = At(TokenKind.StringLiteral);
                    Token name = quoted ? Advance() : Expect(TokenKind.Identifier, "a field's name");
                    var member = new ParameterSyntax
                    {
                        Name = quoted ? Unquote(TextOf(name)) : TextOf(name), NameSpan = name.Span, IsNamed = true, Group = group, GroupLabel = label,
                    };
                    if (Match(TokenKind.Colon))
                    {
                        Token local = Expect(TokenKind.Identifier, "the name it is known by here");
                        member.LocalName = TextOf(local);
                        member.NameSpan = local.Span;
                    }
                    else if (quoted)
                    {
                        Error(DiagId.UnexpectedToken, name.Span, $"'{member.Name}' is no name a body can use", $"give it one: `\"{member.Name}\": name`");
                    }

                    if (Match(TokenKind.Equal))
                    {
                        member.DefaultValue = ParseExpression();
                    }

                    taken.Add(Finish(member, memberStart));
                    if (!Match(TokenKind.Comma) || Stuck(memberStart))
                    {
                        break;
                    }
                }

                Expect(TokenKind.RightBrace, "'}'");
                Expect(TokenKind.Colon, "':' and the type it is taken from");
                TypeSyntax from = ParseType();
                foreach (ParameterSyntax member in taken)
                {
                    member.FieldOf = from;
                    parameters.Add(member);
                }

                if (!Match(TokenKind.Comma))
                {
                    break;
                }

                continue;
            }

            int parameterStart = _index;
            parameters.Add(ParseOneParameter(named: false, group: 0));

            if (!Match(TokenKind.Comma) || Stuck(parameterStart))
            {
                break;
            }
        }

        Expect(TokenKind.RightParen, "')'");
        return parameters;
    }

    private ParameterSyntax ParseOneParameter(bool named, byte group)
    {
        int start = _index;
        var parameter = new ParameterSyntax
        {
            Attributes = ParseAttributes(),
            IsNamed = named,
            Group = group,
        };

        if (Match(TokenKind.Ref))
        {
            parameter.Mode = ParameterMode.Ref;
        }
        else if (Match(TokenKind.Out))
        {
            parameter.Mode = ParameterMode.Out;
        }
        else if (Match(TokenKind.In))
        {
            parameter.Mode = ParameterMode.In;
        }

        bool rest = Match(TokenKind.Ellipsis);
        Token word = Expect(TokenKind.Identifier, "a parameter name");
        parameter.Name = TextOf(word);
        parameter.NameSpan = word.Span;
        bool optional = Match(TokenKind.Question);
        TypeSyntax? written = Match(TokenKind.Colon) ? ParseType() : null;
        parameter.DefaultValue = Match(TokenKind.Equal) ? ParseExpression() : null;
        if (rest)
        {
            parameter.IsVarargs = true;
            written = written is ArrayTypeSyntax { Element: { } element } ? element : written;
        }

        written ??= parameter.DefaultValue is LiteralExpression literal ? LiteralTypeOf(literal) : null;
        if (written is null && !_inFunctionParameters)
        {
            written = new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = word.Span };
        }

        if (optional && parameter.DefaultValue is null)
        {
            written = written is null or NullableTypeSyntax ? written : new NullableTypeSyntax { Element = written, Span = written.Span };
            parameter.DefaultValue = new LiteralExpression { Literal = TokenKind.Null, Text = "null", Span = word.Span };
        }

        parameter.Type = written;
        return Finish(parameter, start);
    }

    // A parameter's type from the value it defaults to (`width = 4` is a number)
    private static TypeSyntax? LiteralTypeOf(LiteralExpression literal) => literal.Literal switch
    {
        TokenKind.IntLiteral => new PredefinedTypeSyntax { Keyword = TokenKind.Int, Span = literal.Span },
        TokenKind.DoubleLiteral => new PredefinedTypeSyntax { Keyword = TokenKind.Double, Span = literal.Span },
        TokenKind.FloatLiteral => new PredefinedTypeSyntax { Keyword = TokenKind.Float, Span = literal.Span },
        TokenKind.StringLiteral => new PredefinedTypeSyntax { Keyword = TokenKind.String, Span = literal.Span },
        TokenKind.True or TokenKind.False => new PredefinedTypeSyntax { Keyword = TokenKind.Bool, Span = literal.Span },
        _ => null,
    };

    // `name: { ... }` at a parameter: a group of named parameters under a label when one of them has a value of its own
    // (`border: { width = 1 }`) or no type (`{ width }`); otherwise the braces are the parameter's object type
    // (`p: { x: int, y?: int }`)
    private bool LabelledGroupAhead()
    {
        int depth = 0;
        for (int i = _index + 2; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind is TokenKind.LeftBrace or TokenKind.LeftParen or TokenKind.LeftBracket) depth++;
            else if (kind is TokenKind.RightBrace or TokenKind.RightParen or TokenKind.RightBracket)
            {
                depth--;
                if (depth == 0) return false;
            }
            else if (kind == TokenKind.EndOfFile) return false;
            else if (depth == 1 && kind == TokenKind.Equal) return true;
            else if (depth == 1 && kind == TokenKind.Identifier && _tokens[i - 1].Kind is TokenKind.LeftBrace or TokenKind.Comma
                && _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind is TokenKind.Comma or TokenKind.RightBrace)
            {
                return true;
            }
        }

        return false;
    }


    /// <summary>Whether what follows is a type declaration: <c>type Name =</c> (a shape, or an alias).</summary>
    private bool StartsShape()
        => At(TokenKind.Identifier) && TextOf(Current) == "type" && Peek(1).Kind == TokenKind.Identifier
            && (Peek(2).Kind == TokenKind.Equal || Peek(2).Kind == TokenKind.Less && TypeParametersThenEqual());

    // `type Func<T, R> =`: the name's type parameters, then the `=`
    private bool TypeParametersThenEqual()
    {
        int depth = 0;
        for (int i = _index + 2; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind == TokenKind.Less) depth++;
            else if (kind == TokenKind.Greater && --depth == 0) return _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind == TokenKind.Equal;
            else if (kind is TokenKind.Semicolon or TokenKind.LeftBrace or TokenKind.EndOfFile) return false;
        }

        return false;
    }

    // A shape's fields in braces, each a name (or a string: `"aria-label"`), a `?` when it may be left out, a `:` and its type
    private void ParseShapeFields(List<MemberDeclaration> fields)
    {
        Expect(TokenKind.LeftBrace, "'{'");
        while (!At(TokenKind.RightBrace) && !AtEnd)
        {
            int start = _index;
            string fieldName = FieldName(out Token field);
            bool optional = Match(TokenKind.Question);

            // A field with no type (`{ style?, title: string }`) is an implicit any
            TypeSyntax type = Match(TokenKind.Colon) ? ParseType() : new PredefinedTypeSyntax { Keyword = TokenKind.Any, Span = field.Span };
            fields.Add(Finish(new FieldDeclaration
            {
                Name = fieldName,
                NameSpan = field.Span,
                Type = type,
                Optional = optional,
                Modifiers = Modifier.Public,
                Declarators = [new VariableDeclarator(fieldName, field.Span, null)],
            }, start));
            if (!Match(TokenKind.Comma) && !Match(TokenKind.Semicolon))
            {
                break;
            }
        }

        Expect(TokenKind.RightBrace, "'}'");
    }

    // `A & { ... }` or `{ ... } & A` up to the `;`: a `&` outside every bracket, and no `|` there
    private bool IntersectionAhead()
    {
        int depth = 0;
        bool found = false;
        for (int i = _index; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind is TokenKind.LeftParen or TokenKind.LeftBrace or TokenKind.LeftBracket or TokenKind.Less) depth++;
            else if (kind is TokenKind.RightParen or TokenKind.RightBrace or TokenKind.RightBracket or TokenKind.Greater) depth--;
            else if (depth == 0 && kind == TokenKind.Ampersand) found = true;
            else if (depth == 0 && kind == TokenKind.Pipe) return false;
            else if (depth <= 0 && kind is TokenKind.Semicolon or TokenKind.EndOfFile) break;
            if (depth < 0) break;
        }

        return found;
    }

    // An object type in braces with a `|` after it: one member of a union, not a shape of its own
    private bool BracesThenBar()
    {
        int depth = 0;
        for (int i = _index; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind is TokenKind.LeftParen or TokenKind.LeftBrace or TokenKind.LeftBracket) depth++;
            else if (kind is TokenKind.RightParen or TokenKind.RightBrace or TokenKind.RightBracket)
            {
                if (--depth == 0) return _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind == TokenKind.Pipe;
            }
            else if (kind == TokenKind.EndOfFile) return false;
        }

        return false;
    }

    // A function type after the `=`: `(params) =>`
    private bool FunctionTypeAhead()
    {
        if (!At(TokenKind.LeftParen)) return false;
        int depth = 0;
        for (int i = _index; i < _tokens.Count; i++)
        {
            TokenKind kind = _tokens[i].Kind;
            if (kind is TokenKind.LeftParen or TokenKind.LeftBrace or TokenKind.LeftBracket) depth++;
            else if (kind is TokenKind.RightParen or TokenKind.RightBrace or TokenKind.RightBracket)
            {
                if (--depth == 0) return _tokens[System.Math.Min(i + 1, _tokens.Count - 1)].Kind == TokenKind.EqualGreater;
            }
            else if (kind == TokenKind.EndOfFile) return false;
        }

        return false;
    }

    /// <summary>
    /// A shape: <c>type Card = { title: string, price?: int };</c> — its fields public, each a name, a
    /// <c>?</c> when it may be left out, a <c>:</c> and its type, separated by commas or semicolons.
    /// </summary>
    private MemberDeclaration ParseShapeDeclaration()
    {
        int at = _index;
        Advance();
        Token name = Expect(TokenKind.Identifier, "the shape's name");
        IReadOnlyList<TypeParameterSyntax> typeParameters = ParseTypeParameters();
        Expect(TokenKind.Equal, "'='");

        // A function type: `type Handler = () => void;`, `type Func<T, R> = (a: T) => R;` (a delegate)
        if (FunctionTypeAhead())
        {
            var function = new DelegateDeclaration { Name = TextOf(name), NameSpan = name.Span, TypeParameters = typeParameters };
            bool outer = _inFunctionParameters;
            function.Parameters = ParseParameterList();
            _inFunctionParameters = outer;
            Expect(TokenKind.EqualGreater, "'=>' and what it returns");
            function.ReturnType = ParseType();
            Match(TokenKind.Semicolon);
            return Finish(function, at);
        }

        // A shape with the fields of others too: `type PressableProps = Omit<ViewProps, "style"> & { onPress?: Handler };`
        if (IntersectionAhead())
        {
            var included = new List<TypeSyntax>();
            var own = new List<MemberDeclaration>();
            do
            {
                if (At(TokenKind.LeftBrace))
                {
                    ParseShapeFields(own);
                }
                else
                {
                    included.Add(ParseTypeCore(allowArraySuffix: false));
                }
            }
            while (Match(TokenKind.Ampersand));

            Match(TokenKind.Semicolon);
            return new TypeDeclaration
            {
                Kind = TypeDeclarationKind.Class, Name = TextOf(name), NameSpan = name.Span, Members = own, Includes = included,
                IsShape = true, TypeParameters = typeParameters,
            };
        }

        // Not a shape: another name for a type (`type Direction = "row" | "column";`, and a union of object types,
        // `type Shape = { kind: "circle", r: double } | { kind: "square", s: double };`)
        if (!At(TokenKind.LeftBrace) || BracesThenBar())
        {
            TypeSyntax aliased = ParseType();
            Match(TokenKind.Semicolon);
            return new TypeDeclaration { Kind = TypeDeclarationKind.Class, Name = TextOf(name), NameSpan = name.Span, AliasOf = aliased, TypeParameters = typeParameters };
        }

        var fields = new List<MemberDeclaration>();
        ParseShapeFields(fields);
        Match(TokenKind.Semicolon);
        return new TypeDeclaration
        {
            Kind = TypeDeclarationKind.Class,
            Name = TextOf(name),
            NameSpan = name.Span,
            Members = fields,
            IsShape = true,
            TypeParameters = typeParameters,
        };
    }

    // A function's return type, or what it says of a parameter when it returns true: `x is Card`
    private TypeSyntax ParseReturnType()
    {
        if (At(TokenKind.Identifier) && Peek(1).Kind == TokenKind.Is)
        {
            int start = _index;
            Token parameter = Advance();
            Advance();
            TypeSyntax type = ParseType();
            return Finish(new PredicateTypeSyntax { Parameter = TextOf(parameter), ParameterSpan = parameter.Span, Type = type }, start);
        }

        return ParseType();
    }

    /// <summary>One accessor as written, before it becomes a method.</summary>
    /// <param name="IsSet">Whether it writes.</param>
    /// <param name="Access">Its own access modifiers, or the property's when it wrote none.</param>
    /// <param name="Body">Its body, or null for the <c>get;</c> form.</param>
    private readonly record struct AccessorSyntax(bool IsSet, Modifier Access, BlockStatement? Body);
}
