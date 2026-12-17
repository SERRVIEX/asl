#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Operators, conversions and the expressions built out of them.</summary>
public sealed partial class Binder
{
    /// <summary>
    /// What compound assignment each token stands for.
    /// </summary>
    /// <remarks>
    /// <c>&gt;&gt;=</c> maps to itself because there is no <c>&gt;&gt;</c> token to map to — the lexer
    /// never makes one, or it would swallow the close of a nested generic.
    /// </remarks>
    private static readonly Dictionary<TokenKind, TokenKind> CompoundOperators = new()
    {
        [TokenKind.PlusEqual] = TokenKind.Plus,
        [TokenKind.QuestionQuestionEqual] = TokenKind.QuestionQuestion,
        [TokenKind.MinusEqual] = TokenKind.Minus,
        [TokenKind.StarEqual] = TokenKind.Star,
        [TokenKind.SlashEqual] = TokenKind.Slash,
        [TokenKind.PercentEqual] = TokenKind.Percent,
        [TokenKind.AmpersandEqual] = TokenKind.Ampersand,
        [TokenKind.PipeEqual] = TokenKind.Pipe,
        [TokenKind.CaretEqual] = TokenKind.Caret,
        [TokenKind.LessLessEqual] = TokenKind.LessLess,
        [TokenKind.GreaterGreaterEqual] = TokenKind.GreaterGreaterEqual,
        [TokenKind.GreaterGreaterGreaterEqual] = TokenKind.GreaterGreaterGreater,
    };

    // A `?:` of two object types, made their union: its branches as they were before
    private readonly Dictionary<BoundConditional, (BoundExpression WhenTrue, BoundExpression WhenFalse)> _unionBranches = [];

    /// <summary>The operator's spelling, for a diagnostic.</summary>
    private static string OperatorText(TokenKind op)
        => op == TokenKind.GreaterGreaterEqual ? ">>" : Tokens.NameOf(op).Trim('\'');

    private static bool IsComparison(TokenKind op) => op is TokenKind.EqualEqual or TokenKind.BangEqual
        or TokenKind.Less or TokenKind.LessEqual or TokenKind.Greater or TokenKind.GreaterEqual;

    private static bool IsArithmetic(TokenKind op) => op is TokenKind.Plus or TokenKind.Minus
        or TokenKind.Star or TokenKind.Slash or TokenKind.Percent;

    private static bool IsBitwise(TokenKind op) => op is TokenKind.Ampersand or TokenKind.Pipe
        or TokenKind.Caret or TokenKind.LessLess or TokenKind.GreaterGreaterEqual or TokenKind.GreaterGreaterGreater;

    /// <summary>The type an arithmetic operation produces from two operands.</summary>
    /// <remarks>
    /// Widens to the larger of the two, which is the only rule that surprises nobody — and never
    /// below <c>int</c>: <c>byte + byte</c> is an <c>int</c>, because two bytes overflow one and
    /// every language that returns a byte here has a well-known class of bug for it.
    /// </remarks>
    private ASLType ArithmeticResult(ASLType left, ASLType right)
    {
        static int Rank(ASLType type) => type.Kind switch
        {
            TypeKind.Byte => 1,
            TypeKind.Char => 2,
            TypeKind.Int => 3,
            TypeKind.Long => 4,
            TypeKind.Float => 5,
            TypeKind.Double => 6,
            _ => 0,
        };

        int leftRank = Rank(left);
        int rightRank = Rank(right);
        if (leftRank == 0 || rightRank == 0)
        {
            return _types.Error;
        }

        return System.Math.Max(System.Math.Max(leftRank, rightRank), 3) switch
        {
            3 => _types.Int,
            4 => _types.Long,
            5 => _types.Float,
            _ => _types.Double,
        };
    }

    private BoundExpression BindUnary(UnaryExpression syntax)
    {
        BoundExpression operand = Plain(syntax.Operator is TokenKind.PlusPlus or TokenKind.MinusMinus ? BindPlace(syntax.Operand) : BindExpression(syntax.Operand));
        if (operand.IsError)
        {
            return operand;
        }

        var unary = new BoundUnary
        {
            Operator = syntax.Operator,
            Operand = operand,
            Span = syntax.Span,
            IsPrefix = true,
        };

        bool isIncrement = syntax.Operator is TokenKind.PlusPlus or TokenKind.MinusMinus;
        if (isIncrement)
        {
            if (!operand.IsVariable)
            {
                Report(
                    DiagId.NotAssignable,
                    syntax.Span,
                    $"'{OperatorText(syntax.Operator)}' needs a variable");
                return MakeError(syntax.Span);
            }

            NoteWrite(operand);
        }

        switch (syntax.Operator)
        {
            case TokenKind.Bang:
                unary.Type = _types.Bool;
                if (operand.Type.Kind == TypeKind.Bool)
                {
                    return Fold(unary);
                }

                // `!value` of an `any`: not its truthiness
                if (ReferenceEquals(operand.Type, _types.Any))
                {
                    unary.Operand = RequireBool(operand, "operand of '!'");
                    return unary;
                }

                break;

            case TokenKind.Minus:
            case TokenKind.Plus:
            case TokenKind.Tilde:
            case TokenKind.PlusPlus:
            case TokenKind.MinusMinus:
                if (operand.Type.IsNumeric)
                {
                    // A unary operation on a byte or char produces an int, for the same reason
                    // addition does: the operand's own range is not the result's. An increment is the
                    // exception — it writes back, so it must stay the variable's type.
                    unary.Type = isIncrement ? operand.Type
                        : operand.Type.Kind is TypeKind.Byte or TypeKind.Char ? _types.Int
                        : operand.Type;
                    return Fold(unary);
                }

                // `-value` of an `any`: worked out when it runs, as `0 - value` (a number negated, anything else the
                // exception a subtraction of it is)
                if (syntax.Operator == TokenKind.Minus && ReferenceEquals(operand.Type, _types.Any))
                {
                    return new BoundDynamicBinary
                    {
                        Operator = TokenKind.Minus,
                        Left = Convert(new BoundLiteral { Type = _types.Int, IntValue = 0, Span = syntax.Span }, _types.Any, syntax.Span),
                        Right = operand,
                        Type = _types.Any,
                        Span = syntax.Span,
                    };
                }

                break;

            default:
                return MakeError(syntax.Span);
        }

        // `~Perm.Write`: every bit but its, of a flags enum
        if (syntax.Operator == TokenKind.Tilde && FlagsBacking(operand.Type) is { } bits)
        {
            unary.Operand = ConvertExplicit(operand, bits, syntax.Span);
            unary.Type = bits;
            return ConvertExplicit(unary, operand.Type, syntax.Span);
        }

        if (FindOperator(operand.Type, syntax.Operator, 1) is { } found)
        {
            unary.Method = found;
            unary.Type = found.ReturnType;
            return unary;
        }

        Report(
            DiagId.NoSuchOperator,
            syntax.Span,
            $"'{OperatorText(syntax.Operator)}' does not apply to '{operand.Type}'");
        return MakeError(syntax.Span);
    }

