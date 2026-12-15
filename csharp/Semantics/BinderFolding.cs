#nullable enable
namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Runtime;

/// <summary>Constant folding, on the bound tree rather than on the bytecode.</summary>
/// <remarks>
/// <para>
/// Here because the binder is where the types are already settled — a fold has to know whether
/// <c>+</c> is on ints or on doubles — and because everything below this point then sees less: fewer
/// instructions to lower, to verify and to dispatch. Dispatch is why it matters more in an
/// interpreter than in a compiler that emits machine code: two folded instructions are two the
/// interpreter never decodes.
/// </para>
/// <para>
/// Nothing that could <em>run</em> is folded. A user-defined operator is a call, and calling it at
/// compile time would be running the program; boxing makes an object; integer division by zero throws
/// at run time, and folding it would turn a fault into a wrong answer.
/// </para>
/// </remarks>
public sealed partial class Binder
{
    private static BoundLiteral? AsConstant(BoundExpression? expression) => expression as BoundLiteral;

    private static BoundExpression Fold(BoundUnary unary)
    {
        if (AsConstant(unary.Operand) is not { IsNull: false } operand || unary.Method is not null)
        {
            return unary;
        }

        var folded = new BoundLiteral { Type = unary.Type, Span = unary.Span };

        switch (unary.Operator)
        {
            case TokenKind.Minus:
                if (unary.Type.IsFloatingPoint)
                {
                    folded.RealValue = -operand.RealValue;
                }
                else
                {
                    folded.IntValue = -operand.IntValue;
                }

                return folded;

            case TokenKind.Plus:
                return operand;

            case TokenKind.Tilde:
                if (unary.Type.IsFloatingPoint)
                {
                    return unary;
                }

                folded.IntValue = ~operand.IntValue;
                return folded;

            case TokenKind.Bang:
                if (unary.Type.Kind != TypeKind.Bool)
                {
                    return unary;
                }

                folded.BoolValue = !operand.BoolValue;
                return folded;

            default:
                // `++` and `--` write to something, so there is nothing to fold.
                return unary;
        }
    }

    private static BoundExpression Fold(BoundBinary binary)
    {
        if (AsConstant(binary.Left) is not { } left
            || AsConstant(binary.Right) is not { } right
            || binary.Method is not null)
        {
            return binary;
        }

        var folded = new BoundLiteral { Type = binary.Type, Span = binary.Span };

        if (binary.Type.Kind == TypeKind.String)
        {
            if (left.Type.Kind != TypeKind.String || right.Type.Kind != TypeKind.String)
            {
                return binary;
            }

            folded.TextValue = left.TextValue + right.TextValue;
            return folded;
        }

        if (left.IsNull || right.IsNull)
        {
            return binary;
        }

        bool comparison = binary.Type.Kind == TypeKind.Bool;
        ASLType operandType = binary.Left.Type;

        if (operandType.IsFloatingPoint)
        {
            return FoldReal(binary, left.RealValue, right.RealValue, folded, comparison);
        }

        if (!operandType.IsIntegral && operandType.Kind != TypeKind.Bool)
        {
            return binary;
        }

        long a = left.Type.Kind == TypeKind.Bool ? (left.BoolValue ? 1 : 0) : left.IntValue;
        long b = right.Type.Kind == TypeKind.Bool ? (right.BoolValue ? 1 : 0) : right.IntValue;
        return FoldIntegral(binary, a, b, folded, comparison);
    }

    private static BoundExpression FoldReal(
        BoundBinary binary, double a, double b, BoundLiteral folded, bool comparison)
    {
        switch (binary.Operator)
        {
            case TokenKind.Plus: folded.RealValue = a + b; break;
            case TokenKind.Minus: folded.RealValue = a - b; break;
            case TokenKind.Star: folded.RealValue = a * b; break;

            // Division by zero on a float is an infinity, which is a value — so it folds. On an
            // integer it throws, and folding that would hide it.
            case TokenKind.Slash: folded.RealValue = a / b; break;

            case TokenKind.EqualEqual: folded.BoolValue = a == b; break;
            case TokenKind.BangEqual: folded.BoolValue = a != b; break;
            case TokenKind.Less: folded.BoolValue = a < b; break;
            case TokenKind.LessEqual: folded.BoolValue = a <= b; break;
            case TokenKind.Greater: folded.BoolValue = a > b; break;
            case TokenKind.GreaterEqual: folded.BoolValue = a >= b; break;
            default: return binary;
        }

        // Narrowed to what a float can hold, or the folded value would be more precise than the same
        // expression computed at run time — and a program would give two answers for one line.
        if (!comparison && binary.Type.Kind == TypeKind.Float)
        {
            folded.RealValue = (float)folded.RealValue;
        }

        return folded;
    }

