#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Giving every expression a type and a meaning.</summary>
public sealed partial class Binder
{
    /// <summary>
    /// The syntax node being assigned to, while its target is being bound.
    /// </summary>
    /// <remarks>
    /// A property with only a <c>set</c> is legal to write and not to read, and the two look identical
    /// until you know which side of an assignment the access is on. Compared by node identity, so a
    /// read nested inside the target — <c>a.B.C = x</c> reads <c>a.B</c> — is still a read.
    /// </remarks>
    private Expression? _writeTarget;

    /// <summary>
    /// The enclosing type as the body sees it: <c>Counter&lt;T&gt;</c> and not the bare
    /// <c>Counter</c>.
    /// </summary>
    private ASLType SelfType => _type is null ? _types.Error : _types.SelfType(_type);

    /// <summary>Binds one expression.</summary>
    /// <param name="syntax">What was written.</param>
    /// <returns>The bound expression, never null; a failure comes back as the error type.</returns>
    public BoundExpression BindExpression(Expression? syntax) => WarnObsolete(syntax switch
    {
        null => MakeError(default),
        LiteralExpression literal => BindLiteral(literal),
        NameExpression name => Narrowed(name, BindName(name)),
        ParenthesizedExpression parenthesized => BindExpression(parenthesized.Inner),
        MemberAccessExpression access => Narrowed(access, BindMemberAccess(access)),
        InvocationExpression invocation => BindInvocation(invocation),
        ObjectCreationExpression { Initializers.Count: > 0 } initialized => BindInitializedCreation(initialized),
        ObjectCreationExpression creation => BindObjectCreation(creation),
        SwitchExpression selection => BindSwitchExpression(selection),
        ArrayCreationExpression creation => BindArrayCreation(creation),
        CastExpression cast => BindCast(cast),
        UnaryExpression unary => BindUnary(unary),
        PostfixExpression postfix => BindPostfix(postfix),
        BinaryExpression binary => BindBinary(binary),
        DestructuredExpression destructured => BindDestructured(destructured),
        AssignmentExpression assignment => BindAssignment(assignment),
        ConditionalExpression conditional => BindConditional(conditional),
        TypeTestExpression test => BindTypeTest(test),
        TypeCastExpression cast => BindTypeCast(cast),
        TypeofExpression typeofSyntax => BindTypeof(typeofSyntax),
        AwaitExpression await => BindAwait(await),
        ElementAccessExpression element => BindElementAccess(element),
        ObjectLiteralExpression written => BindObjectLiteral(written),
        ArrayLiteralExpression listed => BindArrayLiteral(listed),
        AnonymousMethodExpression anonymous when anonymous.Parameters.Any(p => p.Type is null) => new BoundUntypedLambda { Syntax = anonymous, Type = _types.Any, Span = anonymous.Span },
        AnonymousMethodExpression anonymous => BindAnonymousMethod(anonymous),
        ConditionalAccessExpression conditional => BindConditionalAccess(conditional),
        ConditionalReceiverExpression receiver => _receivers.Count > 0 ? _receivers[^1] : MakeError(receiver.Span),
        SelfExpression self => BindSelf(self),
        SuperExpression super => BindSuper(super),
        _ => MakeError(syntax.Span),
    });

    private BoundExpression BindLiteral(LiteralExpression syntax)
    {
        var literal = new BoundLiteral { Span = syntax.Span, TextValue = syntax.Text };

        switch (syntax.Literal)
        {
            case TokenKind.True:
            case TokenKind.False:
                literal.Type = _types.Bool;
                literal.BoolValue = syntax.Literal == TokenKind.True;
                return literal;

            case TokenKind.Null:
                literal.IsNull = true;
                literal.Type = _types.Null;
                return literal;

            // Element text is prose, not a literal: it has no quotes to strip and no escapes to
            // decode, and the parser has already taken the layout out of it.
            case TokenKind.TagText:
                literal.Type = _types.String;
                return literal;

            case TokenKind.StringLiteral:
                literal.Type = _types.String;
                literal.TextValue = Literals.Text(syntax.Text);
                return literal;

            case TokenKind.CharLiteral:
                literal.Type = _types.Char;
                literal.IntValue = Literals.Character(syntax.Text);
                return literal;

            case TokenKind.FloatLiteral:
            case TokenKind.DoubleLiteral:
                literal.Type = syntax.Literal == TokenKind.FloatLiteral ? _types.Float : _types.Double;
                literal.RealValue = Literals.Real(syntax.Text);

                // What a float holds of it: `0.1f` is the same number written in an expression and kept in a variable
                if (syntax.Literal == TokenKind.FloatLiteral) literal.RealValue = (float)literal.RealValue;
                return literal;

            default:
                {
                    IntegerLiteral value = Literals.Integer(syntax.Text);
                    if (value.OutOfRange)
                    {
                        Report(
                            DiagId.NumberOutOfRange,
                            syntax.Span,
                            $"'{syntax.Text}' does not fit in a 'long'");
                        literal.Type = _types.Error;
                        return literal;
                    }

                    literal.IntValue = value.Value;

                    if (value.Radix != 10 && !value.WantsLong
                        && value.Value is > 0x7FFFFFFF and <= 0xFFFFFFFF)
                    {
                        literal.IntValue = unchecked((int)(uint)value.Value);
                        literal.Type = _types.Int;
                        literal.IsWideBitPattern = true;
                        return literal;
                    }

                    // An integer literal is `int` unless it does not fit, and then `long` — so a large
                    // constant works without a suffix, and a small one does not silently become 64 bits.
                    literal.Type = value.WantsLong || value.Value is > int.MaxValue or < int.MinValue
                        ? _types.Long
                        : _types.Int;
                    return literal;
                }
        }
    }