    private BoundExpression BindPostfix(PostfixExpression syntax)
    {
        BoundExpression operand = syntax.Operator == TokenKind.Bang ? BindExpression(syntax.Operand) : BindPlace(syntax.Operand);
        if (operand.IsError)
        {
            return operand;
        }

        // `value!`: a nullable's value, a reference as it is, sure not to be null
        if (syntax.Operator == TokenKind.Bang)
        {
            return operand.Type is NullableType { Element: var element } ? ConvertExplicit(operand, element, syntax.Span) : operand;
        }

        if (!operand.IsVariable)
        {
            Report(
                DiagId.NotAssignable,
                syntax.Span,
                $"'{OperatorText(syntax.Operator)}' needs a variable");
            return MakeError(syntax.Span);
        }

        if (!operand.Type.IsNumeric && FindOperator(operand.Type, syntax.Operator, 1) is null)
        {
            Report(
                DiagId.NoSuchOperator,
                syntax.Span,
                $"'{OperatorText(syntax.Operator)}' does not apply to '{operand.Type}'");
            return MakeError(syntax.Span);
        }

        NoteWrite(operand);
        return new BoundUnary
        {
            Operator = syntax.Operator,
            Operand = operand,
            IsPrefix = false,
            Type = operand.Type,
            Span = syntax.Span,

            // A type's own `++` (`operator ++(a: N)`): what the generator calls to make the new value
            Method = operand.Type.IsNumeric ? null : FindOperator(operand.Type, syntax.Operator, 1),
        };
    }

    private BoundExpression BindBinary(BinaryExpression syntax)
    {
        // `x != null && x > 2`: the right is bound knowing what the left proved (BinderNarrowing)
        if (syntax.Operator is TokenKind.AmpersandAmpersand or TokenKind.PipePipe)
        {
            return BindLogical(syntax);
        }

        BoundExpression left = Plain(BindExpression(syntax.Left));
        BoundExpression right = Plain(BindExpression(syntax.Right));
        if (left.IsError || right.IsError)
        {
            return MakeError(syntax.Span);
        }

        // A pattern that names a class (`Cat => "cat"`, `case Dog:`): the value tested as one
        if (syntax.Left is ConditionalReceiverExpression && syntax.Operator == TokenKind.EqualEqual
            && right is BoundTypeExpression { Type: AggregateType named })
        {
            return new BoundTypeTest { Operand = left, TargetType = named, Type = _types.Bool, Span = syntax.Span };
        }

        // Asked of the variable, not of what it was narrowed to: `x == null` and `x ?? 0` of an `int?` known to hold
        // an int still compare and fall back as an `int?`
        if (syntax.Operator is TokenKind.EqualEqual or TokenKind.BangEqual && (left.Type.IsNull || right.Type.IsNull)
            || syntax.Operator == TokenKind.QuestionQuestion)
        {
            left = Unnarrowed(left);
            right = Unnarrowed(right);
        }

        if (JoinedFunctions(syntax.Operator, left, right, syntax.Span) is { } joined)
        {
            return joined;
        }

        var binary = new BoundBinary
        {
            Operator = syntax.Operator,
            Left = left,
            Right = right,
            Span = syntax.Span,
        };

        TokenKind op = syntax.Operator;

        if (op == TokenKind.QuestionQuestion)
        {
            if (DelegateInvokeOf(left.Type) is not null
                && right is BoundMethodReference or BoundUntypedLambda or BoundAnonymousMethod)
            {
                binary.Type = left.Type;
                binary.Right = Convert(right, left.Type, syntax.Span);
                return binary;
            }

            // `maybe ?? 7` with an `int?`: its value when it has one, else 7 — an `int`. The
            // left stays nullable; generating it unwraps the value it holds.
            if (left.Type is NullableType { Element: { IsValueType: true } element }
                && _conversions.HasImplicit(right.Type, element))
            {
                binary.Type = element;
                binary.Right = Convert(right, element, syntax.Span);
                return binary;
            }

            // `a ?? null`: a's type
            if (right.Type.IsNull && !left.Type.IsValueType)
            {
                binary.Type = left.Type;
                binary.Right = Convert(right, left.Type, syntax.Span);
                return binary;
            }

            // `a ?? b` yields b's type when a is null; requiring the two to agree is the only rule
            // that does not need a common-type search.
            binary.Type = right.Type;
            binary.Left = Convert(left, right.Type, syntax.Span);
            binary.Right = Convert(right, right.Type, syntax.Span);
            return binary;
        }

        if (op == TokenKind.Plus
            && (left.Type.Kind == TypeKind.String || right.Type.Kind == TypeKind.String))
        {
            return BindConcatenation(binary, left, right, syntax);
        }

        // An `any` on either side: worked out when it runs, a comparison a bool, the rest an `any`. So is
        // `==` or `!=` of a union held as an `any` (`size == "large"` of a `"small" | "large" | int`): compared as what
        // it holds, not as where it is kept (two equal strings are two strings); anything else of one is narrowed first
        // A `T?` against a value (`n == 5`, `n == m`) compares what the two hold, as C# does; against `null` it is
        // the test for nothing it already was
        static bool HeldAsAny(ASLType type) => type is UnionType { Kind: TypeKind.Any };
        static bool NullableValue(ASLType type) => type is NullableType { Element.IsValueType: true };
        if ((IsComparison(op) || IsArithmetic(op)) && (ReferenceEquals(left.Type, _types.Any) || ReferenceEquals(right.Type, _types.Any))
            || op is TokenKind.EqualEqual or TokenKind.BangEqual && (HeldAsAny(left.Type) || HeldAsAny(right.Type))
            || op is TokenKind.EqualEqual or TokenKind.BangEqual && !left.Type.IsNull && !right.Type.IsNull
                && (NullableValue(left.Type) || NullableValue(right.Type)))
        {
            return new BoundDynamicBinary
            {
                Operator = op,
                Left = Convert(left, _types.Any, syntax.Span),
                Right = Convert(right, _types.Any, syntax.Span),
                Type = IsComparison(op) ? _types.Bool : _types.Any,
                Span = syntax.Span,
            };
        }

        if (IsComparison(op))
        {
            return BindComparison(binary, left, right, op, syntax);
        }

        if (IsArithmetic(op) || IsBitwise(op))
        {
            return BindArithmetic(binary, left, right, op, syntax);
        }

        return MakeError(syntax.Span);
    }