    private static BoundExpression FoldIntegral(
        BoundBinary binary, long a, long b, BoundLiteral folded, bool comparison)
    {
        switch (binary.Operator)
        {
            case TokenKind.Plus: folded.IntValue = unchecked(a + b); break;
            case TokenKind.Minus: folded.IntValue = unchecked(a - b); break;
            case TokenKind.Star: folded.IntValue = unchecked(a * b); break;

            case TokenKind.Slash:
            case TokenKind.Percent:
                if (b == 0)
                {
                    // Throws when it runs; folding would hide that behind a wrong answer.
                    return binary;
                }

                folded.IntValue = binary.Operator == TokenKind.Slash ? a / b : a % b;
                break;

            case TokenKind.Ampersand: folded.IntValue = a & b; break;
            case TokenKind.Pipe: folded.IntValue = a | b; break;
            case TokenKind.Caret: folded.IntValue = a ^ b; break;
            // A shift counts: an int's by the low 5 bits of the count, a long's by the low 6
            case TokenKind.LessLess:
                folded.IntValue = binary.Type.Kind == TypeKind.Long ? a << (int)b : (int)a << (int)b;
                break;

            // The parser spells `>>` with the compound token; there is no `>>` to name.
            case TokenKind.GreaterGreaterEqual:
                folded.IntValue = binary.Type.Kind == TypeKind.Long ? a >> (int)b : (int)a >> (int)b;
                break;

            case TokenKind.GreaterGreaterGreater:
                folded.IntValue = binary.Type.Kind == TypeKind.Long ? (long)((ulong)a >> (int)b) : (int)a >>> (int)b;
                break;

            case TokenKind.EqualEqual: folded.BoolValue = a == b; break;
            case TokenKind.BangEqual: folded.BoolValue = a != b; break;
            case TokenKind.Less: folded.BoolValue = a < b; break;
            case TokenKind.LessEqual: folded.BoolValue = a <= b; break;
            case TokenKind.Greater: folded.BoolValue = a > b; break;
            case TokenKind.GreaterEqual: folded.BoolValue = a >= b; break;
            default: return binary;
        }

        // Narrowed to the result type, so folded `byte` arithmetic matches what the machine does.
        if (!comparison)
        {
            folded.IntValue = binary.Type.Kind switch
            {
                TypeKind.Byte => (byte)folded.IntValue,
                TypeKind.Int => unchecked((int)folded.IntValue),
                _ => folded.IntValue,
            };
        }

        return folded;
    }

    private static BoundExpression Fold(BoundConversion conversion)
    {
        if (AsConstant(conversion.Operand) is not { IsNull: false } operand
            || conversion.Method is not null
            || conversion.IsBoxing
            || conversion.IsUnboxing)
        {
            return conversion;
        }

        ASLType to = conversion.Type;
        if (to.Kind is TypeKind.String or TypeKind.Any or TypeKind.Bool)
        {
            return conversion;
        }

        double source = operand.Type.IsFloatingPoint ? operand.RealValue : operand.IntValue;
        long integer = operand.Type.IsFloatingPoint ? IntegerConversion.FromReal(operand.RealValue) : operand.IntValue;
        var folded = new BoundLiteral { Type = to, Span = conversion.Span };

        switch (to.Kind)
        {
            case TypeKind.Float: folded.RealValue = (float)source; return folded;
            case TypeKind.Double: folded.RealValue = source; return folded;
            case TypeKind.Byte: folded.IntValue = unchecked((byte)integer); return folded;
            case TypeKind.Char: folded.IntValue = operand.Type.IsFloatingPoint ? (ushort)integer : (int)integer; return folded;
            case TypeKind.Int: folded.IntValue = unchecked((int)integer); return folded;
            case TypeKind.Long: folded.IntValue = integer; return folded;
            default: return conversion;
        }
    }
}