    private BoundExpression BindSelf(SelfExpression syntax)
    {
        _usesSelf = true;

        if (_isStatic || _type is null)
        {
            Report(
                DiagId.SelfInStatic,
                syntax.Span,
                "'self' is the current instance, and a static method has none");
            return MakeError(syntax.Span);
        }

        CaptureSelf(syntax.Span);

        // `self` in a struct is the instance being operated on and can be written through; in a class
        // it names the reference, which cannot be reassigned.
        return new BoundSelf
        {
            Type = SelfType,
            Span = syntax.Span,
            Category = _type.AggregateKind == AggregateKind.Struct
                ? ValueCategory.Variable
                : ValueCategory.ReadOnly,
        };
    }

    private BoundExpression BindSuper(SuperExpression syntax)
    {
        if (_isStatic || _type?.BaseType is not { } baseType)
        {
            Report(
                DiagId.SuperWithoutBase,
                syntax.Span,
                _type is { BaseType: null }
                    ? $"'{_type.Name}' has no base type"
                    : "'super' is the base instance, and a static method has none");
            return MakeError(syntax.Span);
        }

        return new BoundSuper { Type = baseType, Span = syntax.Span, Category = ValueCategory.ReadOnly };
    }

    /// <summary>
    /// Binds a bare name.
    /// </summary>
    /// <remarks>
    /// The order is locals and parameters, then a type, then a static member of the enclosing type,
    /// then what the file imported from one. A bare name never reaches <b>instance</b> state, because
    /// <c>self.</c> is required for it — which is exactly what removes the shadowing rules other
    /// languages need here.
    /// </remarks>
    private BoundExpression BindName(NameExpression syntax)
    {
        if (FindLocal(syntax.Name) is { } local)
        {
            CaptureLocal(local, syntax.Span);

            // A variable an anonymous function shares lives in a Captured<T>: its value is a field
            if (local is { SharedValue: { } value, SharedType: { } held })
            {
                return new BoundFieldAccess
                {
                    Target = new BoundLocal { Local = local, Type = local.Type, Span = syntax.Span, Category = ValueCategory.Variable },
                    Field = value,
                    Type = held,
                    Span = syntax.Span,
                    Category = local.IsConst ? ValueCategory.ReadOnly : ValueCategory.Variable,
                };
            }

            return new BoundLocal
            {
                Local = local,
                Type = local.Type,
                Span = syntax.Span,
                Category = local.IsConst || local.IsRefFinal ? ValueCategory.ReadOnly : ValueCategory.Variable,
            };
        }

        if (FindParameter(syntax.Name) is { } parameter)
        {
            CaptureParameter(parameter, syntax.Span);
            return new BoundParameter
            {
                Parameter = parameter,
                Type = parameter.Type,
                Span = syntax.Span,
                Category = parameter.Mode == ParameterMode.In ? ValueCategory.ReadOnly : ValueCategory.Variable,
            };
        }

        if (BindTypeName(syntax) is { } asType)
        {
            return asType;
        }

        // `int.Parse`, `int.MaxValue`, `string.Join`: a keyword's statics live in a library class
        if (KeywordStatics(syntax.Name) is { } statics && _compilation.FindType(statics, 0) is { } holder)
        {
            return new BoundTypeExpression { Referenced = holder, Type = _types.SelfType(holder), Span = syntax.Span };
        }

        // A static member of the enclosing type. Writing a type's own name in front of its own state
        // says nothing the reader did not know — `Search.HeapCount` inside `Search` is ceremony. A local of the same name still wins, because innermost
        // first is the rule every other name in a body follows.
        if (_type is not null && BindStaticMemberOfEnclosing(syntax) is { } asMember)
        {
            return asMember;
        }

        // Then what this file imported from a type: `import { Limit, Version } from Lib.Box;` makes
        // both readable bare. After the enclosing type for the same reason a call is — your own names
        // win, and an import can never quietly take one over.
        if (BindImportedMember(syntax) is { } asImport)
        {
            return asImport;
        }

        ReportUnknownName(syntax);
        return MakeError(syntax.Span);
    }

    private ParameterSymbol? FindParameter(string name)
    {
        if (_method is null)
        {
            return null;
        }

        foreach (ParameterSymbol parameter in _method.Parameters)
        {
            // A labelled group's member is not in scope bare. It is reached as `props.a`, which is
            // what the label is for — and leaving it out here is what lets two groups have an `a`.
            if (string.IsNullOrEmpty(parameter.GroupLabel)
                && string.Equals(parameter.ScopeName, name, StringComparison.Ordinal))
            {
                return parameter;
            }
        }

        return null;
    }

    /// <remarks>
    /// With its arguments, when it was written with any: <c>Counter&lt;int&gt;.Bump()</c> is a call
    /// on a closed type, and binding it to the open <c>Counter&lt;T&gt;</c> loses the only thing that
    /// says which one — so both instantiations would share a body and a set of statics.
    /// </remarks>
    private static string? KeywordStatics(string name) => name switch
    {
        "int" => "System.Int",
        "long" => "System.Long",
        "double" => "System.Double",
        "float" => "System.Float",
        "bool" => "System.Bool",
        "char" => "System.Char",
        "string" => "System.Text.Strings",
        _ => null,
    };