    /// <summary><c>string + anything</c>, the one place a non-numeric <c>+</c> is expected.</summary>
    private BoundExpression BindConcatenation(
        BoundBinary binary, BoundExpression left, BoundExpression right, BinaryExpression syntax)
    {
        // "anything" stops at a method that was never called. Concatenation converts its operand to
        // text, and an uncalled method has no text — `"got: " + t.Name` would concatenate a null and
        // say nothing about it, which is the one outcome worse than not compiling.
        foreach (BoundExpression side in new[] { left, right })
        {
            if (side is BoundMethodReference reference)
            {
                Report(
                    DiagId.NotCallable,
                    side.Span,
                    $"'{reference.Name}' is a method; call it with '()'")
                    .Add(new Note(
                        default,
                        "a method has no text of its own - concatenate what calling it returns"));
                return MakeError(syntax.Span);
            }
        }

        // A bare type parameter is fine here: the body is generated once per instantiation, so by the
        // time this becomes an instruction the generator knows whether `T` is an int or a string.
        binary.Type = _types.String;
        return Fold(binary);
    }

    private BoundExpression BindComparison(
        BoundBinary binary,
        BoundExpression left,
        BoundExpression right,
        TokenKind op,
        BinaryExpression syntax)
    {
        bool ordered = op is not (TokenKind.EqualEqual or TokenKind.BangEqual);

        // A char is a code point, and code points have an order — `c >= '0' && c <= '9'` is how every
        // parser written in any language asks whether something is a digit.
        static bool Comparable(ASLType type) => type.IsNumeric || type.Kind == TypeKind.Char;

        if (Comparable(left.Type) && Comparable(right.Type))
        {
            ASLType common = ArithmeticResult(left.Type, right.Type);
            binary.Left = Convert(left, common, syntax.Span);
            binary.Right = Convert(right, common, syntax.Span);
            binary.Type = _types.Bool;
            return Fold(binary);
        }

        // A type's own `==` (`public static operator ==(a: Vec, b: Vec): bool`) before what the runtime compares: two
        // structs of the same value are not the same object, and its operator is what says they are equal
        if (!left.Type.IsNull && !right.Type.IsNull && BindBinaryOperator(binary, left, right, op, syntax.Span))
        {
            return binary;
        }

        if ((ordered || !left.Type.IsReferenceType || !right.Type.IsReferenceType)
            && NumericOperands(left, right) is { } numbers)
        {
            return BindComparison(binary, numbers.Left, numbers.Right, op, syntax);
        }

        // Reference and enum equality: one side must convert to the other, or the comparison is
        // between two things that can never be equal, which is a mistake worth reporting.
        if (!ordered
            && (_conversions.HasImplicit(left.Type, right.Type)
                || _conversions.HasImplicit(right.Type, left.Type)))
        {
            binary.Type = _types.Bool;
            return binary;
        }

        // Two members of one enum are in the order of their numbers
        if (ordered && SameEnum(left.Type, right.Type) is { } backing)
        {
            binary.Left = ConvertExplicit(left, backing, syntax.Span);
            binary.Right = ConvertExplicit(right, backing, syntax.Span);
            binary.Type = _types.Bool;
            return Fold(binary);
        }

        Report(
            DiagId.NoSuchOperator,
            syntax.Span,
            $"'{OperatorText(op)}' does not apply to '{left.Type}' and '{right.Type}'");
        return MakeError(syntax.Span);
    }

    // The type an enum's values are held as, when both sides are values of the same enum
    private static ASLType? SameEnum(ASLType left, ASLType right)
        => left is AggregateType { Definition: { AggregateKind: AggregateKind.Enum, BackingType: { } backing } } && ReferenceEquals(left, right)
            ? backing
            : null;

    // The type a flags enum's values are held as; null for anything else
    private static ASLType? FlagsBacking(ASLType type)
        => type is AggregateType { Definition: { AggregateKind: AggregateKind.Enum, IsFlags: true, BackingType: { } backing } } ? backing : null;

    private BoundExpression BindArithmetic(
        BoundBinary binary,
        BoundExpression left,
        BoundExpression right,
        TokenKind op,
        BinaryExpression syntax)
    {
        if (left.Type.IsNumeric && right.Type.IsNumeric)
        {
            if (IsBitwise(op) && (!left.Type.IsIntegral || !right.Type.IsIntegral))
            {
                Report(
                    DiagId.NoSuchOperator,
                    syntax.Span,
                    $"'{OperatorText(op)}' applies to integers, not to '{left.Type}' and '{right.Type}'");
                return MakeError(syntax.Span);
            }

            ASLType common = ArithmeticResult(left.Type, right.Type);
            binary.Left = Convert(left, common, syntax.Span);
            binary.Right = Convert(right, common, syntax.Span);
            binary.Type = common;
            return Fold(binary);
        }

        if (BindBinaryOperator(binary, left, right, op, syntax.Span))
        {
            return binary;
        }

        if (NumericOperands(left, right) is { } numbers)
        {
            return BindArithmetic(binary, numbers.Left, numbers.Right, op, syntax);
        }

        // `Perm.Read | Perm.Write`: the bits of a flags enum combined, still that enum
        if (op is TokenKind.Pipe or TokenKind.Ampersand or TokenKind.Caret
            && SameEnum(left.Type, right.Type) is { } bits && FlagsBacking(left.Type) is not null)
        {
            binary.Left = ConvertExplicit(left, bits, syntax.Span);
            binary.Right = ConvertExplicit(right, bits, syntax.Span);
            binary.Type = bits;
            return ConvertExplicit(Fold(binary), left.Type, syntax.Span);
        }

        Report(
            DiagId.NoSuchOperator,
            syntax.Span,
            $"'{OperatorText(op)}' does not apply to '{left.Type}' and '{right.Type}'");
        return MakeError(syntax.Span);
    }

