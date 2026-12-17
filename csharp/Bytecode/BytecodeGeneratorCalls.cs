#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Lexing;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Calls, operators, conversions and closures.</summary>
public sealed partial class BytecodeGenerator
{
    /// <summary>Which instruction a binary operator becomes.</summary>
    private static Op ArithmeticOp(TokenKind token) => token switch
    {
        TokenKind.Plus => Op.Add,
        TokenKind.Minus => Op.Sub,
        TokenKind.Star => Op.Mul,
        TokenKind.Slash => Op.Div,
        TokenKind.Percent => Op.Rem,
        TokenKind.Ampersand => Op.And,
        TokenKind.Pipe => Op.Or,
        TokenKind.Caret => Op.Xor,
        TokenKind.LessLess => Op.Shl,

        // The lexer has no `>>` token, so the parser spells a right shift with the compound one.
        TokenKind.GreaterGreaterEqual => Op.Shr,
        TokenKind.GreaterGreaterGreater => Op.Ushr,

        TokenKind.EqualEqual => Op.CmpEq,
        TokenKind.BangEqual => Op.CmpNe,
        TokenKind.Less => Op.CmpLt,
        TokenKind.LessEqual => Op.CmpLe,
        TokenKind.Greater => Op.CmpGt,
        TokenKind.GreaterEqual => Op.CmpGe,
        _ => Op.Unreachable,
    };

    private static bool IsComparisonOp(Op op)
        => op is >= Op.CmpEq and <= Op.CmpGe;

    private BytecodeOperand GenerateBinary(BoundBinary binary)
    {
        // `&&` and `||` short-circuit, so they are control flow rather than an instruction. Lowering
        // them as one would evaluate the right side always, which is a different program.
        if (binary.Operator is TokenKind.AmpersandAmpersand or TokenKind.PipePipe)
        {
            return GenerateShortCircuit(binary);
        }

        // `a ?? b` is control flow too: b only when a is null
        if (binary.Operator == TokenKind.QuestionQuestion)
        {
            return GenerateCoalesce(binary);
        }

        BytecodeOperand left = GenerateArgument(binary.Left, [binary.Right]);
        BytecodeOperand right = GenerateExpression(binary.Right);

        // `"hp: " + n` is text, not arithmetic. Each side becomes text first — which is where an int
        // turns into "5" and an object gets its own text asked for — and then the two are joined.
        if (binary.Operator == TokenKind.Plus
            && binary.Type.Kind == TypeKind.String
            && binary.Method is null)
        {
            if (!_builder.Live)
            {
                return default;
            }

            BytecodeOperand leftText = AsText(left, binary.Left.Type);
            BytecodeOperand rightText = AsText(right, binary.Right.Type);
            return _builder.Emit(Op.StringConcat, BytecodeType.Pointer, leftText, rightText);
        }

        if (binary.Method is { } method)
        {
            ASLType owner = binary.Left.Type is AggregateType a && a.Definition == method.Container
                ? binary.Left.Type : binary.Right.Type;
            return _builder.EmitCall(
                Op.Call, TypeOf(binary.Type), Instantiated(method, owner, []), left, right);
        }

        // Two structs of one type with no `==` of their own: equal as their `equals` says (their own, or field by field)
        if (binary.Operator is TokenKind.EqualEqual or TokenKind.BangEqual
            && AsStruct(Concrete(binary.Left.Type)) is { } structType
            && Concrete(binary.Right.Type).Equals(structType))
        {
            BytecodeOperand equal = ValuesEqual(left, right, structType);
            return binary.Operator == TokenKind.EqualEqual ? equal : _builder.Emit(Op.Not, BytecodeType.Bool, equal);
        }

        Op op = ArithmeticOp(binary.Operator);
        if (op == Op.Unreachable)
        {
            return default;
        }

        // Strings compare by content. They are objects, so a pointer comparison would ask whether two
        // strings are the same object — which is almost never what equality means, and is false for
        // two separately built empty strings.
        if (op is Op.CmpEq or Op.CmpNe
            && Concrete(binary.Left.Type).Kind == TypeKind.String
            && Concrete(binary.Right.Type).Kind == TypeKind.String)
        {
            return _builder.Emit(
                op == Op.CmpEq ? Op.StrEq : Op.StrNe, BytecodeType.Bool, left, right);
        }

        // Functions compare as C#'s delegates do: the same method on the same object is one function, though
        // `hud.onHp` made twice is two values
        if (op is Op.CmpEq or Op.CmpNe && IsFunction(binary.Left.Type) && IsFunction(binary.Right.Type))
        {
            return _builder.Emit(
                op == Op.CmpEq ? Op.DelegateEq : Op.DelegateNe, BytecodeType.Bool, left, right);
        }

        // A comparison names the type of its OPERANDS, not of its result: the result is always a
        // bool, and saying so on the instruction would lose which comparison it is.
        if (IsComparisonOp(op))
        {
            if (!_builder.Live)
            {
                return default;
            }

            var instruction = new BytecodeInstruction
            {
                Op = op,
                Type = TypeOf(binary.Left.Type),
                Span = _builder.CurrentSpan,
                Unwind = _builder.CurrentUnwind,
                Result = _builder.Function!.NextRegister(),
            };

            instruction.Operands.Add(left);
            instruction.Operands.Add(right);
            _builder.Block!.Instructions.Add(instruction);
            return BytecodeOperand.Register(instruction.Result);
        }

        return _builder.Emit(op, TypeOf(binary.Type), left, right);
    }