    private BoundExpression? BindTypeName(NameExpression syntax)
    {
        var scope = new TypeScope(_compilation, _file, _type, _method);
        if (scope.FindTypeUse(syntax.Name, syntax.TypeArguments, syntax.Span) is not { } use)
        {
            return null;
        }

        return new BoundTypeExpression
        {
            Referenced = use.Definition,
            Type = use.Type,
            Span = syntax.Span,
        };
    }

    /// <summary>A field with no type written given its type before it is used; read in its own initializer, it has none yet.</summary>
    private void InferBeforeUse(FieldSymbol field, Span span)
    {
        if (!_compilation.InferNow(field))
        {
            Report(DiagId.ReadInOwnInitializer, span, $"'{field.Name}' is read in its own initializer, before its type is known")
                .Add(new Note(default, $"write its type: 'const {field.Name}: Type = ...'"));
        }
    }

    private BoundExpression? BindStaticMemberOfEnclosing(NameExpression syntax)
    {
        IReadOnlyList<Symbol> members = LookupMembers(SelfType, syntax.Name);
        if (members.Count == 0 || !members[0].IsStatic)
        {
            return null;
        }

        if (members[0] is FieldSymbol field)
        {
            InferBeforeUse(field, syntax.Span);
            return new BoundFieldAccess
            {
                // The enclosing type as the body sees it — `Counter<T>` and not `Counter`, so a
                // static of a generic still knows which instantiation it belongs to.
                StaticOwner = SelfType,
                Field = field,
                Type = Substituted(field.Type, SelfType),
                Span = syntax.Span,
                Category = FieldCategory(field),
            };
        }

        // A property is stored as its accessors, which are methods — so it has to be recognised
        // before the method case, or reading one bare would yield the getter itself.
        (MethodSymbol? getter, MethodSymbol? setter) = AccessorsIn(members);
        if (getter is not null || setter is not null)
        {
            return new BoundPropertyAccess
            {
                StaticOwner = SelfType,
                Getter = getter,
                Setter = setter,
                Type = PropertyType(getter, setter, SelfType),
                Span = syntax.Span,
                Category = setter is not null ? ValueCategory.Variable : ValueCategory.ReadOnly,
            };
        }

        var methods = members.Where(m => m is MethodSymbol { Kind: SymbolKind.Method } && m.IsStatic).ToList();
        return methods.Count == 0
            ? null
            : new BoundMethodReference
            {
                Candidates = methods,
                Name = syntax.Name,
                Type = _types.Any,
                Span = syntax.Span,
            };
    }

    private BoundExpression? BindImportedMember(NameExpression syntax)
    {
        IReadOnlyList<Symbol> imported = _compilation.ImportedMembers(_file, syntax.Name);
        if (imported.Count == 0)
        {
            return null;
        }

        ASLType? owner = imported[0].Container is TypeSymbol type ? _types.Aggregate(type) : null;

        if (imported[0] is FieldSymbol field)
        {
            // An internal one imported from outside its family (a private one is refused at the import)
            CheckAccessible(field, syntax.Span);
            InferBeforeUse(field, syntax.Span);
            return new BoundFieldAccess
            {
                StaticOwner = owner,
                Field = field,
                Type = field.Type,
                Span = syntax.Span,
                Category = FieldCategory(field),
            };
        }

        (MethodSymbol? getter, MethodSymbol? setter) = AccessorsIn(imported);
        if (getter is not null || setter is not null)
        {
            return new BoundPropertyAccess
            {
                StaticOwner = owner,
                Getter = getter,
                Setter = setter,
                Type = PropertyType(getter, setter, owner),
                Span = syntax.Span,
                Category = setter is not null ? ValueCategory.Variable : ValueCategory.ReadOnly,
            };
        }

        return new BoundMethodReference
        {
            Candidates = imported,
            Name = syntax.Name,
            Type = _types.Any,
            Span = syntax.Span,
        };
    }

    /// <summary>
    /// Says what the name probably was, which is nearly always instance state written without
    /// <c>self.</c>.
    /// </summary>
    private void ReportUnknownName(NameExpression syntax)
    {
        List<Note> notes = Report(DiagId.UnknownName, syntax.Span, $"no name '{syntax.Name}' in scope");

        // A labelled group's member is reached through the label, and writing it bare is the mistake
        // someone makes exactly once. Naming the label turns that into a one-line fix.
        if (_method?.Parameters.FirstOrDefault(p =>
            string.Equals(p.Name, syntax.Name, StringComparison.Ordinal)
            && !string.IsNullOrEmpty(p.GroupLabel)) is { } grouped)
        {
            notes.Add(new Note(
                default,
                $"'{syntax.Name}' is in the group '{grouped.GroupLabel}'; "
                + $"write '{grouped.GroupLabel}.{syntax.Name}'"));
            return;
        }

        // A STATIC member never reaches here — a bare name finds it above — so what is left is
        // instance state, and the advice depends only on whether there is a receiver for it.
        if (_type is null || LookupMembers(SelfType, syntax.Name).Count == 0)
        {
            return;
        }

        notes.Add(new Note(
            default,
            _method is null || _method.IsStatic
                ? $"'{syntax.Name}' is instance state of '{_type.Name}', and this is a static method "
                    + "- it has no 'self' to read it from"
                : $"'{syntax.Name}' is a member of '{_type.Name}'; write 'self.{syntax.Name}'"));
    }