    private bool BindBinaryOperator(BoundBinary binary, BoundExpression left, BoundExpression right, TokenKind op, Span span)
    {
        var applicable = new List<MethodSymbol>();
        foreach (ASLType type in new[] { left.Type, right.Type }.Distinct())
        {
            if (type is not AggregateType aggregate) continue;
            foreach (Symbol member in aggregate.Definition.Members)
            {
                if (member is MethodSymbol { Kind: SymbolKind.Operator, IsCompoundOperator: false } method
                    && method.Operator == op && method.Parameters.Count == 2
                    && FitsImplicitly(left, Substituted(method.Parameters[0].Type, type))
                    && FitsImplicitly(right, Substituted(method.Parameters[1].Type, type)))
                {
                    applicable.Add(method);
                }
            }
        }

        if (applicable.Count == 0) return false;
        var arguments = new ArgumentList();
        arguments.Add(left, ParameterMode.Value, left.Span);
        arguments.Add(right, ParameterMode.Value, right.Span);
        MethodSymbol found = applicable.Count == 1 ? applicable[0] : BestOf(applicable, arguments, OperatorText(op), span, null);
        ASLType owner = left.Type is AggregateType a && a.Definition == found.Container ? left.Type : right.Type;
        binary.Method = found;
        binary.Type = Substituted(found.ReturnType, owner);
        binary.Left = Convert(left, Substituted(found.Parameters[0].Type, owner), span);
        binary.Right = Convert(right, Substituted(found.Parameters[1].Type, owner), span);
        return true;
    }

    // When no declared operator fits, try the numbers the operands implicitly become, then the usual promotion.
    private (BoundExpression Left, BoundExpression Right)? NumericOperands(BoundExpression left, BoundExpression right)
    {
        ASLType[] numbers = [_types.Byte, _types.Char, _types.Int, _types.Long, _types.Float, _types.Double];
        foreach (ASLType one in left.Type.IsNumeric ? new[] { left.Type } : numbers)
        {
            if (!FitsImplicitly(left, one)) continue;
            foreach (ASLType other in right.Type.IsNumeric ? new[] { right.Type } : numbers)
            {
                if (!FitsImplicitly(right, other)) continue;
                ASLType common = ArithmeticResult(one, other);
                if (!_conversions.HasImplicit(one, common) || !_conversions.HasImplicit(other, common)) continue;
                return (Convert(Convert(left, one, left.Span), common, left.Span),
                    Convert(Convert(right, other, right.Span), common, right.Span));
            }
        }

        return null;
    }

    private BoundExpression BindAssignmentWritten(AssignmentExpression syntax)
    {
        // Only a plain `=` is a pure write. `x += 1` reads first, so a write-only property is wrong
        // there for the same reason it is wrong on its own.
        Expression? outerWriteTarget = _writeTarget;
        if (syntax.Operator == TokenKind.Equal)
        {
            _writeTarget = syntax.Target;
        }

        BoundExpression target = BindPlace(syntax.Target);
        _writeTarget = outerWriteTarget;

        BoundExpression value = BindExpression(syntax.Value);
        if (target.IsError || value.IsError)
        {
            return MakeError(syntax.Span);
        }

        // C# 14's instance compound operator: `signal += f` calls the type's own `operator +=` on what the target holds.
        // On an object nothing is stored back, so the target needs no setter (a final field's signal takes handlers).
        MethodSymbol? inPlace = syntax.Operator == TokenKind.Equal ? null : FindCompoundOperator(target.Type, syntax.Operator, value);
        if (inPlace is not null && !target.Type.IsValueType)
        {
            return new BoundAssignment
            {
                Target = target,
                Type = target.Type,
                Span = syntax.Span,
                Category = ValueCategory.Value,
                CompoundMethod = inPlace,
                Value = Convert(value, Substituted(inPlace.Parameters[0].Type, OwnerOfMember(inPlace, target.Type)), syntax.Span),
            };
        }

        if (!target.IsVariable && !(syntax.Initializes && target is BoundFieldAccess))
        {
            ReportNotAssignable(target, syntax);
            return MakeError(syntax.Span);
        }

        NoteWrite(target);

        // `counts[k] = n`: what a record holds, written as an any; `counts[k] += 1` is `counts[k] = counts[k] + 1`
        if (_recordItems.Remove(target, out ASLType? holds))
        {
            if (syntax.Operator != TokenKind.Equal)
            {
                return BindAssignmentWritten(new AssignmentExpression
                {
                    Target = syntax.Target,
                    Value = new BinaryExpression
                    {
                        Left = syntax.Target, Operator = CompoundOperators.GetValueOrDefault(syntax.Operator, syntax.Operator),
                        Right = syntax.Value, Span = syntax.Span,
                    },
                    Span = syntax.Span,
                });
            }

            BoundExpression given = Convert(value, holds, syntax.Span);
            if (given.IsError) return MakeError(syntax.Span);
            return new BoundAssignment
            {
                Target = target, Value = Convert(given, _types.Any, syntax.Span), Type = target.Type, Span = syntax.Span, Category = ValueCategory.Value,
            };
        }

        var assignment = new BoundAssignment
        {
            Target = target,
            Type = target.Type,
            Span = syntax.Span,
            Category = ValueCategory.Value,
        };

        if (syntax.Operator == TokenKind.Equal)
        {
            assignment.Value = Convert(value, target.Type, syntax.Span);
            return assignment;
        }

        // A compound assignment uses the in-place operator when the type declared one, and otherwise
        // means `a = a + b` — which is what makes `operator +=` an optimisation rather than a second
        // spelling with its own rules.
        if (inPlace is not null)
        {
            assignment.CompoundMethod = inPlace;
            assignment.Value = Convert(value, Substituted(inPlace.Parameters[0].Type, OwnerOfMember(inPlace, target.Type)), syntax.Span);
            return assignment;
        }

        TokenKind binaryOp = CompoundOperators.GetValueOrDefault(syntax.Operator, syntax.Operator);

        // `changed += hud.onHp`: `changed = changed + hud.onHp`, functions joined as C#'s delegates
        if (JoinedFunctions(binaryOp, target, value, syntax.Span) is { } joined)
        {
            assignment.Value = joined;
            return assignment;
        }

        // `total += item.price` with an `any` on either side: worked out when it runs, as the long form is, and made the
        // target's type again (a string's `+=` stays concatenation)
        if (IsArithmetic(binaryOp) && target.Type.Kind != TypeKind.String
            && (ReferenceEquals(value.Type, _types.Any) || ReferenceEquals(target.Type, _types.Any)))
        {
            var dynamic = new BoundDynamicBinary
            {
                Operator = binaryOp,
                Left = Convert(target, _types.Any, syntax.Span),
                Right = Convert(value, _types.Any, syntax.Span),
                Type = _types.Any,
                Span = syntax.Span,
            };
            assignment.Value = ReferenceEquals(target.Type, _types.Any) ? dynamic : ConvertExplicit(dynamic, target.Type, syntax.Span);
            return assignment;
        }

        var rewritten = new BoundBinary
        {
            Operator = binaryOp,
            Left = target,
            Right = value,
            Span = syntax.Span,
        };

        if (binaryOp == TokenKind.QuestionQuestion)
        {
            // `name ??= "x"`: the target's value when it has one, else this, kept as the target's own type
            rewritten.Type = target.Type;
            rewritten.Right = Convert(value, target.Type, syntax.Span);
        }
        else if (target.Type.IsNumeric && value.Type.IsNumeric)
        {
            // Both sides widened to the common type, exactly as the long form does. Setting the
            // result type without converting the operands leaves a 32-bit value feeding a 64-bit add
            // — which a verifier catches and a backend would quietly read four bytes as eight.
            ASLType common = ArithmeticResult(target.Type, value.Type);
            rewritten.Type = common;
            rewritten.Left = Convert(target, common, syntax.Span);
            rewritten.Right = Convert(value, common, syntax.Span);
        }
        else if (target.Type.Kind == TypeKind.String && binaryOp == TokenKind.Plus)
        {
            rewritten.Type = _types.String;
        }
        else if (binaryOp is TokenKind.Pipe or TokenKind.Ampersand or TokenKind.Caret
            && SameEnum(target.Type, value.Type) is { } bits && FlagsBacking(target.Type) is not null)
        {
            // `access |= Perm.Write`: as the long form, the bits combined and made the enum again
            rewritten.Left = ConvertExplicit(target, bits, syntax.Span);
            rewritten.Right = ConvertExplicit(value, bits, syntax.Span);
            rewritten.Type = bits;
            assignment.Value = ConvertExplicit(rewritten, target.Type, syntax.Span);
            return assignment;
        }
        else if (FindOperator(target.Type, binaryOp, 2) is { } found)
        {
            rewritten.Method = found;
            rewritten.Type = found.ReturnType;
        }
        else
        {
            Report(
                DiagId.NoSuchOperator,
                syntax.Span,
                $"'{OperatorText(syntax.Operator)}' does not apply to '{target.Type}' and '{value.Type}'");
            return MakeError(syntax.Span);
        }

        // The result has to fit back into the target, or the shorthand would silently narrow where
        // the long form would not compile — with one exception: on numbers, `b &= 0x3C` and
        // `b <<= 1` narrow back to `b`'s type when the right side fits that type by itself (or the
        // operator is a shift). `b += someInt` stays an error.
        if (target.Type is PrimitiveType { IsNumeric: true } && rewritten.Type is { IsNumeric: true } result
            && !_conversions.HasImplicit(result, target.Type)
            && (binaryOp is TokenKind.LessLess or TokenKind.GreaterGreaterEqual or TokenKind.GreaterGreaterGreater
                || FitsImplicitly(value, target.Type)))
        {
            assignment.Value = ConvertExplicit(rewritten, target.Type, syntax.Span);
            return assignment;
        }

        assignment.Value = Convert(rewritten, target.Type, syntax.Span);
        return assignment;
    }