    // A function's type (`(e: T) => void`, `Action<T>`, a delegate declared by name), a nullable one too
    private bool IsFunction(ASLType type)
        => Concrete(type) is AggregateType { Definition.AggregateKind: AggregateKind.Delegate }
            or NullableType { Element: AggregateType { Definition.AggregateKind: AggregateKind.Delegate } };

    // a ?? b: a evaluated once; when it is not null, it (a nullable value's value, unwrapped), else b
    private BytecodeOperand GenerateCoalesce(BoundBinary binary)
    {
        BytecodeType type = TypeOf(binary.Type);
        BytecodeOperand slot = _builder.EmitAlloca(type);
        BytecodeOperand left = GenerateExpression(binary.Left);
        if (!_builder.Live)
        {
            return default;
        }

        BytecodeOperand nothing = _builder.Emit(Op.ConstNull, BytecodeType.Pointer);
        var test = new BytecodeInstruction
        {
            Op = Op.CmpEq,
            Type = BytecodeType.Pointer,
            Span = _builder.CurrentSpan,
            Result = _builder.Function!.NextRegister(),
        };
        test.Operands.Add(left);
        test.Operands.Add(nothing);
        _builder.Block!.Instructions.Add(test);

        BytecodeBlock hasValue = _builder.NewBlock("coalesce.value");
        BytecodeBlock otherwise = _builder.NewBlock("coalesce.else");
        BytecodeBlock end = _builder.NewBlock("coalesce.end");
        _builder.EmitBranchIf(BytecodeOperand.Register(test.Result), otherwise, hasValue);

        _builder.Block = hasValue;
        BytecodeOperand value = Concrete(binary.Left.Type) is NullableType { Element: { IsValueType: true } element }
            && !Layout.TracesAsReference(Concrete(binary.Type))
            ? _builder.EmitSymbol(Op.Unbox, BytecodeType.Of(Concrete(element)), (Concrete(element) as AggregateType)?.Definition, left)
            : left;
        _builder.StoreTo(Place.OfSlot(slot), value, binary.Type);
        _builder.EmitBranch(end);

        _builder.Block = otherwise;
        _builder.StoreTo(Place.OfSlot(slot), GenerateExpression(binary.Right), binary.Type);
        _builder.EmitBranch(end);

        _builder.Block = end;
        return _builder.LoadFrom(Place.OfSlot(slot), binary.Type);
    }

    private BytecodeOperand GenerateShortCircuit(BoundBinary binary)
    {
        bool isAnd = binary.Operator == TokenKind.AmpersandAmpersand;

        BytecodeOperand slot = _builder.EmitAlloca(BytecodeType.Bool);
        BytecodeOperand left = GenerateExpression(binary.Left);
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, left, slot);

        BytecodeBlock rightBlock = _builder.NewBlock(isAnd ? "and.rhs" : "or.rhs");
        BytecodeBlock endBlock = _builder.NewBlock(isAnd ? "and.end" : "or.end");

        // `a && b` evaluates b only when a is true; `a || b` only when a is false.
        _builder.EmitBranchIf(left, isAnd ? rightBlock : endBlock, isAnd ? endBlock : rightBlock);