    // The type a field has across every object of a union: the union of its types in each; null when a member is no
    // object, or one lacks it (`r` is no member of a `Circle | Square` until it is narrowed to the circle),
    // that member given back to say so
    private ASLType? CommonField(UnionType union, string name, out ASLType? lacking)
    {
        var types = new List<ASLType>();
        lacking = null;
        foreach (ASLType member in union.Members)
        {
            if (member.IsNull)
            {
                continue;
            }

            if (member is not AggregateType { Definition.AggregateKind: AggregateKind.Class or AggregateKind.Struct } aggregate)
            {
                return null;
            }

            if (LookupMembers(aggregate, name).OfType<FieldSymbol>().FirstOrDefault(f => !f.IsStatic) is not { } field)
            {
                lacking ??= member;
                continue;
            }

            types.Add(aggregate.TypeArguments.Count > 0 ? Substituted(field.Type, aggregate) : field.Type);
        }

        return types.Count == 0 || lacking is not null ? null : _types.Union(types);
    }

    private BoundExpression BindMemberAccess(MemberAccessExpression syntax)
    {
        // `props.a`, where `props` labels a `{ }` group of the method being bound. Answered before the
        // target is bound at all, because a label is not a value: it names a group, and a group is a
        // way of writing parameters rather than a thing that exists.
        if (BindGroupMember(syntax) is { } grouped)
        {
            return grouped;
        }

        // `System.JSON.parse(...)`. The module part is read off the SYNTAX rather than bound, because
        // a module is never a value: `System` on its own is an unknown name, and only the dot after it
        // means anything. Walking the syntax is also what keeps a half-path from leaking into a value
        // position — there is no node for one to leak as.
        BoundExpression target;
        if (ModulePathOf(syntax.Target) is { } module)
        {
            // A module's own function or field (`React.Native.View`), reached as a static one
            if (LooseHolderWith(module, syntax.Name) is not { } holder)
            {
                return BindThroughModule(module, syntax);
            }

            target = new BoundTypeExpression { Referenced = holder, Type = _types.Aggregate(holder, []), Span = syntax.Target!.Span };
        }
        else
        {
            target = BindExpression(syntax.Target);
        }

        if (target.IsError)
        {
            return MakeError(syntax.Span);
        }

        bool throughType = target is BoundTypeExpression;
        TypeSymbol? typeSymbol = (target as BoundTypeExpression)?.Referenced;

        // An enum member is reached through the enum, never through a value of it.
        if (throughType && typeSymbol is { AggregateKind: AggregateKind.Enum })
        {
            foreach (Symbol member in typeSymbol.Members)
            {
                if (member is EnumMemberSymbol enumMember
                    && string.Equals(member.Name, syntax.Name, StringComparison.Ordinal))
                {
                    return new BoundEnumMemberAccess
                    {
                        Member = enumMember,
                        Type = target.Type,
                        Span = syntax.Span,
                    };
                }
            }

            Report(
                DiagId.UnknownMember,
                syntax.NameSpan,
                $"'{typeSymbol.Name}' has no member '{syntax.Name}'");
            return MakeError(syntax.Span);
        }

        // An array has no members, so `Length` is answered by the language rather than looked up. It
        // is the one thing anybody asks an array, and without it a script cannot walk one it was
        // handed. The same for a string, and for the same reason.
        if (string.Equals(syntax.Name, "length", StringComparison.Ordinal))
        {
            if (target.Type.Kind == TypeKind.Array)
            {
                return new BoundArrayLength { Target = target, Type = _types.Int, Span = syntax.Span };
            }

            if (target.Type.Kind == TypeKind.String)
            {
                return new BoundStringLength { Target = target, Type = _types.Int, Span = syntax.Span };
            }
        }

        IReadOnlyList<Symbol> members = LookupMembers(target.Type, syntax.Name);

        // An `any`'s members are whatever the value has when it runs; an `object`'s are nothing till it is
        // narrowed
        if (members.Count == 0 && ReferenceEquals(target.Type, _types.Any))
        {
            return new BoundDynamicMember { Target = target, Name = syntax.Name, Type = _types.Any, Span = syntax.Span, Category = ValueCategory.Variable };
        }

        // `prices.wheat` of a Record<string, int>: the field of that name, an int
        if (members.Count == 0 && target.Type is RecordType record)
        {
            BoundExpression key = new BoundLiteral { Type = _types.String, TextValue = syntax.Name, Span = syntax.NameSpan };
            return RecordItem(target, record, key, ReferenceEquals(_place, syntax), syntax.Span);
        }

        // A field every member of a union of objects has (`shape.kind` of a `Circle | Square`): read when it runs, as the
        // union of what it is in each
        // (one only some of them have is no member until the union is narrowed: `if (shape.kind == "circle") shape.r`)
        ASLType? lacking = null;
        if (members.Count == 0 && target.Type is UnionType { Kind: TypeKind.Any } union && CommonField(union, syntax.Name, out lacking) is { } common)
        {
            var read = new BoundDynamicMember
            {
                Target = Convert(target, _types.Any, syntax.Span),
                Name = syntax.Name,
                Type = _types.Any,
                Span = syntax.Span,
                Category = ValueCategory.Value,
            };
            return ReferenceEquals(common, _types.Any) ? read : ConvertExplicit(read, common, syntax.Span);
        }

        if (members.Count == 0 && lacking is not null)
        {
            Report(
                DiagId.UnknownMember,
                syntax.NameSpan,
                $"'{syntax.Name}' is not a member of every type in '{target.Type}': '{lacking}' has none")
                .Add(new Note(default, "narrow it first, by a field they all have: 'if (shape.kind == \"circle\") ...', or by 'is'"));
            return MakeError(syntax.Span);
        }

        if (members.Count == 0)
        {
            Report(
                DiagId.UnknownMember,
                syntax.NameSpan,
                $"'{target.Type}' has no member '{syntax.Name}'");
            return MakeError(syntax.Span);
        }

        // Reachable and nameable are different questions. A member found here may still be one this
        // code is not allowed to touch.
        CheckAccessible(members[0], syntax.NameSpan);

        return members[0] switch
        {
            FieldSymbol field => BindFieldAccess(field, target, throughType, syntax),
            _ => BindMemberOrMethod(members, target, throughType, syntax),
        };
    }