    // C#'s multicast delegates: on a function type `a + b` is Delegate.Combine and `a - b` Delegate.Remove, so a
    // function-typed field is an event (`changed += hud.onHp`, `changed -= hud.onHp`). Calls to System's Multicast
    // (MulticastFunc when it gives something back) for the function's shape, made the left side's type again; null
    // when the left side is no function or the operator is neither.
    private BoundExpression? JoinedFunctions(TokenKind op, BoundExpression left, BoundExpression right, Span span)
    {
        if (op is not (TokenKind.Plus or TokenKind.Minus) || DelegateInvokeOf(left.Type) is not { } signature)
        {
            return null;
        }

        ASLType function = left.Type;
        ASLType result = Substituted(signature.ReturnType, function);
        List<ASLType> shape = [.. signature.Parameters.Select(p => Substituted(p.Type, function))];
        if (!result.IsVoid) shape.Add(result);
        string name = result.IsVoid ? "System.Multicast" : "System.MulticastFunc";
        if (signature.Parameters.Any(p => p.Mode != ParameterMode.Value) || signature.Parameters.Count > 4
            || _compilation.FindType(name, shape.Count) is not { } multicast || multicast.OwnArity != shape.Count
            || multicast.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == (op == TokenKind.Plus ? "combine" : "remove"))
                is not { } method)
        {
            Report(DiagId.NoSuchOperator, span,
                $"'{OperatorText(op)}' joins functions of up to four arguments, none 'ref' or 'out': not '{function}'");
            return MakeError(span);
        }