        _builder.Block = rightBlock;
        BytecodeOperand right = GenerateExpression(binary.Right);
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, right, slot);
        _builder.EmitBranch(endBlock);

        _builder.Block = endBlock;
        return _builder.Emit(Op.Load, BytecodeType.Bool, slot);
    }

    /// <summary>One operand of a concatenation, as text.</summary>
    /// <remarks>
    /// The declared type travels with the instruction because an enum generates its backing integer,
    /// so the bytecode type alone cannot tell one from an <c>int</c> — and printing <c>1</c> where the
    /// source said a member's name loses the whole point of naming the values.
    /// </remarks>
    private BytecodeOperand AsText(BytecodeOperand value, ASLType type)
    {
        if (type.Kind == TypeKind.String)
        {
            return value;
        }

        var instruction = new BytecodeInstruction
        {
            Op = Op.StringOf,
            Type = TypeOf(type),
            DeclaredType = Concrete(type),
            Span = _builder.CurrentSpan,
            Unwind = _builder.CurrentUnwind,
            Result = _builder.Function!.NextRegister(),
        };

        instruction.Operands.Add(value);
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    // A place no `ref` can name: an element of an int[], a byte[], a float[] or a bool[], which is packed, and a struct
    // in a static declared a type parameter, which holds a pointer to it
    private bool HasNoAddress(Place place, ASLType type) => place.Kind switch
    {
        PlaceKind.Element => TypeOf(type).Kind is BytecodeTypeKind.I1 or BytecodeTypeKind.I8 or BytecodeTypeKind.I32 or BytecodeTypeKind.F32,
        PlaceKind.Static => place.Field!.Type is TypeParameterType && TypeOf(type).Kind == BytecodeTypeKind.Struct,
        _ => false,
    };

    // What an `in` parameter is given: the variable's address, read and never written; a value that is no variable (a
    // result, a converted value, a default) or an element of a packed array, which has no address, in a local of its own
    private BytecodeOperand InArgument(BoundExpression value)
    {
        if (value.IsStorage && value is BoundLocal or BoundParameter or BoundFieldAccess or BoundElementAccess { Indexer: null })
        {
            Place place = PlaceOf(value);
            if (place.Kind is (PlaceKind.Slot or PlaceKind.Field or PlaceKind.Static or PlaceKind.Element) && !HasNoAddress(place, value.Type))
            {
                return _builder.AddressOf(place);
            }

            if (!place.IsNone)
            {
                BytecodeOperand held = _builder.EmitAlloca(TypeOf(value.Type));
                _builder.StoreTo(Place.OfSlot(held), _builder.LoadFrom(place, value.Type), value.Type);
                return held;
            }
        }

        BytecodeOperand own = _builder.EmitAlloca(TypeOf(value.Type));
        _builder.StoreTo(Place.OfSlot(own), GenerateExpression(value), value.Type);
        return own;
    }

    // A struct's copy, its bytes in a local of its own
    private BytecodeOperand CopyOf(BoundExpression value)
    {
        BytecodeOperand copy = _builder.EmitAlloca(TypeOf(value.Type));
        _builder.StoreTo(Place.OfSlot(copy), GenerateExpression(value), value.Type);
        return _builder.LoadFrom(Place.OfSlot(copy), value.Type);
    }

    private BytecodeOperand GenerateCall(BoundCall call)
    {
        // `changed.invoke(hp)` (C#'s `changed?.Invoke(hp)`): a function's own invoke is calling it, `changed(hp)`
        if (call.Target is not null && call.Method.Container is TypeSymbol { AggregateKind: AggregateKind.Delegate })
        {
            return GenerateDelegateCall(new BoundDelegateCall
            {
                Target = call.Target, Invoke = call.Method, Arguments = call.Arguments, Type = call.Type, Span = call.Span,
            });
        }

        // A struct reached through an interface or the root, in a generic once it is instantiated (`a.equals(b)` with
        // `T extends IEquatable<T>` and T a struct): its own method, called on the value itself. Dispatch would read the
        // value as an object, and the root's answer compares where two structs are kept, never what they hold
        if (call.Target is not null && call.Method is { IsStatic: false } declared
            && Concrete(call.Target.Type) is AggregateType { Definition: { AggregateKind: AggregateKind.Struct } value }
            && !ReferenceEquals(declared.Container, value)
            && value.Members.OfType<MethodSymbol>().FirstOrDefault(m => !m.IsStatic && m.Name == declared.Name
                && m.Parameters.Count == declared.Parameters.Count) is { } own)
        {
            call = new BoundCall
            {
                Target = call.Target,
                Method = own,
                Arguments = call.Arguments,
                MethodTypeArguments = call.MethodTypeArguments,
                StaticOwner = call.StaticOwner,
                Type = call.Type,
                Span = call.Span,
            };
        }

        // A string reached through an interface in a generic once it is instantiated (`a.compareTo(b)` with
        // `T extends IComparable<T>` and T a string): the root's method, as `"a".compareTo(b)` calls. A string is no
        // object with a table of its own, so dispatching the interface's would find nothing to call
        if (call.Target is not null && call.Method is { IsStatic: false, Container: TypeSymbol { AggregateKind: AggregateKind.Interface } } named
            && Concrete(call.Target.Type).Kind == TypeKind.String
            && _compilation.BuiltInTypes.TryGetValue(Builtins.RootName, out TypeSymbol? root)
            && root.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == named.Name && m.Parameters.Count == named.Parameters.Count) is { } rooted)
        {
            call = new BoundCall
            {
                Target = call.Target,
                Method = rooted,
                Arguments = call.Arguments,
                StaticOwner = call.StaticOwner,
                Type = call.Type,
                Span = call.Span,
            };
        }

        if (GenerateRootCallOnValue(call) is { IsNone: false } answered)
        {
            return answered;
        }

        if (TryInline(call, out BytecodeOperand inlined))
        {
            return inlined;
        }

        var operands = new List<BytecodeOperand>();
        if (call.Target is not null)
        {
            // A struct read through an `in` or a `ref final`: its method runs on a copy, as C#'s defensive one, so
            // nothing it does writes what was promised to be only read
            operands.Add(call.Target.IsStruct && call.Target.IsReadOnlyReference && !call.Method.IsStatic
                ? CopyOf(call.Target)
                : GenerateExpression(call.Target));
        }

        // Elements passed by `ref` or `out` that have no address of their own: written back once the call returns
        List<(Place Place, BytecodeOperand Local, ASLType Type)>? writeBacks = null;
        for (int i = 0; i < call.Arguments.Count; i++)
        {
            BoundArgument argument = call.Arguments[i];

            // By value means by value: a struct argument the callee mutates must not be the caller's.
            // A `ref` or `out` passes the address, which is the whole of what the keyword means once
            // the language is behind us.
            if (argument.Mode == ParameterMode.Value)
            {
                operands.Add(GenerateArgument(argument.Value, call.Arguments.Skip(i + 1).Select(a => a.Value)));
                continue;
            }

            if (argument.Mode == ParameterMode.In)
            {
                operands.Add(InArgument(argument.Value));
                continue;
            }

            // What has no address goes through a local of its own, read into it first for a `ref`, and written back
            // after the call
            Place place = PlaceOf(argument.Value);
            if (HasNoAddress(place, argument.Value.Type))
            {
                BytecodeOperand local = _builder.EmitAlloca(TypeOf(argument.Value.Type));
                if (argument.Mode == ParameterMode.Ref)
                {
                    _builder.StoreTo(Place.OfSlot(local), _builder.LoadFrom(place, argument.Value.Type), argument.Value.Type);
                }

                operands.Add(local);
                (writeBacks ??= []).Add((place, local, argument.Value.Type));
                continue;
            }

            operands.Add(_builder.AddressOf(place));
        }

        // `super.M()` is a direct call, always. Virtual dispatch would find the override again —
        // which is the method doing the calling, so it would call itself until the stack ran out.
        // That is the whole of what `super` means: this one, not whatever replaced it.
        bool throughSuper = call.Target is BoundSuper;
        Op op = call.Target is not null && !throughSuper
            ? BytecodeBuilder.DispatchOpFor(call.Method)
            : Op.Call;

        // The instantiation, when the receiver or the method is generic. One function per set of
        // arguments, so two instantiations are two bodies rather than one that has to work for both
        // without knowing either.
        if (op is Op.CallVirt or Op.CallIface) GenericDispatch(call.Method, call.MethodTypeArguments);
        MethodSymbol? callee = Instantiated(
            call.Method, call.Target?.Type ?? call.StaticOwner, call.MethodTypeArguments);

        BytecodeOperand result = _builder.EmitCall(op, TypeOf(call.Type), callee, [.. operands]);
        if (_builder.Block is { Instructions.Count: > 0 } called) called.Instructions[^1].DeclaredType = Concrete(call.Type);
        foreach ((Place place, BytecodeOperand local, ASLType type) in writeBacks ?? [])
        {
            _builder.StoreTo(place, _builder.LoadFrom(Place.OfSlot(local), type), type);
        }

        // A returned struct is a VALUE, so the caller gets its own. Copied into storage of our own
        // straight away and read back from there — the copy is what the expression produced, and
        // anything the callee still holds is no longer reachable through it.
        if (!result.IsNone && TypeOf(call.Type).Kind == BytecodeTypeKind.Struct)
        {
            BytecodeOperand temporary = _builder.EmitAlloca(TypeOf(call.Type));
            _builder.StoreTo(Place.OfSlot(temporary), result, call.Type);
            return _builder.LoadFrom(Place.OfSlot(temporary), call.Type);
        }

        return result;
    }

    /// <summary>
    /// One of the root's four methods, called on a value.
    /// </summary>
    /// <remarks>
    /// The four every type inherits are declared on the root, and the root is a class — so calling one
    /// on a value type would pass the value where an object reference is expected, and reading a small
    /// integer as an address takes the process with it. Answered here instead, because the generator
    /// knows what the value actually is: no boxing and no allocation, which is the same thing a
    /// constrained call does in CIL.
    /// </remarks>
    private BytecodeOperand GenerateRootCallOnValue(BoundCall call)
    {
        if (call.Target is null)
        {
            return default;
        }

        // A `T?` is a box or null: the root answers it as it answers any reference (a box by the value it holds)
        ASLType receiver = Concrete(call.Target.Type);
        if (receiver.IsReferenceType || receiver is NullableType || receiver.IsError)
        {
            return default;
        }

        // A struct's own `equals`, `compareTo`, `toString` are its methods, called as any other (answered here they
        // compared where the two structs are kept, never what they hold)
        if (call.Method.Intrinsic == Intrinsic.None && call.Method.Container is TypeSymbol { AggregateKind: AggregateKind.Struct })
        {
            return default;
        }

        Intrinsic intrinsic = call.Method.Intrinsic;
        if (intrinsic == Intrinsic.None)
        {
            intrinsic = (call.Method.Name, call.Method.Parameters.Count) switch
            {
                ("getHashCode", 0) => Intrinsic.GetHashCode,
                ("toString", 0) => Intrinsic.ToString,
                ("equals", 1) => Intrinsic.Equals,
                ("compareTo", 1) => Intrinsic.CompareTo,
                _ => Intrinsic.None,
            };

            if (intrinsic == Intrinsic.None)
            {
                return default;
            }
        }

        // A struct that declares neither: its fields' equality and hash
        if (AsStruct(receiver) is { } structType && intrinsic is Intrinsic.Equals or Intrinsic.GetHashCode)
        {
            return intrinsic == Intrinsic.GetHashCode
                ? StructHash(GenerateExpression(call.Target), structType)
                : StructEqualsArgument(GenerateExpression(call.Target), call.Arguments[0].Value, structType);
        }

        BytecodeOperand value = GenerateExpression(call.Target);
        BytecodeType valueType = TypeOf(receiver);

        switch (intrinsic)
        {
            case Intrinsic.ToString:
                return AsText(value, receiver);

            // What a value is, known here (read as an object, its bits were followed as an address)
            case Intrinsic.GetType:
                return TypeHandleOf(receiver, call.Type);

            case Intrinsic.GetHashCode:
                // A machine value hashes as itself, widened to the width a hash is kept at.
                return valueType.Kind == BytecodeTypeKind.I32
                    ? value
                    : _builder.Emit(Op.Conv, BytecodeType.Int, value);

            case Intrinsic.Equals when call.Arguments.Count == 1:
                {
                    // In generic code the argument arrives as `any`: compared as the number it was
                    BoundExpression argument = call.Arguments[0].Value;
                    while (argument is BoundConversion { Operand: { } inner } && TypeOf(Concrete(argument.Type)).Kind != valueType.Kind)
                    {
                        argument = inner;
                    }

                    if (TypeOf(Concrete(argument.Type)).Kind != valueType.Kind)
                    {
                        return default;
                    }

                    BytecodeOperand other = GenerateExpression(argument);
                    return Compared(valueType.IsFloat ? Op.CmpEqReal : Op.CmpEq, valueType, value, other);
                }

            // -1, 0 or 1
            case Intrinsic.CompareTo when call.Arguments.Count == 1:
                {
                    // In generic code the argument arrives as `any`: compared as the number it was
                    BoundExpression argument = call.Arguments[0].Value;
                    while (argument is BoundConversion { Operand: { } inner } && TypeOf(Concrete(argument.Type)).Kind != valueType.Kind)
                    {
                        argument = inner;
                    }

                    if (TypeOf(Concrete(argument.Type)).Kind != valueType.Kind)
                    {
                        return default;
                    }

                    BytecodeOperand other = GenerateExpression(argument);

                    BytecodeOperand slot = _builder.EmitAlloca(BytecodeType.Int);
                    BytecodeBlock less = _builder.NewBlock("compare.less");
                    BytecodeBlock notLess = _builder.NewBlock("compare.not-less");
                    BytecodeBlock more = _builder.NewBlock("compare.more");
                    BytecodeBlock same = _builder.NewBlock("compare.same");
                    BytecodeBlock end = _builder.NewBlock("compare.end");
                    _builder.EmitBranchIf(Compared(Op.CmpLt, valueType, value, other), less, notLess);

                    _builder.Block = less;
                    _builder.EmitVoid(Op.Store, BytecodeType.Int, null, _builder.ConstInt(-1, BytecodeType.Int), slot);
                    _builder.EmitBranch(end);

                    _builder.Block = notLess;
                    _builder.EmitBranchIf(Compared(Op.CmpGt, valueType, value, other), more, same);

                    _builder.Block = more;
                    _builder.EmitVoid(Op.Store, BytecodeType.Int, null, _builder.ConstInt(1, BytecodeType.Int), slot);
                    _builder.EmitBranch(end);

                    _builder.Block = same;
                    _builder.EmitVoid(Op.Store, BytecodeType.Int, null, _builder.ConstInt(0, BytecodeType.Int), slot);
                    _builder.EmitBranch(end);

                    _builder.Block = end;
                    return _builder.Emit(Op.Load, BytecodeType.Int, slot);
                }

            default:
                return default;
        }
    }

    // A comparison names its operands' type, not its bool result
    private BytecodeOperand Compared(Op op, BytecodeType type, BytecodeOperand left, BytecodeOperand right)
    {
        var instruction = new BytecodeInstruction
        {
            Op = op,
            Type = type,
            Span = _builder.CurrentSpan,
            Unwind = _builder.CurrentUnwind,
            Result = _builder.Function!.NextRegister(),
        };
        instruction.Operands.Add(left);
        instruction.Operands.Add(right);
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateObjectCreation(BoundObjectCreation creation)
    {
        BytecodeType type = TypeOf(creation.Type);

        // The INSTANTIATED type, so the object records what it actually is — which is what its
        // layout and every later dispatch are read from.
        TypeSymbol? definition =
            InstantiatedType(creation.Type) ?? (creation.Type as AggregateType)?.Definition;
        BytecodeOperand obj = _builder.EmitSymbol(Op.New, type, definition);

        // Every method this type declares is instantiated here, not only the ones called through a
        // value of the derived type. A virtual call names the method the STATIC type declares, and
        // dispatch then looks for that name on the object's real type — the override only answers if
        // it was instantiated at the same arguments, and this is where those arguments are known.
        InstantiateMembers(Concrete(creation.Type));

        // Field initialisers run between the allocation and the constructor, base class first — so a
        // constructor sees the declared values and can overwrite them, which is the order the
        // declaration implies.
        // A base given arguments (`class Promise extends Promise<any>`) is its instantiation, so its
        // initialiser runs with them; the bare generic would leave its `T` fields unknown
        var chain = new List<TypeSymbol>();
        for (TypeSymbol? current = definition; current is not null;
            current = current.BaseType is AggregateType { TypeArguments.Count: > 0 } generic ? InstantiatedType(generic) : current.BaseSymbol)
        {
            chain.Add(current);
            if (current != definition && current.InstantiatedFrom is not null) _module.ConstructedBases.Add(current);
        }

        for (int i = chain.Count - 1; i >= 0; i--)
        {
            TypeSymbol link = chain[i];

            // A generic's initialiser is registered against the DECLARATION, and what is being
            // constructed here is an instantiation of it — a different symbol with the arguments
            // filled in. Asking only the instantiation finds nothing, and every field of every
            // generic then comes back at its default.
            MethodSymbol? init = _compilation.FieldInitializerFor(link)
                ?? (link.InstantiatedFrom is { } generic
                    ? _compilation.FieldInitializerFor(generic)
                    : null);

            if (init is null)
            {
                continue;
            }

            // Instantiated at the receiver's arguments, for the reason the constructor below is: the
            // generic's parameter is a pointer, and the body has to be the one that knows better.
            if (link.TypeArguments.Count > 0)
            {
                init = Instantiated(init, _types.SelfType(link), []);
            }

            _builder.EmitCall(Op.Call, BytecodeType.Void, init, obj);
        }

        if (creation.Constructor is { } constructor)
        {
            var operands = new List<BytecodeOperand> { obj };
            GenerateArguments(creation.Arguments, operands);

            // The INSTANTIATED constructor. Passing a struct into a parameter typed as a type
            // parameter, where the generic's parameter is a pointer, hands a struct's address to
            // something that reads it as an object reference.
            _builder.EmitCall(
                Op.Call,
                BytecodeType.Void,
                Instantiated(constructor, Concrete(creation.Type), []),
                [.. operands]);
        }

        return obj;
    }

    private BytecodeOperand GenerateConversion(BoundConversion conversion)
    {
        BytecodeOperand operand = GenerateExpression(conversion.Operand);
        if (operand.IsNone)
        {
            return operand;
        }

        if (conversion.Method is { } method)
        {
            return _builder.EmitCall(
                Op.Call, TypeOf(conversion.Type), Instantiated(method, null, []), operand);
        }

        BytecodeType from = TypeOf(conversion.Operand.Type);
        BytecodeType to = TypeOf(conversion.Type);

        // A copy either way: the point of the pair is that a character array can be built and mutated
        // and then frozen into a string that nothing can change behind the holder's back.
        if (conversion.IsStringToChars)
        {
            return _builder.Emit(Op.StringToChars, to, operand);
        }

        if (conversion.IsCharsToString)
        {
            return _builder.Emit(Op.CharsToString, to, operand);
        }

        // Decided HERE, not where it was bound. A cast inside a generic is bound while the parameter
        // is still a parameter, so the binder cannot know whether it unboxes — and answering no
        // reinterprets the box's pointer as the value and produces a number with no error at all.
        ASLType castTo = Concrete(conversion.Type);
        ASLType castFrom = Concrete(conversion.Operand.Type);
        if (castTo is AggregateType { Definition.AggregateKind: AggregateKind.Delegate }
            && (castFrom.Kind == TypeKind.Any
                || castFrom is AggregateType { Definition.AggregateKind: AggregateKind.Delegate }
                    && !new Conversions(_types).SameFunctionFrame(castFrom, castTo)))
        {
            BytecodeOperand adapted = _builder.EmitSymbol(Op.DelegateNew, BytecodeType.Pointer, DynamicDelegate(castTo), operand);
            Typed(castTo);
            if (_builder.Block is { Instructions.Count: > 0 } adaptedBlock) adaptedBlock.Instructions[^1].IntConstant = 1;
            return adapted;
        }

        // (an `any` to a `T?` is no unboxing: the `T?` holds the same box, or null)
        bool unboxes = (conversion.IsUnboxing && castTo is not NullableType)
            || (!castTo.IsVoid
                && !Layout.TracesAsReference(castTo)
                && Layout.TracesAsReference(castFrom));

        if (unboxes)
        {
            BytecodeOperand unboxed = _builder.EmitSymbol(
                Op.Unbox, BytecodeType.Of(castTo), (castTo as AggregateType)?.Definition, operand);
            Typed(castTo);

            // A `T?`'s value (`x!`, a cast, a narrowed read): one that holds none is an exception, not the 0 an `any`
            // holding nothing reads as
            if (castFrom is NullableType && _builder.Live && _builder.Block!.Instructions.Count > 0)
            {
                _builder.Block.Instructions[^1].IntConstant = 1;
            }

            return unboxed;
        }

        // The same for the other way: a `T` handed to an `any` inside a generic boxes once `T` is a
        // number, and moving its bits into a reference would make a pointer out of a value
        // (a `T?` is a box already, or null: an `any` holds it as it is, a second box around it would read as a number)
        if ((conversion.IsBoxing && castFrom is not NullableType)
            || (!castFrom.IsVoid && !Layout.TracesAsReference(castFrom) && Layout.TracesAsReference(castTo)))
        {
            BytecodeOperand boxed = _builder.EmitSymbol(
                Op.Box, to, (castFrom as AggregateType)?.Definition, operand);

            // What is boxed, kept on the instruction: a literal `true` is a number by itself
            if (_builder.Live && _builder.Block!.Instructions.Count > 0)
            {
                _builder.Block.Instructions[^1].SecondType = BytecodeType.Of(castFrom);
                _builder.Block.Instructions[^1].DeclaredType = castFrom;
            }

            return boxed;
        }

        if (castFrom.Kind == TypeKind.Any && castTo is { Kind: TypeKind.String } or ArrayType)
        {
            BytecodeOperand checkedValue = _builder.EmitSymbol(Op.Cast, to, null, operand);
            if (_builder.Block is { Instructions.Count: > 0 } checkedBlock) checkedBlock.Instructions[^1].DeclaredType = castTo;
            return checkedValue;
        }

        // An EXPLICIT conversion between reference types is a checked cast, and has to be checked.
        // The bits do not move — but the guarantee does: a downcast of an unrelated object simply
        // carries on with a type it does not have, and the next virtual call on it runs a method
        // belonging to a class it is not an instance of. Null passes through, because casting null is
        // legal and yields null.
        if (conversion.IsExplicit
            && from.IsManagedPointer
            && to.IsManagedPointer
            && castTo is AggregateType target)
        {
            // The instantiation when the cast names one: an object made from a closed generic records
            // that, and comparing it against the bare name would answer true for every other one too.
            // Inside a generic, what `T` is in this instantiation: `(T)x` made for an interface checks as `(IPlugin)x`.
            return _builder.EmitSymbol(
                Op.Cast, to, InstantiatedType(castTo) ?? target.Definition, operand);
        }

        // A reference conversion moves nothing: the bits are the same and only the static type
        // changed, so there is no instruction to emit.
        if (from == to || (from.IsManagedPointer && to.IsManagedPointer))
        {
            return operand;
        }

        if (!_builder.Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction
        {
            Op = Op.Conv,
            Type = to,
            DeclaredType = castTo,
            SecondType = from,
            Span = _builder.CurrentSpan,
            Unwind = _builder.CurrentUnwind,
            Result = _builder.Function!.NextRegister(),
        };

        instruction.Operands.Add(operand);
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateDelegateCreation(BoundDelegateCreation creation)
    {
        // A static method's delegate carries no receiver, so the call it makes has no extra argument
        // to drop.
        BytecodeOperand[] operands = creation.Receiver is null
            ? []
            : [GenerateExpression(creation.Receiver)];

        // A struct's method keeps the struct as it is now, in a box of its own
        if (creation.Receiver is { } held && TypeOf(held.Type) is { Kind: BytecodeTypeKind.Struct, Aggregate: { } boxed })
        {
            operands[0] = _builder.EmitSymbol(Op.Box, BytecodeType.Pointer, boxed, operands[0]);
        }

        MethodSymbol target = creation.Candidates.Count > 0 ? DynamicGroup(creation) : Instantiated(creation.Method, creation.Receiver?.Type, []);
        if (target.IsStatic && (target.Modifiers & Modifier.Extern) != 0 && target.TypeParameters.Count == 0)
        {
            target = ExternValue(target);
        }

        BytecodeOperand made = _builder.EmitSymbol(Op.DelegateNew, BytecodeType.Pointer, target, operands);
        Typed(creation.Type);
        return made;
    }

    // A function that only calls an extern, made the first time the extern is taken as a value: an extern has no body
    // for a delegate to point at, and its call (one native instruction where the runtime has it) is made where it is called
    private MethodSymbol ExternValue(MethodSymbol external)
    {
        if (_externValues.TryGetValue(external, out MethodSymbol? known))
        {
            return known;
        }

        var made = new MethodSymbol(SymbolKind.Method, "$value$" + external.Name)
        {
            Container = external.Container,
            Span = external.Span,
            File = external.File,
            Modifiers = Modifier.Internal | Modifier.Static,
            ReturnType = external.ReturnType,
        };
        made.Parameters = [.. external.Parameters.Select(p => new ParameterSymbol(p.Name, p.Type, p.Ordinal)
        {
            Container = made,
            Mode = p.Mode,
            Span = p.Span,
            File = p.File,
        })];

        var call = new BoundCall
        {
            Method = external,
            Arguments = [.. made.Parameters.Select(p => new BoundArgument(new BoundParameter { Parameter = p, Type = p.Type }, p.Mode))],
            Type = external.ReturnType,
            Span = external.Span,
        };
        BoundStatement[] statements = external.ReturnType.IsVoid
            ? [new BoundExpressionStatement { Expression = call }, new BoundReturn()]
            : [new BoundReturn { Value = call }];
        _externValues[external] = made;
        _externValueBodies[made] = new BoundBlock { Statements = statements };
        return made;
    }

    // The delegate type a delegate is made as, kept on it: what `handler is Handler` tests
    private void Typed(ASLType type)
    {
        if (_builder.Block is { Instructions.Count: > 0 } block)
        {
            ASLType concrete = Concrete(type);
            block.Instructions[^1].DeclaredType = concrete is AggregateType { Definition.AggregateKind: AggregateKind.Delegate }
                && InstantiatedType(concrete) is { } instantiated ? _types.Aggregate(instantiated, []) : concrete;
        }
    }

    /// <summary>
    /// Allocates the closure, copies each captured value into it, and hands back a delegate.
    /// </summary>
    /// <remarks>
    /// By value, not by reference: the copy happens <b>here</b>, once, which is what makes the
    /// captured value the one that was in scope at this point rather than whatever it became later.
    /// </remarks>
    private BytecodeOperand GenerateAnonymousMethod(BoundAnonymousMethod anonymous)
    {
        // In a generic instantiation the closure is the closed one (`Make$0<int>`): its fields as wide as
        // what they hold, its Invoke made for these arguments
        TypeSymbol closureDefinition = anonymous.ClosureType!;
        ASLType closureOpen = _types.SelfType(closureDefinition);
        bool closed = closureDefinition.TypeParameters.Count > 0 && _substitution.Count > 0;
        TypeSymbol closureMade = closed ? InstantiatedType(closureOpen) ?? closureDefinition : closureDefinition;
        var closureType = new BytecodeType(BytecodeTypeKind.Ptr, closureMade);
        BytecodeOperand obj = _builder.EmitSymbol(Op.New, closureType, closureMade);

        if (anonymous.SelfField is { } selfField)
        {
            _builder.EmitVoid(
                Op.FieldStore,
                TypeOf(selfField.Type),
                selfField,
                obj,
                GenerateExpression(new BoundSelf { Type = selfField.Type }));
        }

        foreach (BoundCapture capture in anonymous.Captures)
        {
            BytecodeType fieldType = TypeOf(capture.Field.Type);
            BytecodeOperand value = capture.Captured switch
            {
                LocalSymbol local when _locals.TryGetValue(local, out BytecodeOperand slot) =>
                    _builder.Emit(Op.Load, fieldType, slot),
                ParameterSymbol parameter
                    when _parameterSlots.TryGetValue(parameter, out BytecodeOperand slot) =>
                    _builder.Emit(Op.Load, fieldType, slot),
                _ => default,
            };

            // A closure inside a closure. What it captures belongs to a frame that is not this one —
            // this is the OUTER closure's invoke, and the value it wants is already a field of the
            // receiver. Without this the store is skipped and the field keeps its default, so an
            // inner closure reads nothing for everything it captured, silently and only when nested.
            if (value.IsNone)
            {
                value = HoistedField(capture.Captured, fieldType, wantAddress: false);
            }

            if (!value.IsNone)
            {
                _builder.EmitVoid(Op.FieldStore, fieldType, capture.Field, obj, value);
            }
        }

        MethodSymbol invoke = closed ? Instantiated(anonymous.Invoke, Concrete(closureOpen), []) ?? anonymous.Invoke : anonymous.Invoke;
        BytecodeOperand made = _builder.EmitSymbol(Op.DelegateNew, BytecodeType.Pointer, invoke, obj);
        Typed(anonymous.Type);
        return made;
    }

    private BytecodeOperand GenerateDelegateCall(BoundDelegateCall call)
    {
        var operands = new List<BytecodeOperand> { GenerateExpression(call.Target) };
        GenerateArguments(call.Arguments, operands);

        BytecodeType returnType = TypeOf(call.Type);
        if (returnType.IsVoid)
        {
            _builder.EmitVoid(Op.CallDelegate, returnType, null, [.. operands]);
            return default;
        }

        return _builder.Emit(Op.CallDelegate, returnType, [.. operands]);
    }
}