    private BoundExpression BindFieldAccess(
        FieldSymbol field, BoundExpression target, bool throughType, MemberAccessExpression syntax)
    {
        InferBeforeUse(field, syntax.NameSpan);
        if (field.IsStatic != throughType)
        {
            Report(
                field.IsStatic ? DiagId.StaticThroughInstance : DiagId.InstanceThroughType,
                syntax.NameSpan,
                field.IsStatic
                    ? $"'{field.Name}' is static; reach it through the type"
                    : $"'{field.Name}' belongs to an instance, not to the type");
            return MakeError(syntax.Span);
        }

        return new BoundFieldAccess
        {
            Target = throughType ? null : target,
            StaticOwner = throughType ? target.Type : null,
            Field = field,
            Type = Substituted(field.Type, OwnerOfMember(field, target.Type)),
            Span = syntax.Span,
            Category = !throughType && target.IsStruct && target.IsReadOnlyReference ? ValueCategory.ReadOnly : FieldCategory(field),
        };
    }

    private BoundExpression BindMemberOrMethod(
        IReadOnlyList<Symbol> members, BoundExpression target, bool throughType, MemberAccessExpression syntax)
    {
        // A property is named like a field and reached through its accessors. Both share the
        // property's name, so they are already among the members found.
        (MethodSymbol? getter, MethodSymbol? setter) = AccessorsIn(members);
        if (getter is not null || setter is not null)
        {
            // A setter this code cannot reach makes the property read-only rather than an error, so
            // `public get` with `private set` reads from anywhere and reports at the assignment.
            if (setter is not null && !IsAccessible(setter))
            {
                setter = null;
            }

            if (getter is not null && !IsAccessible(getter))
            {
                CheckAccessible(getter, syntax.NameSpan);
            }

            if (getter is null && !ReferenceEquals(syntax, _writeTarget))
            {
                Report(
                    DiagId.NotAssignable,
                    syntax.NameSpan,
                    $"'{syntax.Name}' has no 'get' and cannot be read")
                    .Add(new Note(default, "the property declares only a 'set'"));
            }

            return new BoundPropertyAccess
            {
                Target = throughType ? null : target,
                StaticOwner = throughType ? target.Type : null,
                Getter = getter,
                Setter = setter,

                // Through the type it was reached on: `Task<int>.Result` is an int, and the `T` the
                // accessor was written with means nothing until the argument is put in.
                Type = PropertyType(getter, setter, target.Type),
                Span = syntax.Span,
                Category = setter is not null ? ValueCategory.Variable : ValueCategory.ReadOnly,
            };
        }

        var methods = members
            .Where(m => m is MethodSymbol { Kind: SymbolKind.Method } && IsAccessible(m))
            .ToList();

        if (methods.Count > 0)
        {
            return new BoundMethodReference
            {
                Candidates = methods,
                Receiver = throughType ? null : target,
                Name = syntax.Name,
                Type = _types.Any,
                Span = syntax.Span,
            };
        }

        Report(DiagId.NotCallable, syntax.Span, $"'{syntax.Name}' is a method; call it with '()'");
        return MakeError(syntax.Span);
    }

    private BoundExpression? BindGroupMember(MemberAccessExpression syntax)
    {
        if (_method is null || syntax.Target is not NameExpression { Name: { Length: > 0 } label })
        {
            return null;
        }

        if (!_method.Parameters.Any(p => string.Equals(p.GroupLabel, label, StringComparison.Ordinal)))
        {
            return null;
        }

        foreach (ParameterSymbol parameter in _method.Parameters)
        {
            if (string.Equals(parameter.GroupLabel, label, StringComparison.Ordinal)
                && string.Equals(parameter.Name, syntax.Name, StringComparison.Ordinal))
            {
                CaptureParameter(parameter, syntax.Span);
                return new BoundParameter
                {
                    Parameter = parameter,
                    Type = parameter.Type,
                    Span = syntax.Span,
                    Category = ValueCategory.Variable,
                };
            }
        }

        Report(DiagId.UnknownMember, syntax.NameSpan, $"'{label}' has no '{syntax.Name}'")
            .Add(new Note(default, "it is a '{ }' group, and these are the names it declares"));
        return MakeError(syntax.Span);
    }

