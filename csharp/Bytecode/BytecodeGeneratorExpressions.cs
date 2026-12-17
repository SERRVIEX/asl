#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Lexing;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Expressions, and the places they denote.</summary>
public sealed partial class BytecodeGenerator
{
    private BytecodeOperand GenerateExpression(BoundExpression? expression)
    {
        if (expression is null)
        {
            return default;
        }

        Span previous = _builder.SetSpan(expression.Span);
        BytecodeOperand result = Generate(expression);
        _builder.SetSpan(previous);
        return result;
    }

    private BytecodeOperand Generate(BoundExpression expression) => expression switch
    {
        BoundLiteral literal => GenerateLiteral(literal),
        BoundBinary binary => GenerateBinary(binary),
        BoundUnary unary => GenerateUnary(unary),
        BoundAssignment assignment => GenerateAssignment(assignment),
        BoundCall call => GenerateCall(call),
        BoundConversion conversion => GenerateConversion(conversion),
        BoundConditional conditional => GenerateConditional(conditional),
        BoundConditionalAccess conditional => GenerateConditionalAccess(conditional),
        BoundInitializedCreation initialized => GenerateInitializedCreation(initialized),
        BoundSequence sequence => GenerateSequence(sequence),
        BoundSwitchExpression selection => GenerateSwitchExpression(selection),
        BoundConditionalReceiver receiver => _receivers.TryGetValue(receiver, out BytecodeOperand held) ? held : default,
        BoundElementAccess access => GenerateElementAccess(access),
        BoundObjectCreation creation => GenerateObjectCreation(creation),
        BoundArrayCreation creation => GenerateArrayCreation(creation),
        BoundArrayLiteral array => GenerateExpression(array.Natural ?? throw new System.InvalidOperationException("an array literal with no type reached the generator")),
        BoundObjectLiteral written => GenerateExpression(written.Natural ?? throw new System.InvalidOperationException("an object literal with no type reached the generator")),
        BoundDynamicMember member => GenerateDynamic(member, null),
        BoundDynamicIndex index => GenerateDynamicIndex(index, null),
        BoundDynamicBinary binary => GenerateDynamicBinary(binary),
        BoundDynamicMethodCall method => GenerateDynamicOp(Op.DynamicCall, method.Target, method.Arguments, method.Name, method.Span),
        BoundDynamicInvoke invoke => GenerateDynamicOp(Op.DynamicInvoke, invoke.Callee, invoke.Arguments, invoke.Name, invoke.Span),
        BoundObjectSpread spread => _builder.Emit(Op.ObjectSpread, BytecodeType.Pointer, GenerateExpression(spread.Parts)),
        BoundDynamicTruthy truthy => _builder.Emit(Op.DynamicTruthy, BytecodeType.Bool, GenerateExpression(truthy.Value)),
        BoundDefaultValue => GenerateDefault(expression),
        BoundDelegateCreation creation => GenerateDelegateCreation(creation),
        BoundAnonymousMethod anonymous => GenerateAnonymousMethod(anonymous),
        BoundDelegateCall call => GenerateDelegateCall(call),

        // Through the place, so a struct reads as WHERE it is rather than as the first eight bytes of
        // what it holds. A struct's value is its storage.
        // A captured one read in a closure is a field of the closure: loaded as one, not through its
        // address, which is what lets the closure compile like any other method
        BoundLocal local when _capturedFields.ContainsKey(local.Local) && expression.Type is not AggregateType { Definition.AggregateKind: AggregateKind.Struct } =>
            HoistedField(local.Local, TypeOf(expression.Type), wantAddress: false),
        BoundParameter parameter when _capturedFields.ContainsKey(parameter.Parameter) && expression.Type is not AggregateType { Definition.AggregateKind: AggregateKind.Struct } =>
            HoistedField(parameter.Parameter, TypeOf(expression.Type), wantAddress: false),
        BoundLocal => _builder.LoadFrom(PlaceOf(expression), expression.Type),
        BoundParameter => _builder.LoadFrom(PlaceOf(expression), expression.Type),
        BoundPropertyAccess => _builder.LoadFrom(PlaceOf(expression), expression.Type),

        // Parameter 0, always — except inside a closure, where parameter 0 is the closure object and
        // the enclosing instance is one of its fields, and in an `@Inline` method's pasted answer, its receiver.
        BoundSelf when _inlinedSelf.Count > 0 => _inlinedSelf.Peek(),
        BoundSelf => _capturedSelf is { } field
            ? _builder.EmitSymbol(
                Op.FieldLoad, TypeOf(expression.Type), field, BytecodeOperand.Parameter(0))
            : BytecodeOperand.Parameter(0),
        BoundSuper => BytecodeOperand.Parameter(0),

        // A `const` IS its value. The binder worked it out; this writes it where the read was, so a
        // const in a loop is an operand rather than a slot resolved and loaded once per iteration.
        BoundFieldAccess { Field: { IsConstant: true, Constant: { } folded } } =>
            GenerateFolded(folded, expression.Type),

        BoundFieldAccess => _builder.LoadFrom(PlaceOf(expression), expression.Type),

        // An enum member is a constant of the backing type. Nothing about the enum survives here.
        BoundEnumMemberAccess member => _builder.ConstInt(member.Member.Value, TypeOf(expression.Type)),

        BoundAwait await => GenerateAwait(await),

        BoundTypeof node => GenerateTypeof(node),
        BoundTypeTest test => GenerateTypeTest(test),
        BoundTypeCast cast => GenerateTypeCast(cast),

        BoundStringIndex indexed => _builder.Emit(
            Op.StringIndex,
            TypeOf(expression.Type),
            GenerateExpression(indexed.Target),
            GenerateExpression(indexed.Index)),

        BoundStringLength length => _builder.Emit(
            Op.StringLen, BytecodeType.Int, GenerateExpression(length.Target)),

        BoundArrayLength length => _builder.Emit(
            Op.ArrayLen, BytecodeType.Int, GenerateExpression(length.Target)),

        _ => default,
    };

