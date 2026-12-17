#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Lexing;
using ASL.Semantics;
using ASL.Syntax;

// Struct arguments. One is passed by where it is and copied by whoever keeps it, so it has to be copied here when an
// argument after it may change it first: `move(body.pos, body.step())` moves from where the body was.
public sealed partial class BytecodeGenerator
{
    // Whether a method changes nothing but its own locals and what it makes; null while that is being found out
    private readonly Dictionary<MethodSymbol, bool?> _changesNothing = [];

    private BytecodeOperand GenerateArgument(BoundExpression value, IEnumerable<BoundExpression> later)
        => TypeOf(value.Type).Kind == BytecodeTypeKind.Struct && RootOf(value, out bool isOwn) is var root && (root is not null || !isOwn)
            && later.Any(one => isOwn ? Changes(one, root!) : MayChange(one))
                ? CopyOf(value) : GenerateExpression(value);

    private void GenerateArguments(IReadOnlyList<BoundArgument> arguments, List<BytecodeOperand> operands)
    {
        for (int i = 0; i < arguments.Count; i++)
        {
            operands.Add(GenerateArgument(arguments[i].Value, arguments.Skip(i + 1).Select(a => a.Value)));
        }
    }

    // The variable a struct is in. isOwn: only this body can change it, by its name; with neither, it is a struct just made
    private Symbol? RootOf(BoundExpression value, out bool isOwn)
    {
        isOwn = true;
        while (true)
        {
            switch (value)
            {
                case BoundLocal local:
                    isOwn = !_refPlaces.ContainsKey(local.Local);
                    return local.Local;
                case BoundParameter { Parameter: var parameter }:
                    isOwn = parameter.Mode == ParameterMode.Value;
                    return parameter;
                case BoundFieldAccess { Field.IsStatic: false, Target: { } target } when TypeOf(target.Type).Kind == BytecodeTypeKind.Struct:
                    value = target;
                    continue;
                case BoundFieldAccess or BoundElementAccess { Indexer: null } or BoundSelf or BoundConversion { Method: null } or BoundAssignment:
                    isOwn = false;
                    return null;
                default:
                    return null;
            }
        }
    }

    // Whether an expression changes a variable of this body: assigns it or something in it, passes it by reference, or
    // calls a method on it
    private bool Changes(BoundNode? node, Symbol variable)
    {
        bool Names(BoundExpression? place) => place is not null && ReferenceEquals(RootOf(place, out _), variable);
        bool here = node switch
        {
            BoundAssignment assignment => Names(assignment.Target),
            BoundUnary { Operator: TokenKind.PlusPlus or TokenKind.MinusMinus } step => Names(step.Operand),
            BoundCall call => Names(call.Target) || call.Arguments.Any(a => a.Mode is ParameterMode.Ref or ParameterMode.Out && Names(a.Value)),
            BoundPropertyAccess property => Names(property.Target),
            BoundElementAccess { Indexer: not null } element => Names(element.Target),
            _ => false,
        };
        return here || node is not null and not BoundAnonymousMethod && Compilation.StaticChildren(node).Any(child => Changes(child, variable));
    }

    // Whether an expression may change something others can see
    private bool MayChange(BoundNode? node) => !ChangesOnly(node, null);

    // Whether everything a node does is read, work out, and change a body's own variables (none, when own is null)
    private bool ChangesOnly(BoundNode? node, MethodSymbol? body)
    {
        bool IsOwn(BoundExpression place) => body is not null && (RootOf(place, out bool isOwn) is not null && isOwn
            || body.Kind == SymbolKind.Constructor && place is BoundFieldAccess { Field.IsStatic: false, Target: BoundSelf });
        switch (node)
        {
            case null or BoundAnonymousMethod or BoundMethodReference or BoundDelegateCreation { Receiver: null }:
                return true;
            case BoundAssignment { CompoundMethod: null } assignment:
                return IsOwn(assignment.Target) && ChangesOnly(assignment.Value, body);
            case BoundUnary { Operator: TokenKind.PlusPlus or TokenKind.MinusMinus } step:
                return IsOwn(step.Operand) && step.Method is null;
            case BoundCall call:
                return call.Arguments.All(a => a.Mode is ParameterMode.Value or ParameterMode.In) && ChangesNothing(call.Method) && Parts();
            case BoundObjectCreation creation:
                return (creation.Constructor is null || ChangesNothing(creation.Constructor))
                    && (creation.Type is not AggregateType made || _compilation.FieldInitializerFor(made.Definition) is null) && Parts();
            case BoundBinary binary: return (binary.Method is null || ChangesNothing(binary.Method)) && Parts();
            case BoundUnary unary: return (unary.Method is null || ChangesNothing(unary.Method)) && Parts();
            case BoundConversion conversion: return (conversion.Method is null || ChangesNothing(conversion.Method)) && Parts();
            case BoundElementAccess { Indexer: { } indexer }: return ChangesNothing(indexer) && Parts();
            case BoundPropertyAccess { Getter: { } getter }: return ChangesNothing(getter) && Parts();

            case BoundLiteral or BoundLocal or BoundParameter or BoundSelf or BoundFieldAccess or BoundEnumMemberAccess or BoundElementAccess
                or BoundArrayLength or BoundStringLength or BoundStringIndex or BoundConditional or BoundArrayCreation or BoundTypeExpression
                or BoundTypeof or BoundTypeTest or BoundTypeCast or BoundDefaultValue or BoundConditionalReceiver or BoundConditionalAccess
                or BoundBlock or BoundLocalDeclaration or BoundExpressionStatement or BoundIf or BoundWhile or BoundDoWhile or BoundFor
                or BoundSwitch or BoundReturn or BoundBreak or BoundContinue or BoundNoOp:
                return Parts();
            default:
                return false;
        }

        bool Parts() => Compilation.StaticChildren(node).All(child => ChangesOnly(child, body));
    }

    private bool ChangesNothing(MethodSymbol method)
    {
        if (_changesNothing.TryGetValue(method, out bool? known)) return known == true;
        const Modifier elsewhere = Modifier.Abstract | Modifier.Virtual | Modifier.Override | Modifier.Async;
        if ((method.Modifiers & elsewhere) != 0 || method.Container is TypeSymbol { AggregateKind: AggregateKind.Interface }) return false;
        if ((method.Modifiers & Modifier.Extern) != 0) return ASL.Forge.ForgeLibrary.IsNativeMath(method);

        // While it is being looked at (it calls itself): not known to change nothing
        _changesNothing[method] = null;
        bool answer = _compilation.BodyOf(method) is { } body && ChangesOnly(body, method);
        _changesNothing[method] = answer;
        return answer;
    }
}