    private BoundExpression BindThroughModule(ModuleSymbol module, MemberAccessExpression syntax)
    {
        if (module.Find(syntax.Name, syntax.TypeArguments.Count) is { } type)
        {
            return new BoundTypeExpression
            {
                Referenced = type,
                Type = syntax.TypeArguments.Count == 0 && type.Arity > 0
                    ? _types.SelfType(type)
                    : _types.Aggregate(type, [.. syntax.TypeArguments.Select(ResolveTypeSyntax)]),
                Span = syntax.Span,
            };
        }

        if (_compilation.Modules.ContainsKey($"{module.Name}.{syntax.Name}"))
        {
            // A module path that stops here. It names a place, and a place is not something to read.
            Report(
                DiagId.UnknownMember,
                syntax.Span,
                $"'{module.Name}.{syntax.Name}' is a module, not a value")
                .Add(new Note(default, "name a type in it, or import from it"));
            return MakeError(syntax.Span);
        }

        Report(
            DiagId.UnknownMember,
            syntax.NameSpan,
            $"module '{module.Name}' has no '{syntax.Name}'")
            .Add(new Note(default, "a module holds types, other modules, and the functions and fields it declares"));
        return MakeError(syntax.Span);
    }

    // The holder of a module's own members that declares one of this name (not a generated script body)
    private static TypeSymbol? LooseHolderWith(ModuleSymbol module, string name)
        => module.Types.Where(Compilation.IsLooseHolder).FirstOrDefault(holder => holder.Members.Any(m => m.IsStatic
            && m is not MethodSymbol { IsScriptBody: true } && string.Equals(m.Name, name, StringComparison.Ordinal)));

    /// <summary>The module a dotted path names, walked over the syntax.</summary>
    /// <remarks>
    /// Null the moment anything on the way is not a plain name — a call, an index, a generic argument
    /// — because those are values and a module is not. A type of the same name wins: <c>System</c> is
    /// a module here only when nothing else answers to it, which is the reading that can produce a
    /// value.
    /// </remarks>
    private ModuleSymbol? ModulePathOf(Expression? syntax)
    {
        switch (syntax)
        {
            case NameExpression { TypeArguments.Count: 0 } name:
                if (FindLocal(name.Name) is not null
                    || new TypeScope(_compilation, _file, _type).FindTypeSilently(name.Name) is not null)
                {
                    return null;
                }

                return _compilation.FindModuleNamed(name.Name, _file);

            case MemberAccessExpression { TypeArguments.Count: 0 } access:
                {
                    ModuleSymbol? parent = ModulePathOf(access.Target);
                    return parent is null
                        ? null
                        : _compilation.Modules.GetValueOrDefault($"{parent.Name}.{access.Name}");
                }

            default:
                return null;
        }
    }

    private BoundExpression BindObjectLiteral(ObjectLiteralExpression syntax)
    {
        if (syntax.Members.Any(m => m.ComputedKey is not null))
        {
            return BindComputedObject(syntax);
        }

        if (syntax.Members.Any(m => m.Spread))
        {
            return BindObjectSpread(syntax);
        }

        var members = new List<(string Key, BoundExpression Value)>(syntax.Members.Count);

        foreach (ObjectMemberSyntax member in syntax.Members)
        {
            if (members.Any(m => string.Equals(m.Key, member.Key, StringComparison.Ordinal)))
            {
                Report(
                    DiagId.DuplicateMember,
                    member.KeySpan,
                    $"'{member.Key}' is given twice in this object");
            }

            members.Add((member.Key, BindExpression(member.Value)));
        }

        return Typed(new BoundObjectLiteral { Members = members, Type = _types.Any, Span = syntax.Span });
    }

    /// <summary>
    /// <c>{ a: 1, [key]: value }</c>: an <c>any</c>, as its keys are known only when it runs. What comes before the first
    /// worked-out key is made as written; each member from there is put in in order (<c>Objects.with</c>, a spread's
    /// fields <c>Objects.assign</c>), a later one of a key winning.
    /// </summary>
    private BoundExpression BindComputedObject(ObjectLiteralExpression syntax)
    {
        if (_compilation.Modules.GetValueOrDefault(Builtins.SystemModule)?.Types.FirstOrDefault(t => t.Name == "Objects") is not { } objects
            || objects.Lookup("with").OfType<MethodSymbol>().FirstOrDefault() is not { } with
            || objects.Lookup("assign").OfType<MethodSymbol>().FirstOrDefault() is not { } assign)
        {
            return MakeError(syntax.Span);
        }

        int first = syntax.Members.ToList().FindIndex(m => m.ComputedKey is not null);
        BoundExpression made = Convert(BindExpression(new ObjectLiteralExpression { Members = [.. syntax.Members.Take(first)], Span = syntax.Span }), _types.Any, syntax.Span);
        ASLType owner = _types.Aggregate(objects, []);
        BoundExpression Call(MethodSymbol method, params BoundExpression[] values) => new BoundCall
        {
            Method = method, StaticOwner = owner, Type = _types.Any, Span = syntax.Span,
            Arguments = [.. values.Select(v => new BoundArgument(Convert(v, _types.Any, v.Span), ParameterMode.Value))],
        };

        foreach (ObjectMemberSyntax member in syntax.Members.Skip(first))
        {
            BoundExpression value = BindExpression(member.Value);
            if (member.Spread)
            {
                made = Call(assign, made, value);
                continue;
            }

            BoundExpression key = member.ComputedKey is { } computed
                ? BindExpression(computed)
                : new BoundLiteral { Type = _types.String, TextValue = member.Key, Span = member.KeySpan };
            made = Call(with, made, key, value is BoundUntypedLambda or BoundAnonymousMethod ? Convert(value, _types.Any, value.Span) : value);
        }

        return made;
    }