        ASLType owner = _types.Aggregate(multicast, shape);
        ASLType parameter = Substituted(method.Parameters[0].Type, owner);
        BoundExpression first = Convert(left, parameter, span);
        BoundExpression second = Convert(right, parameter, span);
        if (first.IsError || second.IsError) return MakeError(span);
        var call = new BoundCall
        {
            Method = method,
            StaticOwner = owner,
            Type = Substituted(method.ReturnType, owner),
            Span = span,
            Arguments = [new BoundArgument(first, ParameterMode.Value), new BoundArgument(second, ParameterMode.Value)],
        };
        return Convert(call, function, span);
    }

    // Whether a value converts to a type on its own: an integer literal by whether it holds the value
    private bool FitsImplicitly(BoundExpression value, ASLType type)
        => AsConstant(value) is { IsNull: false } literal && value.Type.IsIntegral
            ? _conversions.ClassifyFromLiteral(value.Type, type, true, literal.IntValue).IsImplicit
            : _conversions.HasImplicit(value.Type, type);

    // The type's instance `operator «op»=` (C# 14), its own or a base class's, the nearest first: the one whose
    // parameter, read on the type as used (`Signal<int>`'s `Action<T>` is an `Action<int>`), takes the value, else the
    // only one there is (converting the value then says why it does not fit)
    private MethodSymbol? FindCompoundOperator(ASLType type, TokenKind op, BoundExpression value)
    {
        MethodSymbol? only = null;
        int found = 0;
        var seen = new HashSet<TypeSymbol>();
        for (TypeSymbol? at = (type as AggregateType)?.Definition; at is not null && seen.Add(at); at = at.BaseSymbol)
        {
            foreach (Symbol member in at.Members)
            {
                if (member is not MethodSymbol { Kind: SymbolKind.Operator, IsCompoundOperator: true } candidate
                    || candidate.Operator != op || candidate.Parameters.Count != 1)
                {
                    continue;
                }

                if (FitsImplicitly(value, Substituted(candidate.Parameters[0].Type, OwnerOfMember(candidate, type))))
                {
                    return candidate;
                }

                only = candidate;
                found++;
            }
        }

        return found == 1 ? only : null;
    }

    private void ReportNotAssignable(BoundExpression target, AssignmentExpression syntax)
    {
        Span where = syntax.Target?.Span ?? syntax.Span;

        // A `final` field says exactly which window it had, because "read-only" on its own leaves the
        // reader to work out whether it is a property, a const or a field, and where — if anywhere —
        // it could have been written.
        // A module's `const` (no class of its own: the file's hidden one)
        if (target is BoundFieldAccess { Field: { } constant }
            && (constant.Modifiers & Modifier.Final) != 0 && constant.Container?.Name.StartsWith('$') == true)
        {
            Report(DiagId.NotAssignable, where, $"'{constant.Name}' is a const and cannot be assigned")
                .Add(new Note(default, $"declare it with 'let' to change it: 'let {constant.Name} = ...'"));
            return;
        }

        if (target is BoundFieldAccess { Field: { } settled }
            && (settled.Modifiers & Modifier.Final) != 0)
        {
            string owner = settled.Container?.Name ?? "its type";
            string kind = (settled.Modifiers & Modifier.Static) != 0 ? "a static " : "a ";
            Report(
                DiagId.NotAssignable,
                where,
                $"'{settled.Name}' is final and is already settled")
                .Add(new Note(
                    default,
                    $"assign it where it is declared, or in {kind}constructor of '{owner}'"));
            return;
        }

        Report(
            DiagId.NotAssignable,
            where,
            (target is BoundFieldAccess { Target: BoundLocal { Local.SharedValue: not null } box } ? box : target) is BoundLocal { Local.IsConst: true } local
                ? $"'{local.Local.Name}' is a const and cannot be assigned"
                : target.IsReadOnlyReference
                ? "this is read through an 'in' parameter or a 'ref final' local, and cannot be assigned"
                : target.Category == ValueCategory.ReadOnly
                ? "this is read-only and cannot be assigned"
                : "the left of an assignment must be a variable");
    }

    /// <summary><c>a?.B</c>: <c>a</c> evaluated once, and the access only when it is not null. Its
    /// value is the access's, made nullable: an <c>int</c> member gives an <c>int?</c>.</summary>
    private BoundExpression BindConditionalAccess(ConditionalAccessExpression syntax)
    {
        BoundExpression target = BindExpression(syntax.Target);
        if (target.IsError)
        {
            return target;
        }

        if (!target.Type.IsReferenceType || target.Type.Kind == TypeKind.TypeParameter)
        {
            Report(DiagId.CannotConvert, syntax.Target.Span, $"'?.' needs something that can be null, and '{target.Type}' cannot");
            return MakeError(syntax.Span);
        }

        var receiver = new BoundConditionalReceiver { Type = target.Type, Span = syntax.Target.Span, Category = ValueCategory.Value };
        _receivers.Add(receiver);
        BoundExpression access = BindExpression(syntax.Access);
        _receivers.RemoveAt(_receivers.Count - 1);
        if (access.IsError)
        {
            return access;
        }

        ASLType type = access.Type.IsVoid || !access.Type.IsValueType || access.Type is NullableType
            ? access.Type
            : _types.Nullable(access.Type);
        return new BoundConditionalAccess
        {
            Target = target,
            Receiver = receiver,
            Access = ReferenceEquals(type, access.Type) ? access : Convert(access, type, syntax.Span),
            Type = type,
            Span = syntax.Span,
        };
    }

    /// <summary><c>new Pet { Name = "rex" }</c>, <c>new List&lt;int&gt; { 1, 2 }</c>: made, then filled in.</summary>
    private BoundExpression BindInitializedCreation(ObjectCreationExpression syntax)
    {
        BoundExpression creation = BindObjectCreation(syntax);
        if (creation.IsError)
        {
            return creation;
        }

        var receiver = new BoundConditionalReceiver { Type = creation.Type, Span = syntax.Span, Category = ValueCategory.Variable };
        _receivers.Add(receiver);
        var actions = new List<BoundExpression>(syntax.Initializers.Count);
        foreach (Expression action in syntax.Initializers)
        {
            actions.Add(BindExpression(action));
        }

        _receivers.RemoveAt(_receivers.Count - 1);
        return new BoundInitializedCreation { Creation = creation, Receiver = receiver, Actions = actions, Type = creation.Type, Span = syntax.Span };
    }

    /// <summary><c>hp switch { &lt;= 0 =&gt; "dead", &lt; 30 =&gt; "hurt", _ =&gt; "fine" }</c>: the arms'
    /// results agree on one type, the first arm's (others convert to it).</summary>
    private BoundExpression BindSwitchExpression(SwitchExpression syntax)
    {
        BoundExpression value = BindExpression(syntax.Value);
        if (value.IsError)
        {
            return value;
        }

        var receiver = new BoundConditionalReceiver { Type = value.Type, Span = syntax.Value.Span, Category = ValueCategory.Value };
        _receivers.Add(receiver);
        var arms = new List<(BoundExpression? Condition, BoundExpression Result)>(syntax.Arms.Count);
        bool exhaustive = false;
        foreach (SwitchArm arm in syntax.Arms)
        {
            // Each arm a scope of its own: the name its pattern gives (`int n =>`) is that arm's, and the next may give it too
            PushScope();
            BoundExpression? condition = arm.Condition is null ? null : RequireBool(BindExpression(arm.Condition), "pattern");
            exhaustive |= condition is null;
            arms.Add((condition, BindExpression(arm.Result)));
            PopScope();
        }

        _receivers.RemoveAt(_receivers.Count - 1);

        ASLType? type = arms.Select(a => a.Result).FirstOrDefault(r => !r.IsError && r is not BoundLiteral { IsNull: true })?.Type;
        if (type is null)
        {
            Report(DiagId.CannotConvert, syntax.Span, "a switch expression needs an arm whose value has a type");
            return MakeError(syntax.Span);
        }

        for (int i = 0; i < arms.Count; i++)
        {
            arms[i] = (arms[i].Condition, Convert(arms[i].Result, type, arms[i].Result.Span));
        }

        var bound = new BoundSwitchExpression { Value = value, Receiver = receiver, Arms = arms, Type = type, Span = syntax.Span };
        if (!exhaustive)
        {
            // No `_`: a value nothing matches is a fault
            var raise = new ThrowStatement
            {
                Value = new ObjectCreationExpression
                {
                    Type = new NamedTypeSyntax { Segments = [new NameSegment("InvalidOperationException", syntax.Span, [])], Span = syntax.Span },
                    Arguments = [new ArgumentSyntax { Value = new LiteralExpression { Literal = TokenKind.StringLiteral, Text = "\"no arm of the switch matches the value\"", Span = syntax.Span }, Span = syntax.Span }],
                    Span = syntax.Span,
                },
                Span = syntax.Span,
            };
            bound.Unmatched = BindStatement(raise);
        }

        return bound;
    }

    private BoundExpression BindConditional(ConditionalExpression syntax)
    {
        BoundExpression condition = RequireBool(BindExpression(syntax.Condition), "condition");
        var (bothTrue, bothFalse) = BindBranches(condition, syntax.WhenTrue, syntax.WhenFalse);
        var conditional = new BoundConditional
        {
            Condition = condition,
            WhenTrue = bothTrue,
            WhenFalse = bothFalse,
            Span = syntax.Span,
        };

        BoundExpression whenTrue = conditional.WhenTrue;
        BoundExpression whenFalse = conditional.WhenFalse;

        if (whenTrue.IsError || whenFalse.IsError)
        {
            conditional.Type = _types.Error;
            return conditional;
        }

        // The result is whichever branch the other converts to. Neither converting is an error rather
        // than a search for a shared base, which would find `any` and box both sides silently.
        if (ReferenceEquals(whenTrue.Type, whenFalse.Type))
        {
            conditional.Type = whenTrue.Type;
        }
        else if (_conversions.HasImplicit(whenFalse.Type, whenTrue.Type))
        {
            conditional.Type = whenTrue.Type;
            conditional.WhenFalse = Convert(whenFalse, whenTrue.Type, syntax.Span);
        }
        else if (_conversions.HasImplicit(whenTrue.Type, whenFalse.Type))
        {
            conditional.Type = whenFalse.Type;
            conditional.WhenTrue = Convert(whenTrue, whenFalse.Type, syntax.Span);
        }
        else if (whenTrue.Type.IsNull || whenFalse.Type.IsNull)
        {
            conditional.Type = _types.Nullable(whenTrue.Type.IsNull ? whenFalse.Type : whenTrue.Type);
            conditional.WhenTrue = Convert(whenTrue, conditional.Type, syntax.Span);
            conditional.WhenFalse = Convert(whenFalse, conditional.Type, syntax.Span);
        }
        else if (SharedBase(whenTrue.Type, whenFalse.Type) is { } shared)
        {
            // Two classes with a base of their own in common (`c ? new Dog() : new Cat()`): that base
            conditional.Type = shared;
            conditional.WhenTrue = Convert(whenTrue, shared, syntax.Span);
            conditional.WhenFalse = Convert(whenFalse, shared, syntax.Span);
        }
        else
        {
            // Two kinds that do not convert (`c ? "Ada" : 7`, two object types): their union, as an array of them
            // makes. A union, `any` or `object` wanted of the whole takes it, each branch its own way; anywhere else it
            // is narrowed with `is` first. The branches as written are kept for that
            _unionBranches[conditional] = (whenTrue, whenFalse);
            conditional.Type = _types.Union([whenTrue.Type, whenFalse.Type]);
            conditional.WhenTrue = Convert(whenTrue, conditional.Type, syntax.Span);
            conditional.WhenFalse = Convert(whenFalse, conditional.Type, syntax.Span);
        }

        return conditional;
    }

    private static bool IsClass(ASLType type) => type is AggregateType { Definition.AggregateKind: AggregateKind.Class };

    // The nearest class both are, below the root: null when they share none of their own
    private static ASLType? SharedBase(ASLType one, ASLType other)
    {
        if (!IsClass(one) || !IsClass(other))
        {
            return null;
        }

        var above = new HashSet<TypeSymbol>();
        for (TypeSymbol? at = ((AggregateType)one).Definition; at is not null && !at.IsBuiltIn; at = at.BaseSymbol)
        {
            above.Add(at);
        }

        for (ASLType? at = other; at is AggregateType { Definition: { IsBuiltIn: false } definition } aggregate; at = definition.BaseType)
        {
            if (above.Contains(definition))
            {
                return aggregate.TypeArguments.Count == 0 ? aggregate : null;
            }
        }

        return null;
    }

    private BoundExpression BindCast(CastExpression syntax)
    {
        ASLType target = ResolveTypeSyntax(syntax.Type);
        BoundExpression operand = BindExpression(syntax.Operand);
        return ConvertExplicit(operand, target, syntax.Span);
    }

    private BoundExpression BindTypeof(TypeofExpression syntax)
        => new BoundTypeof
        {
            Referenced = ResolveTypeSyntax(syntax.Type),
            Type = _compilation.BuiltInTypes.TryGetValue(Builtins.TypeHandleName, out TypeSymbol? handle)
                ? _types.Aggregate(handle)
                : _types.Error,
            Span = syntax.Span,
        };

    private BoundExpression BindTypeTest(TypeTestExpression syntax)
    {
        var test = new BoundTypeTest
        {
            Operand = BindExpression(syntax.Operand),
            TargetType = ResolveTypeSyntax(syntax.Type),
            Type = _types.Bool,
            Span = syntax.Span,
        };

        // The variable is in scope from here to the end of the enclosing block, and always holds
        // something: the value when the test passed, its type's zero when it did not
        if (syntax.Designation is { } name && !test.TargetType.IsError)
        {
            LocalSymbol local = DeclareLocal(name, test.TargetType, syntax.DesignationSpan);
            local.IsAssigned = true;
            test.Declared = local;
        }

        return test;
    }

    private BoundExpression BindTypeCast(TypeCastExpression syntax)
    {
        BoundExpression operand = BindExpression(syntax.Operand);
        ASLType target = ResolveTypeSyntax(syntax.Type);

        if (!target.IsError && target.IsValueType)
        {
            Report(
                DiagId.CannotConvert,
                syntax.Span,
                $"'as' yields null when the test fails, so it needs a reference type, not '{target}'")
                .Add(new Note(default, $"use a cast, or '{target}?'"));
            return MakeError(syntax.Span);
        }

        return new BoundTypeCast
        {
            Operand = operand,
            TargetType = target,
            Type = target,
            Span = syntax.Span,
        };
    }

    private BoundExpression BindElementAccess(ElementAccessExpression syntax)
    {
        BoundExpression target = BindExpression(syntax.Target);
        if (target.IsError)
        {
            return MakeError(syntax.Span);
        }

        var indices = syntax.Indices.Select(BindExpression).ToList();

        if (target.Type is RecordType record && indices.Count == 1)
        {
            return RecordItem(target, record, indices[0], ReferenceEquals(_place, syntax), syntax.Span);
        }

        if (ReferenceEquals(target.Type, _types.Any) || ShapeOf(target.Type) is not null)
        {
            return new BoundDynamicIndex
            {
                Target = target,
                Index = AnyArray(indices, syntax.Span),
                Type = _types.Any,
                Category = ValueCategory.Variable,
                Span = syntax.Span,
            };
        }

        // A tuple read at a number written: that item, of its own type
        if (target.Type is ArrayType { Items: { } items } tuple && indices is [BoundLiteral { Type.Kind: TypeKind.Int } at])
        {
            if (at.IntValue < 0 || at.IntValue >= items.Count)
            {
                Report(DiagId.CannotConvert, at.Span, $"a '{tuple}' has no item {at.IntValue}");
                return MakeError(syntax.Span);
            }

            var item = new BoundElementAccess
            {
                Target = target, Indices = [at], Type = tuple.Element, Category = ValueCategory.Variable, Span = syntax.Span,
            };
            return ReferenceEquals(items[(int)at.IntValue], tuple.Element) ? item : ConvertExplicit(item, items[(int)at.IntValue], syntax.Span);
        }

        if (target.Type is ArrayType array)
        {
            return new BoundElementAccess
            {
                Target = target,
                Indices = [.. indices.Select(i => Convert(i, _types.Int, syntax.Span))],
                Type = array.Element,
                Category = ValueCategory.Variable,
                Span = syntax.Span,
            };
        }

        // A string indexes to a character. Read-only, because a string does not change — so this is a
        // value and not a place, and `s[0] = 'x'` is rejected by the same rule that rejects assigning
        // to any other result.
        if (target.Type.Kind == TypeKind.String && indices.Count == 1)
        {
            return new BoundStringIndex
            {
                Target = target,
                Index = Convert(indices[0], _types.Int, syntax.Span),
                Type = _types.Char,
                Span = syntax.Span,
            };
        }

        if (FindIndexer(target.Type, indices) is { } indexer)
        {
            CheckAccessible(indexer, syntax.Span);

            // The set side is a separate operator with one more parameter — the value. A `private
            // set` with a `public get` is the common shape, so an inaccessible setter makes the
            // expression read-only rather than an error: the error then comes from assigning to
            // something read-only, which says the right thing.
            MethodSymbol? setter = FindIndexerSetter(target.Type, indexer);
            if (setter is not null && !IsAccessible(setter))
            {
                setter = null;
            }

            return new BoundElementAccess
            {
                Target = target,
                Indices = indices,
                Indexer = indexer,
                IndexerSet = setter,

                // Through the type it was declared on: `List<int>`'s indexer returns an int, and the
                // `T` it was written with means nothing until the argument is put in.
                Type = Substituted(indexer.ReturnType, OwnerOfMember(indexer, target.Type)),

                // Assignable only when there IS a setter. Calling it a variable regardless would let
                // `g[2] = 9` compile and then store nothing at all.
                Category = setter is not null ? ValueCategory.Variable : ValueCategory.ReadOnly,
                Span = syntax.Span,
            };
        }

        Report(DiagId.NotIndexable, syntax.Span, $"'{target.Type}' cannot be indexed")
            .Add(new Note(default, "an array can, and so can a type declaring 'operator []'"));
        return MakeError(syntax.Span);
    }

    // A type's indexer for these indices: of several (`self[index: int]` and `self[name: string]`), the one whose
    // parameters are the indices' own types, else the first they convert to, else the first of their number (converting
    // the indices then says why they do not fit)
    private MethodSymbol? FindIndexer(ASLType? type, List<BoundExpression> indices)
    {
        if (type is not AggregateType aggregate) return null;
        MethodSymbol? fitting = null, counted = null;
        foreach (Symbol member in aggregate.Definition.Members)
        {
            if (member is not MethodSymbol { Kind: SymbolKind.Operator, IsCompoundOperator: false } candidate
                || candidate.Operator != TokenKind.LeftBracket || candidate.Parameters.Count != indices.Count)
            {
                continue;
            }

            counted ??= candidate;
            bool exact = true, fits = true;
            for (int i = 0; i < indices.Count; i++)
            {
                ASLType wanted = Substituted(candidate.Parameters[i].Type, type);
                exact &= ReferenceEquals(indices[i].Type, wanted) || indices[i].Type.Equals(wanted);
                fits &= FitsImplicitly(indices[i], wanted);
            }

            if (exact) return candidate;
            if (fits) fitting ??= candidate;
        }

        return fitting ?? counted;
    }

    // The setter beside an indexer: its parameters the indexer's, then the value (none when only another indexer sets)
    private static MethodSymbol? FindIndexerSetter(ASLType? type, MethodSymbol indexer)
    {
        if (type is not AggregateType aggregate) return null;
        foreach (Symbol member in aggregate.Definition.Members)
        {
            if (member is not MethodSymbol { IsIndexerSet: true } candidate || candidate.Parameters.Count != indexer.Parameters.Count + 1)
            {
                continue;
            }

            bool same = true;
            for (int i = 0; i < indexer.Parameters.Count; i++)
                same &= candidate.Parameters[i].Type.Equals(indexer.Parameters[i].Type);
            if (same) return candidate;
        }

        return null;
    }

    private static void NoteWrite(BoundExpression target)
    {
        if (target is BoundLocal local)
        {
            local.Local.WriteCount++;
        }
    }
}