    private BytecodeOperand GenerateLiteral(BoundLiteral literal)
    {
        if (!_builder.Live)
        {
            return default;
        }

        BytecodeType type = TypeOf(literal.Type);
        var instruction = new BytecodeInstruction { Type = type, Span = literal.Span };

        if (literal.IsNull)
        {
            instruction.Op = Op.ConstNull;
        }
        else if (literal.Type.Kind == TypeKind.Bool)
        {
            instruction.Op = Op.ConstBool;
            instruction.IntConstant = literal.BoolValue ? 1 : 0;
        }
        else if (literal.Type.Kind == TypeKind.String)
        {
            instruction.Op = Op.ConstString;
            instruction.TextConstant = literal.TextValue;
        }
        else if (type.IsFloat)
        {
            instruction.Op = Op.ConstFloat;
            instruction.FloatConstant = literal.RealValue;
        }
        else
        {
            instruction.Op = Op.ConstInt;
            instruction.IntConstant = literal.IntValue;
        }

        instruction.Result = _builder.Function!.NextRegister();
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    /// <summary>A folded constant, written as the constant it is.</summary>
    /// <remarks>
    /// The same instructions a literal generates, chosen from what the binder recorded rather than
    /// from a syntax node — and typed as the READ, so a const int assigned to a long widens here
    /// exactly as it would have where it was declared.
    /// </remarks>
    private BytecodeOperand GenerateFolded(BoundLiteral folded, ASLType read)
    {
        if (!_builder.Live)
        {
            return default;
        }

        BytecodeType type = TypeOf(read);
        var instruction = new BytecodeInstruction { Type = type, Span = _builder.CurrentSpan };

        if (folded.IsNull)
        {
            instruction.Op = Op.ConstNull;
        }
        else if (type.Kind == BytecodeTypeKind.I1)
        {
            instruction.Op = Op.ConstBool;
            instruction.IntConstant = folded.BoolValue || folded.IntValue != 0 ? 1 : 0;
        }
        else if (read.Kind == TypeKind.String)
        {
            instruction.Op = Op.ConstString;
            instruction.TextConstant = folded.TextValue;
        }
        else if (type.IsFloat)
        {
            instruction.Op = Op.ConstFloat;
            instruction.FloatConstant = folded.Type.IsFloatingPoint ? folded.RealValue : folded.IntValue;
        }
        else
        {
            instruction.Op = Op.ConstInt;
            instruction.IntConstant = folded.Type.IsFloatingPoint
                ? IntegerConversion.FromReal(folded.RealValue)
                : folded.IntValue;
        }

        instruction.Result = _builder.Function!.NextRegister();
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateDefault(BoundExpression expression)
    {
        BytecodeType type = TypeOf(expression.Type);

        // A struct's value is its storage, and frame storage starts zeroed — so the slot IS the zero,
        // with nothing to write into it.
        if (type.Kind == BytecodeTypeKind.Struct)
        {
            return _builder.EmitAlloca(type);
        }

        if (!_builder.Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction { Type = type, Span = expression.Span };
        if (type.IsManagedPointer)
        {
            instruction.Op = Op.ConstNull;
        }
        else if (type.IsFloat)
        {
            instruction.Op = Op.ConstFloat;
        }
        else
        {
            instruction.Op = Op.ConstInt;
        }

        instruction.Result = _builder.Function!.NextRegister();
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    // A call on an `any` worked out when it runs (DynamicCall, DynamicInvoke): the value, then its arguments as an any[]
    private BytecodeOperand GenerateDynamicOp(Op op, BoundExpression value, BoundExpression arguments, string name, Span span)
    {
        // What a method called on a struct read out of a place (`data.pos.reset()`) changes is changed there
        Action? back = null;
        BytecodeOperand target = op == Op.DynamicCall ? GenerateDynamicPlace(value, out back) : GenerateExpression(value);
        BytecodeOperand result = EmitDynamic(op, name, span, 0, target, GenerateExpression(arguments));
        back?.Invoke();
        return result;
    }

    // A member of an `any`, read (value null) or written
    private BytecodeOperand GenerateDynamic(BoundDynamicMember member, BoundExpression? value)
    {
        if (value is null) return EmitDynamic(Op.DynamicGet, member.Name, member.Span, 0, GenerateExpression(member.Target));
        BytecodeOperand target = GenerateDynamicPlace(member.Target, out Action? back);
        BytecodeOperand written = GenerateExpression(value);
        EmitDynamic(Op.DynamicSet, member.Name, member.Span, 0, target, written);
        back?.Invoke();
        return _builder.Live ? written : default;
    }

    private BytecodeOperand GenerateDynamicIndex(BoundDynamicIndex index, BoundExpression? value)
    {
        Action? back = null;
        BytecodeOperand target = value is null ? GenerateExpression(index.Target) : GenerateDynamicPlace(index.Target, out back);
        BytecodeOperand position = GenerateExpression(index.Index);
        if (value is null) return EmitDynamic(Op.DynamicIndexGet, null, index.Span, 0, target, position);
        BytecodeOperand written = GenerateExpression(value);
        EmitDynamic(Op.DynamicIndexSet, null, index.Span, 0, target, position, written);
        back?.Invoke();
        return _builder.Live ? written : default;
    }

    // What something of an `any` is about to be written in. One read out of another `any` may be a copy of a struct there:
    // back puts it where it came from, once it is written
    private BytecodeOperand GenerateDynamicPlace(BoundExpression value, out Action? back)
    {
        back = null;
        if (value is BoundDynamicMember member)
        {
            BytecodeOperand owner = GenerateDynamicPlace(member.Target, out Action? outer);
            BytecodeOperand read = EmitDynamic(Op.DynamicGet, member.Name, member.Span, 0, owner);
            back = () =>
            {
                EmitDynamic(Op.DynamicSet, member.Name, member.Span, 1, owner, read);
                outer?.Invoke();
            };
            return read;
        }

        if (value is BoundDynamicIndex index)
        {
            BytecodeOperand owner = GenerateDynamicPlace(index.Target, out Action? outer);
            BytecodeOperand position = GenerateExpression(index.Index);
            BytecodeOperand read = EmitDynamic(Op.DynamicIndexGet, null, index.Span, 0, owner, position);
            back = () =>
            {
                EmitDynamic(Op.DynamicIndexSet, null, index.Span, 1, owner, position, read);
                outer?.Invoke();
            };
            return read;
        }

        return GenerateExpression(value);
    }

    private BytecodeOperand EmitDynamic(Op op, string? name, Span span, long constant, params BytecodeOperand[] operands)
    {
        if (!_builder.Live) return default;
        bool writes = op is Op.DynamicSet or Op.DynamicIndexSet;
        var instruction = new BytecodeInstruction
        {
            Op = op,
            Unwind = _builder.CurrentUnwind,
            Type = BytecodeType.Pointer,
            SiteTarget = name,
            IntConstant = constant,
            Span = span,
            Result = writes ? BytecodeInstruction.NoResult : _builder.Function!.NextRegister(),
        };

        instruction.Operands.AddRange(operands);
        _builder.Block!.Instructions.Add(instruction);
        return writes ? default : BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateDynamicBinary(BoundDynamicBinary binary)
    {
        BytecodeOperand left = GenerateExpression(binary.Left);
        BytecodeOperand right = GenerateExpression(binary.Right);
        if (!_builder.Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction
        {
            Op = Op.DynamicBinary,
            Unwind = _builder.CurrentUnwind,
            Type = TypeOf(binary.Type),
            IntConstant = (long)binary.Operator,
            Span = binary.Span,
            Result = _builder.Function!.NextRegister(),
        };

        instruction.Operands.Add(left);
        instruction.Operands.Add(right);
        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateTypeof(BoundTypeof node)
    {
        if (!_builder.Live)
        {
            return default;
        }

        return TypeHandleOf(Concrete(node.Referenced), node.Type);
    }

    // A type's handle, as `typeof` makes it (and `getType()` of a value, whose type is known here)
    private BytecodeOperand TypeHandleOf(ASLType referenced, ASLType handleType)
    {
        // By NAME. A primitive has no declaration behind it, and a name is also the only thing a
        // library file can carry across. The QUALIFIED name for a declared type, because that is the
        // key a runtime interns its handles under — a short name builds a second handle for a type
        // that already has one, and the comparison the whole feature exists for comes out false.
        string name = referenced is AggregateType aggregate
            ? aggregate.Definition.QualifiedName
            : referenced.ToString();

        var instruction = new BytecodeInstruction
        {
            Op = Op.TypeHandle,
            Type = TypeOf(handleType),
            TextConstant = name,
            // The declaration too, for reflection to find a type nothing else in the module names (a struct only
            // asked about, an enum)
            Symbol = (referenced as AggregateType)?.Definition,
            Span = _builder.CurrentSpan,
            Unwind = _builder.CurrentUnwind,
            Result = _builder.Function!.NextRegister(),
        };

        _builder.Block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    private BytecodeOperand GenerateTypeTest(BoundTypeTest test)
    {
        BytecodeOperand operand = GenerateExpression(test.Operand);

        // The instantiation when the test names one: an object made from a closed generic records
        // that, and testing against the bare name would answer true for every other one too.
        TypeSymbol? definition =
            InstantiatedType(test.TargetType) ?? (test.TargetType as AggregateType)?.Definition;
        BytecodeOperand result = _builder.EmitSymbol(Op.IsInst, BytecodeType.Bool, definition, operand);
        Primitive(definition, test.TargetType);
        if (test.Declared is { } local && _builder.Live)
        {
            Designate(local, test.TargetType, definition, operand, result);
        }

        return result;
    }

    // `x is Dog d`: d is x as a Dog when the test passed, its zero when it did not
    private void Designate(LocalSymbol local, ASLType target, TypeSymbol? definition, BytecodeOperand operand, BytecodeOperand passed)
    {
        ASLType type = Concrete(target);
        BytecodeType slotType = TypeOf(type);
        if (!_locals.TryGetValue(local, out BytecodeOperand slot))
        {
            slot = _builder.EmitAlloca(slotType);
            _locals[local] = slot;
        }

        if (!type.IsValueType)
        {
            BytecodeOperand cast = _builder.EmitSymbol(Op.AsInst, slotType, definition, operand);
            Primitive(definition, target);
            _builder.StoreTo(Place.OfSlot(slot), cast, type);
            return;
        }

        // A number: unboxed only when it passed
        BytecodeBlock yes = _builder.NewBlock("is.value");
        BytecodeBlock no = _builder.NewBlock("is.zero");
        BytecodeBlock end = _builder.NewBlock("is.end");
        _builder.EmitBranchIf(passed, yes, no);

        _builder.Block = yes;
        _builder.StoreTo(Place.OfSlot(slot), _builder.EmitSymbol(Op.Unbox, slotType, (type as AggregateType)?.Definition, operand), type);
        _builder.EmitBranch(end);

        // A struct's zero is one made all zero, as `Vec v;` makes it: a zero word would be a null
        _builder.Block = no;
        BytecodeOperand zero = type is AggregateType { Definition.AggregateKind: AggregateKind.Struct } structType
            ? _builder.EmitSymbol(Op.New, slotType, InstantiatedType(structType) ?? structType.Definition)
            : _builder.ConstInt(0, slotType);
        _builder.StoreTo(Place.OfSlot(slot), zero, type);
        _builder.EmitBranch(end);

        _builder.Block = end;
    }

    // `is string`, `as string`, `is int`: no class behind the type, so the test says which kind it is
    private void Primitive(TypeSymbol? definition, ASLType target)
    {
        if (definition is null && _builder.Live && _builder.Block!.Instructions.Count > 0)
        {
            _builder.Block.Instructions[^1].DeclaredType = Concrete(target);
        }
    }

    private BytecodeOperand GenerateTypeCast(BoundTypeCast cast)
    {
        BytecodeOperand operand = GenerateExpression(cast.Operand);
        TypeSymbol? definition =
            InstantiatedType(cast.TargetType) ?? (cast.TargetType as AggregateType)?.Definition;
        BytecodeOperand result = _builder.EmitSymbol(Op.AsInst, TypeOf(cast.Type), definition, operand);
        Primitive(definition, cast.TargetType);
        return result;
    }

    private BytecodeOperand GenerateArrayCreation(BoundArrayCreation creation)
    {
        BytecodeOperand length = GenerateExpression(creation.Length);
        if (!_builder.Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction
        {
            Op = Op.ArrayNew,
            Type = TypeOf(creation.Type),
            DeclaredType = Concrete(creation.ElementType),

            // The ELEMENT type, so the collector knows whether to trace what the array holds. A guess
            // there would either free live objects or trace integers that happen to look like
            // addresses, and neither is acceptable in a precise collector.
            SecondType = TypeOf(creation.ElementType),
            Span = creation.Span,
            Unwind = _builder.CurrentUnwind,
            Result = _builder.Function!.NextRegister(),
        };

        // For a struct element type, the definition too: an array of structs holds structs from the
        // moment it exists, the same way a declared struct local does. Without this every element
        // starts null and the first field access on one is a fault rather than a zero.
        if (Layout.StructOf(Concrete(creation.ElementType)) is { } definition)
        {
            // Instantiated, as a struct local is: KeyValue<int, int> holds no references, KeyValue does
            instruction.Symbol = InstantiatedType(creation.ElementType) ?? definition;
        }

        instruction.Operands.Add(length);
        _builder.Block!.Instructions.Add(instruction);
        BytecodeOperand array = BytecodeOperand.Register(instruction.Result);

        // An initialiser is a store per element. No shortcut: the values are expressions, and one of
        // them may be a call.
        for (int i = 0; i < creation.Elements.Count; i++)
        {
            BytecodeOperand value = GenerateExpression(creation.Elements[i]);
            _builder.StoreTo(Place.OfElement(array, _builder.ConstInt(i, BytecodeType.Int)), value, creation.ElementType);
        }

        return array;
    }

    /// <summary>Where a target lives, with its receiver and index evaluated once.</summary>
    private Place PlaceOf(BoundExpression? target) => target switch
    {
        // A captured variable is a field of the closure's receiver, not a slot in a frame that has
        // gone. Its address is what a slot is, so the rest of the generator needs no second case.
        BoundLocal local when _capturedFields.ContainsKey(local.Local) =>
            Place.OfSlot(HoistedField(local.Local, TypeOf(target.Type), wantAddress: true)),

        BoundParameter captured when _capturedFields.ContainsKey(captured.Parameter) =>
            Place.OfSlot(HoistedField(captured.Parameter, TypeOf(target.Type), wantAddress: true)),

        BoundLocal named when _refPlaces.TryGetValue(named.Local, out Place place) => place,

        BoundLocal local => _locals.TryGetValue(local.Local, out BytecodeOperand slot)
            ? Place.OfSlot(slot)
            : default,

        BoundParameter parameter =>
            _parameterSlots.TryGetValue(parameter.Parameter, out BytecodeOperand slot)
                ? Place.OfSlot(slot)
                : default,

        BoundFieldAccess access => PlaceOfField(access),
        BoundPropertyAccess access => PlaceOfProperty(access),
        BoundElementAccess access => PlaceOfElement(access),

        // A struct's method assigns `self` whole: where the struct is, or the copy a closure holds
        BoundSelf => Place.OfSlot(_capturedSelf is { } field
            ? _builder.EmitSymbol(Op.FieldAddr, BytecodeType.Pointer, field, BytecodeOperand.Parameter(0))
            : BytecodeOperand.Parameter(0)),
        _ => default,
    };

    private Place PlaceOfField(BoundFieldAccess access)
    {
        if (access.Field.IsStatic)
        {
            // Still generated, because it may have side effects: a call on the left of a static
            // access still runs. The value is then discarded, which is what a static access means.
            if (access.Target is not null)
            {
                GenerateExpression(access.Target);
            }

            return Place.OfStatic(
                Instantiated(access.Field, access.Target?.Type ?? access.StaticOwner) ?? access.Field);
        }

        return Place.OfField(GenerateExpression(access.Target), access.Field);
    }

    private Place PlaceOfProperty(BoundPropertyAccess access)
    {
        BytecodeOperand receiver =
            access.Target is null ? default : GenerateExpression(access.Target);

        // Instantiated, like every other call: a property on a closed generic runs the body generated
        // for those arguments, not the one where the parameter is still a parameter.
        ASLType? through = access.Target is null ? access.StaticOwner : Concrete(access.Target.Type);

        return Place.OfProperty(
            receiver,
            Instantiated(access.Getter, through, []),
            Instantiated(access.Setter, through, []),
            access.Target is not null);
    }

    private Place PlaceOfElement(BoundElementAccess access)
    {
        BytecodeOperand receiver = GenerateExpression(access.Target);
        BytecodeOperand index =
            access.Indices.Count == 0 ? default : GenerateArgument(access.Indices[0], access.Indices.Skip(1));

        if (access.Indexer is null)
        {
            return Place.OfElement(receiver, index);
        }

        // Every index, in order: `g[r, c]` passes `r` and then `c`
        var more = new List<BytecodeOperand>();
        for (int i = 1; i < access.Indices.Count; i++)
        {
            more.Add(GenerateExpression(access.Indices[i]));
        }

        ASLType through = Concrete(access.Target.Type);
        return Place.OfIndexer(
            receiver,
            index,
            Instantiated(access.Indexer, through, []),
            Instantiated(access.IndexerSet, through, []),
            more);
    }

    private BytecodeOperand GenerateElementAccess(BoundElementAccess access)
        => _builder.LoadFrom(PlaceOf(access), access.Type);

    private BytecodeOperand GenerateAssignment(BoundAssignment assignment)
    {
        if (assignment.Target is BoundDynamicMember member && assignment.CompoundMethod is null)
        {
            return GenerateDynamic(member, assignment.Value);
        }

        if (assignment.Target is BoundDynamicIndex item && assignment.CompoundMethod is null)
        {
            return GenerateDynamicIndex(item, assignment.Value);
        }

        if (assignment.CompoundMethod is { } inPlace)
        {
            // The receiver goes in as a VALUE, not as its slot address. A struct value is already a
            // reference to the storage holding its fields, so passing it is what lets the operator
            // mutate what the caller holds — which is the entire reason an in-place operator exists.
            // Passing the slot address instead hands the operator a pointer to the pointer, and every
            // field read inside it reads the wrong memory. An object is only read: the operator changes
            // it, nothing is stored back, so `health.changed += f` works on a final field, as C# 14's
            // instance `operator +=` does on a reference type.
            BytecodeOperand receiver = assignment.Target.Type.IsValueType
                ? _builder.LoadFrom(PlaceOf(assignment.Target), assignment.Target.Type)
                : GenerateExpression(assignment.Target);
            BytecodeOperand argument = GenerateExpression(assignment.Value);
            _builder.EmitCall(Op.Call, BytecodeType.Void, Instantiated(inPlace, assignment.Target.Type, []), receiver, argument);
            return receiver;
        }

        // One Place for both halves. Taking the address and then generating the target again to read
        // it back evaluates the target twice — two calls to whatever produced the receiver.
        Place place = PlaceOf(assignment.Target);

        BytecodeOperand value = GenerateExpression(assignment.Value);
        _builder.StoreTo(place, value, assignment.Target.Type);

        // An assignment is an expression, so it yields the value it wrote. Returning the stored
        // register rather than re-reading the target is both cheaper and what the language means.
        return value;
    }

    private BytecodeOperand GenerateConditional(BoundConditional conditional)
    {
        BytecodeType type = TypeOf(conditional.Type);
        BytecodeOperand slot = _builder.EmitAlloca(type);
        BytecodeOperand condition = GenerateExpression(conditional.Condition);

        BytecodeBlock trueBlock = _builder.NewBlock("cond.true");
        BytecodeBlock falseBlock = _builder.NewBlock("cond.false");
        BytecodeBlock endBlock = _builder.NewBlock("cond.end");

        _builder.EmitBranchIf(condition, trueBlock, falseBlock);

        _builder.Block = trueBlock;
        _builder.EmitVoid(Op.Store, type, null, GenerateExpression(conditional.WhenTrue), slot);
        _builder.EmitBranch(endBlock);

        _builder.Block = falseBlock;
        _builder.EmitVoid(Op.Store, type, null, GenerateExpression(conditional.WhenFalse), slot);
        _builder.EmitBranch(endBlock);

        _builder.Block = endBlock;
        return _builder.Emit(Op.Load, type, slot);
    }

    private BytecodeOperand GenerateInitializedCreation(BoundInitializedCreation initialized)
    {
        BytecodeOperand made = GenerateExpression(initialized.Creation);
        _receivers[initialized.Receiver] = made;
        foreach (BoundExpression action in initialized.Actions)
        {
            GenerateExpression(action);
        }

        _receivers.Remove(initialized.Receiver);
        return made;
    }

    private BytecodeOperand GenerateSequence(BoundSequence sequence)
    {
        foreach (LocalSymbol local in sequence.Locals)
        {
            if (!_capturedFields.ContainsKey(local)) _locals[local] = _builder.EmitAlloca(TypeOf(local.Type));
        }
        foreach (BoundExpression before in sequence.Before) GenerateExpression(before);
        return GenerateExpression(sequence.Value);
    }

    private BytecodeOperand GenerateSwitchExpression(BoundSwitchExpression selection)
    {
        BytecodeType type = TypeOf(selection.Type);
        BytecodeOperand slot = _builder.EmitAlloca(type);
        BytecodeOperand value = GenerateExpression(selection.Value);
        if (!_builder.Live)
        {
            return default;
        }

        _receivers[selection.Receiver] = value;
        BytecodeBlock end = _builder.NewBlock("switch.value");
        foreach ((BoundExpression? condition, BoundExpression result) in selection.Arms)
        {
            if (!_builder.Live)
            {
                break;
            }

            BytecodeBlock? next = null;
            if (condition is not null)
            {
                BytecodeBlock arm = _builder.NewBlock("switch.arm");
                next = _builder.NewBlock("switch.next");
                _builder.EmitBranchIf(GenerateExpression(condition), arm, next);
                _builder.Block = arm;
            }

            _builder.StoreTo(Place.OfSlot(slot), GenerateExpression(result), selection.Type);
            _builder.EmitBranch(end);
            if (next is null)
            {
                break;
            }

            _builder.Block = next;
        }

        if (_builder.Live && selection.Unmatched is { } unmatched)
        {
            GenerateStatement(unmatched);
        }

        _receivers.Remove(selection.Receiver);
        _builder.Block = end;
        return _builder.LoadFrom(Place.OfSlot(slot), selection.Type);
    }

    // `a?.B`: `a` once; null without touching B when it is null
    private BytecodeOperand GenerateConditionalAccess(BoundConditionalAccess conditional)
    {
        bool hasValue = !conditional.Type.IsVoid;
        BytecodeType type = hasValue ? TypeOf(conditional.Type) : BytecodeType.Pointer;
        BytecodeOperand slot = hasValue ? _builder.EmitAlloca(type) : default;
        BytecodeOperand target = GenerateExpression(conditional.Target);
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
        test.Operands.Add(target);
        test.Operands.Add(nothing);
        _builder.Block!.Instructions.Add(test);

        BytecodeBlock present = _builder.NewBlock("access.value");
        BytecodeBlock absent = _builder.NewBlock("access.null");
        BytecodeBlock end = _builder.NewBlock("access.end");
        _builder.EmitBranchIf(BytecodeOperand.Register(test.Result), absent, present);

        _builder.Block = present;
        _receivers[conditional.Receiver] = target;
        BytecodeOperand value = GenerateExpression(conditional.Access);
        _receivers.Remove(conditional.Receiver);
        if (_builder.Live)
        {
            if (hasValue)
            {
                _builder.StoreTo(Place.OfSlot(slot), value, conditional.Type);
            }

            _builder.EmitBranch(end);
        }

        _builder.Block = absent;
        if (hasValue)
        {
            _builder.StoreTo(Place.OfSlot(slot), _builder.Emit(Op.ConstNull, BytecodeType.Pointer), conditional.Type);
        }

        _builder.EmitBranch(end);

        _builder.Block = end;
        return hasValue ? _builder.LoadFrom(Place.OfSlot(slot), conditional.Type) : default;
    }

    private BytecodeOperand GenerateUnary(BoundUnary unary)
    {
        // `++` and `--` are a load, an add and a store. There is no increment opcode: it would save
        // one dispatch on a pattern an optimiser already reduces, and cost an opcode everything below
        // has to know about. Through the place, as `+=` goes, not through an address: an element of an
        // int[] or a byte[] is packed and has none of its own (one made as a whole word wrote the
        // element after it, or past the array's end), and a property's is a pair of calls.
        // A type's own `++`: the value read, the operator called on it, its answer written back
        if (unary.Operator is TokenKind.PlusPlus or TokenKind.MinusMinus && unary.Method is { } stepping)
        {
            Place place = PlaceOf(unary.Operand);
            BytecodeOperand old = _builder.LoadFrom(place, unary.Operand.Type);
            BytecodeOperand made = _builder.EmitCall(
                Op.Call, TypeOf(unary.Operand.Type), Instantiated(stepping, unary.Operand.Type, []), old);
            _builder.StoreTo(place, made, unary.Operand.Type);
            return unary.IsPrefix ? made : old;
        }

        if (unary.Operator is TokenKind.PlusPlus or TokenKind.MinusMinus)
        {
            BytecodeType type = TypeOf(unary.Type);
            Place place = PlaceOf(unary.Operand);
            BytecodeOperand before = _builder.LoadFrom(place, unary.Operand.Type);
            if (before.IsNone)
            {
                return default;
            }

            BytecodeOperand one = _builder.ConstInt(1, type);
            BytecodeOperand after = _builder.Emit(
                unary.Operator == TokenKind.PlusPlus ? Op.Add : Op.Sub, type, before, one);
            _builder.StoreTo(place, after, unary.Operand.Type);

            // Prefix yields the new value, postfix the old one. That is the entire difference, and it
            // is decided here rather than by two opcodes.
            return unary.IsPrefix ? after : before;
        }

        BytecodeOperand operand = GenerateExpression(unary.Operand);
        if (unary.Method is { } method)
        {
            return _builder.EmitCall(
                Op.Call, TypeOf(unary.Type), Instantiated(method, unary.Operand.Type, []), operand);
        }

        return unary.Operator switch
        {
            TokenKind.Minus => _builder.Emit(Op.Neg, TypeOf(unary.Type), operand),
            TokenKind.Bang or TokenKind.Tilde => _builder.Emit(Op.Not, TypeOf(unary.Type), operand),

            // A no-op that only exists for symmetry in the source.
            TokenKind.Plus => operand,
            _ => default,
        };
    }
}