    /// <summary>
    /// <c>{ ...card, price: 4 }</c>: the objects' fields and the ones written, in order, a later one of a
    /// name winning, made one new object when it runs. Its type is the fields' when every object spread has an object
    /// type, else <c>any</c>.
    /// </summary>
    private BoundExpression BindObjectSpread(ObjectLiteralExpression syntax)
    {
        var parts = new List<BoundExpression>();
        var run = new List<(string Key, BoundExpression Value)>();
        var fields = new List<(string Name, bool Optional, ASLType Type)>();
        bool typed = true;

        void Add(string name, bool optional, ASLType type)
        {
            int at = fields.FindIndex(f => f.Name == name);
            if (at >= 0) fields[at] = (name, optional && fields[at].Optional, type);
            else fields.Add((name, optional, type));
        }

        void Flush()
        {
            if (run.Count == 0) return;
            var written = (BoundObjectLiteral)Typed(new BoundObjectLiteral { Members = [.. run], Type = _types.Any, Span = syntax.Span });
            run.Clear();
            if (NaturalType(written) is AggregateType natural)
            {
                foreach (FieldSymbol field in natural.Definition.Members.OfType<FieldSymbol>()) Add(field.Name, false, field.Type);
                parts.Add(Convert(Convert(written, natural, syntax.Span), _types.Any, syntax.Span));
                return;
            }

            typed = false;
            parts.Add(Convert(written, _types.Any, syntax.Span));
        }

        foreach (ObjectMemberSyntax member in syntax.Members)
        {
            if (!member.Spread)
            {
                if (run.Any(m => m.Key == member.Key))
                {
                    Report(DiagId.DuplicateMember, member.KeySpan, $"'{member.Key}' is given twice in this object");
                }

                run.Add((member.Key, BindExpression(member.Value)));
                continue;
            }

            Flush();
            BoundExpression spread = Plain(BindExpression(member.Value));
            if (spread.IsError) return MakeError(syntax.Span);
            if (ShapeOf(spread.Type) is { } shape)
            {
                foreach (FieldSymbol field in shape.Members.OfType<FieldSymbol>()) Add(field.Name, field.IsOptional, field.Type);
            }
            else
            {
                typed = false;
            }

            parts.Add(Convert(spread, _types.Any, member.Span));
        }

        Flush();
        var merged = new BoundObjectSpread
        {
            Parts = new BoundArrayCreation
            {
                ElementType = _types.Any,
                Elements = parts,
                Length = new BoundLiteral { Type = _types.Int, IntValue = parts.Count, Span = syntax.Span },
                Type = _types.Array(_types.Any),
                Span = syntax.Span,
            },
            Type = _types.Any,
            Span = syntax.Span,
        };

        return typed ? ConvertExplicit(merged, ObjectType(fields), syntax.Span) : merged;
    }

    private BoundExpression BindArrayLiteral(ArrayLiteralExpression syntax)
        => Typed(new BoundArrayLiteral
        {
            Elements = [.. syntax.Elements.Select((e, i) => syntax.Spreads.Count > i && syntax.Spreads[i]
                ? SpreadPart(BindExpression(e)) : BindExpression(e))],
            SplicesArrays = syntax.SplicesArrays,
            Spreads = syntax.Spreads,
            Type = _types.Any,
            Span = syntax.Span,
        });

    /// <summary>One name of a destructuring declaration, read from the value it holds by that value's type: a field (an
    /// <c>any</c>'s too), an item (an array's, a list's, a tuple's...), or the rest; its default when that is null.</summary>
    private BoundExpression BindDestructured(DestructuredExpression syntax)
    {
        if (syntax.WholeAs is { } written)
        {
            return Convert(BindExpression(syntax.Source), ResolveTypeSyntax(written), syntax.Span);
        }

        BoundExpression source = BindExpression(syntax.Source);
        if (source.IsError) return source;
        Span at = syntax.Span;
        LiteralExpression Number(int value) => new() { Literal = TokenKind.IntLiteral, Text = value.ToString(System.Globalization.CultureInfo.InvariantCulture), Span = at };
        LiteralExpression Text(string value) => new() { Literal = TokenKind.StringLiteral, Text = "\"" + value.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"", Span = at };
        Expression Field(string key) => key.Length > 0 && (char.IsLetter(key[0]) || key[0] == '_') && key.All(c => char.IsLetterOrDigit(c) || c == '_')
            ? new MemberAccessExpression { Target = syntax.Source, Name = key, NameSpan = at, Span = at }
            : new ElementAccessExpression { Target = syntax.Source, Indices = [Text(key)], Span = at };
        Expression Call(Expression target, string name, params Expression[] arguments) => new InvocationExpression
        {
            Target = new MemberAccessExpression { Target = target, Name = name, NameSpan = at, Span = at },
            Arguments = [.. arguments.Select(a => new ArgumentSyntax { Value = a, Span = at })], Span = at,
        };

        Expression read;
        if (syntax.IsRest && syntax.IsItem)
        {
            // The items from its index on: an array's (an `any`'s read as one), any other collection's made an array first
            read = source.Type is ArrayType { Rank: 1 } || source.Type.Kind == TypeKind.Any
                ? Call(syntax.Source, "slice", Number(syntax.Index))
                : Call(new ArrayLiteralExpression { Elements = [syntax.Source], Spreads = [true], Span = at }, "slice", Number(syntax.Index));
        }
        else if (syntax.IsRest)
        {
            // The fields the others do not take: an object type's as an object of them, an `any`'s found when it runs
            if (source.Type.Kind == TypeKind.Any)
            {
                if (_compilation.Modules.GetValueOrDefault(Builtins.SystemModule)?.Types.FirstOrDefault(t => t.Name == "Objects") is not { } objects
                    || objects.Lookup("omit").OfType<MethodSymbol>().FirstOrDefault() is not { } omit)
                {
                    return MakeError(at);
                }

                return new BoundCall
                {
                    Method = omit, StaticOwner = _types.Aggregate(objects, []), Type = _types.Any, Span = at,
                    Arguments = [new BoundArgument(source, ParameterMode.Value),
                        new BoundArgument(BindExpression(new ArrayLiteralExpression { Elements = [.. syntax.Taken.Select(Text)], Span = at }) is var keys
                            ? Convert(keys, _types.Array(_types.String), at) : null!, ParameterMode.Value)],
                };
            }

            if (_compilation.ShapeFields(source.Type) is not { } fields)
            {
                Report(DiagId.BadDestructure, at, $"the rest of a '{source.Type}' cannot be told: an object type's or an any's can");
                return MakeError(at);
            }

            read = new ObjectLiteralExpression
            {
                Members = [.. fields.Where(f => !syntax.Taken.Contains(f.Name))
                    .Select(f => new ObjectMemberSyntax { Key = f.Name, KeySpan = at, Value = Field(f.Name), Span = at })],
                Span = at,
            };
        }
        else if (syntax.Key is { } key)
        {
            read = Field(key);
        }
        else
        {
            // An item: an array's past its end is null when it has a default (`at`), as TypeScript's undefined
            read = source.Type is ArrayType { Rank: 1 } && syntax.Default is not null
                ? Call(syntax.Source, "at", Number(syntax.Index))
                : new ElementAccessExpression { Target = syntax.Source, Indices = [Number(syntax.Index)], Span = at };
        }

        if (syntax.Default is { } fallback)
        {
            read = new BinaryExpression { Operator = TokenKind.QuestionQuestion, Left = read, Right = fallback, Span = at };
        }

        return BindExpression(read);
    }

    /// <summary>What is spread into an array literal, as an array: an array as it is, a string its characters, any other
    /// collection its items (<c>Arrays.from</c>); an <c>any</c> read as an array when the literal is made.</summary>
    private BoundExpression SpreadPart(BoundExpression spread)
    {
        if (spread.IsError || spread.Type is ArrayType { Rank: 1 } || spread.Type.Kind == TypeKind.Any) return spread;
        if (spread.Type.Kind == TypeKind.String) return ConvertExplicit(spread, _types.Array(_types.Char), spread.Span);

        var walk = new BoundForeach { Collection = spread, Span = spread.Span };
        ASLType item = ResolveElementType(walk, new ForeachStatement { Span = spread.Span });
        if (item.IsError) return MakeError(spread.Span);
        if (_compilation.FindType("System.Collections.Iterable", 1) is not { } iterable || ArrayMethods("from") is not [MethodSymbol from, ..])
        {
            return MakeError(spread.Span);
        }

        return new BoundCall
        {
            Method = from, MethodTypeArguments = [item], StaticOwner = _types.Aggregate((TypeSymbol)from.Container!, []),
            Arguments = [new BoundArgument(Convert(spread, _types.Aggregate(iterable, [item]), spread.Span), ParameterMode.Value)],
            Type = _types.Array(item), Span = spread.Span,
        };
    }

    // Whether an element of an array literal is spread, and what each of its items is then
    private static bool IsSpread(BoundArrayLiteral listed, int index) => listed.Spreads.Count > index && listed.Spreads[index];

    private ASLType SpreadItem(BoundExpression spread) => spread.Type is ArrayType { Rank: 1 } array ? array.Element : _types.Any;

    private static (MethodSymbol? Getter, MethodSymbol? Setter) AccessorsIn(IReadOnlyList<Symbol> members)
    {
        MethodSymbol? getter = null;
        MethodSymbol? setter = null;

        foreach (Symbol member in members)
        {
            if (member is MethodSymbol { IsPropertyGet: true } get)
            {
                getter ??= get;
            }
            else if (member is MethodSymbol { IsPropertySet: true } set)
            {
                setter ??= set;
            }
        }

        return (getter, setter);
    }

    private ASLType PropertyType(MethodSymbol? getter, MethodSymbol? setter, ASLType? through)
        => getter is not null ? Substituted(getter.ReturnType, through)
            : setter is { Parameters.Count: > 0 } ? Substituted(setter.Parameters[0].Type, through)
            : _types.Error;

    /// <summary>A <c>const</c> field is never written (every read is its value, folded in: a write would be lost
    /// silently); a <c>final</c> one is settled unless we are in the constructor that settles it.</summary>
    private ValueCategory FieldCategory(FieldSymbol field)
        => field.IsConstant || ((field.Modifiers & Modifier.Final) != 0 && !FinalIsSettable(field))
            ? ValueCategory.ReadOnly
            : ValueCategory.Variable;

    /// <summary>
    /// Whether a <c>final</c> field may be assigned from where we are.
    /// </summary>
    /// <remarks>
    /// True only inside a constructor of the type that declares it, which is what makes the guarantee
    /// worth having: everywhere else in the program the field is settled.
    /// </remarks>
    private bool FinalIsSettable(FieldSymbol field)
        => _method is { Kind: SymbolKind.Constructor }
            && ReferenceEquals(field.Container, _type);
}
