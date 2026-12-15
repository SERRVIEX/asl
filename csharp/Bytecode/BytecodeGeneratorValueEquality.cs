#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>
/// The equality and hash of a struct that declares neither: field by field, as C#'s <c>ValueType.Equals</c> and
/// <c>GetHashCode</c>. Numbers compare by value, text by content, a struct by its own <c>equals</c> (or its fields),
/// an object by its <c>equals</c> when it is not null, and anything else (an <c>any</c>, an array, an interface) as the
/// root compares it: text by content, a boxed number by value, an object by identity.
/// </summary>
public sealed partial class BytecodeGenerator
{
    // A struct's own instance fields, in the order written (constants and statics are no part of its value)
    private static IEnumerable<FieldSymbol> ValueFields(AggregateType type)
        => type.Definition.Members.OfType<FieldSymbol>().Where(field => !field.IsStatic && !field.IsConstant);

    // A struct type, or null
    private static AggregateType? AsStruct(ASLType type)
        => type as AggregateType is { Definition.AggregateKind: AggregateKind.Struct } value ? value : null;

    // The method a struct declares itself (`equals` with one parameter, `getHashCode` with none), or null
    private MethodSymbol? OwnMethod(AggregateType type, string name, int arity)
        => type.Definition.Members.OfType<MethodSymbol>()
            .FirstOrDefault(method => !method.IsStatic && method.Name == name && method.Parameters.Count == arity) is { } own
                ? Instantiated(own, type, []) ?? own
                : null;

    // The root's method every value has (`equals`, `getHashCode`)
    private MethodSymbol RootMethod(string name, int arity)
        => _compilation.BuiltInTypes[Builtins.RootName].Members.OfType<MethodSymbol>()
            .First(method => method.Name == name && method.Parameters.Count == arity);

    // A field's type in this struct: its type parameters replaced by the struct's arguments
    private ASLType FieldType(AggregateType owner, FieldSymbol field)
        => Concrete(owner.TypeArguments.Count == 0 ? field.Type : _types.Substitute(field.Type, owner.TypeArguments));

    /// <summary>Whether two structs of one type hold equal values, field by field.</summary>
    /// <param name="left">One struct.</param>
    /// <param name="right">The other, of the same type.</param>
    /// <param name="type">Their type.</param>
    /// <returns>A bool register.</returns>
    private BytecodeOperand StructsEqual(BytecodeOperand left, BytecodeOperand right, AggregateType type)
    {
        BytecodeOperand equal = _builder.ConstInt(1, BytecodeType.Bool);
        foreach (FieldSymbol field in ValueFields(type))
        {
            ASLType fieldType = FieldType(type, field);
            BytecodeOperand mine = _builder.LoadFrom(Place.OfField(left, field), fieldType);
            BytecodeOperand theirs = _builder.LoadFrom(Place.OfField(right, field), fieldType);
            equal = _builder.Emit(Op.And, BytecodeType.Bool, equal, ValuesEqual(mine, theirs, fieldType));
        }

        return equal;
    }

    /// <summary>Whether a struct equals what its <c>equals</c> was given: a struct of its type field by field, anything
    /// else (an <c>any</c> holding one) when it holds one of its type and that is equal.</summary>
    /// <param name="value">The struct.</param>
    /// <param name="argument">The argument as bound, perhaps boxed on its way to the <c>any</c> parameter.</param>
    /// <param name="type">The struct's type.</param>
    /// <returns>A bool register.</returns>
    private BytecodeOperand StructEqualsArgument(BytecodeOperand value, BoundExpression argument, AggregateType type)
    {
        BoundExpression unwrapped = argument;
        while (unwrapped is BoundConversion { Operand: { } inner } && !Concrete(unwrapped.Type).Equals(type))
        {
            unwrapped = inner;
        }

        if (Concrete(unwrapped.Type).Equals(type))
        {
            return StructsEqual(value, GenerateExpression(unwrapped), type);
        }

        BytecodeOperand other = GenerateExpression(argument);
        TypeSymbol definition = InstantiatedType(type) ?? type.Definition;
        BytecodeOperand answer = _builder.EmitAlloca(BytecodeType.Bool);
        BytecodeBlock holds = _builder.NewBlock("equal.holds");
        BytecodeBlock otherType = _builder.NewBlock("equal.other-type");
        BytecodeBlock end = _builder.NewBlock("equal.end");
        _builder.EmitBranchIf(_builder.EmitSymbol(Op.IsInst, BytecodeType.Bool, definition, other), holds, otherType);

        _builder.Block = holds;
        BytecodeOperand unboxed = _builder.EmitSymbol(Op.Unbox, TypeOf(type), definition, other);
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, StructsEqual(value, unboxed, type), answer);
        _builder.EmitBranch(end);

        _builder.Block = otherType;
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, _builder.ConstInt(0, BytecodeType.Bool), answer);
        _builder.EmitBranch(end);

        _builder.Block = end;
        return _builder.Emit(Op.Load, BytecodeType.Bool, answer);
    }

    /// <summary>A struct's hash, from its fields' hashes.</summary>
    /// <param name="value">The struct.</param>
    /// <param name="type">Its type.</param>
    /// <returns>An int register.</returns>
    private BytecodeOperand StructHash(BytecodeOperand value, AggregateType type)
    {
        BytecodeOperand hash = _builder.ConstInt(17, BytecodeType.Int);
        BytecodeOperand multiplier = _builder.ConstInt(31, BytecodeType.Int);
        foreach (FieldSymbol field in ValueFields(type))
        {
            ASLType fieldType = FieldType(type, field);
            BytecodeOperand held = _builder.LoadFrom(Place.OfField(value, field), fieldType);
            hash = _builder.Emit(Op.Add, BytecodeType.Int,
                _builder.Emit(Op.Mul, BytecodeType.Int, hash, multiplier), ValueHash(held, fieldType));
        }

        return hash;
    }

    // Whether two values of one type are equal, as a struct's field compares
    private BytecodeOperand ValuesEqual(BytecodeOperand left, BytecodeOperand right, ASLType type)
    {
        BytecodeType machine = TypeOf(type);
        if (AsStruct(type) is { } value)
        {
            return OwnMethod(value, "equals", 1) is { } own
                ? _builder.EmitCall(Op.Call, BytecodeType.Bool, own, left, Boxed(right, value))
                : StructsEqual(left, right, value);
        }

        if (type.Kind == TypeKind.String)
        {
            return _builder.Emit(Op.StrEq, BytecodeType.Bool, left, right);
        }

        if (!machine.IsManagedPointer)
        {
            return Compared(machine.IsFloat ? Op.CmpEqReal : Op.CmpEq, machine, left, right);
        }

        if (type is AggregateType { Definition.AggregateKind: AggregateKind.Class })
        {
            return ObjectsEqual(left, right);
        }

        return _builder.EmitCall(Op.Call, BytecodeType.Bool, RootMethod("equals", 1), left, right);
    }

    // A value's hash, as a struct's field gives it
    private BytecodeOperand ValueHash(BytecodeOperand value, ASLType type)
    {
        BytecodeType machine = TypeOf(type);
        if (AsStruct(type) is { } structType)
        {
            return OwnMethod(structType, "getHashCode", 0) is { } own
                ? _builder.EmitCall(Op.Call, BytecodeType.Int, own, value)
                : StructHash(value, structType);
        }

        // A number hashes as its bits (a real too, which no conversion to an int keeps apart)
        if (!machine.IsManagedPointer)
        {
            return machine.Kind == BytecodeTypeKind.I32
                ? value
                : _builder.EmitCall(Op.Call, BytecodeType.Int, RootMethod("getHashCode", 0), value);
        }

        if (type is AggregateType { Definition.AggregateKind: AggregateKind.Class })
        {
            return ObjectHash(value);
        }

        return _builder.EmitCall(Op.Call, BytecodeType.Int, RootMethod("getHashCode", 0), value);
    }

    // Two objects: the same one, or both there and the left's `equals` (its own when it has one) says so
    private BytecodeOperand ObjectsEqual(BytecodeOperand left, BytecodeOperand right)
    {
        MethodSymbol equals = RootMethod("equals", 1);
        BytecodeOperand answer = _builder.EmitAlloca(BytecodeType.Bool);
        BytecodeBlock same = _builder.NewBlock("equal.same");
        BytecodeBlock notSame = _builder.NewBlock("equal.not-same");
        BytecodeBlock asked = _builder.NewBlock("equal.asked");
        BytecodeBlock nothing = _builder.NewBlock("equal.null");
        BytecodeBlock end = _builder.NewBlock("equal.end");
        _builder.EmitBranchIf(Compared(Op.CmpEq, BytecodeType.Pointer, left, right), same, notSame);

        _builder.Block = same;
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, _builder.ConstInt(1, BytecodeType.Bool), answer);
        _builder.EmitBranch(end);

        _builder.Block = notSame;
        _builder.EmitBranchIf(Compared(Op.CmpEq, BytecodeType.Pointer, left, _builder.Emit(Op.ConstNull, BytecodeType.Pointer)),
            nothing, asked);

        _builder.Block = nothing;
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, _builder.ConstInt(0, BytecodeType.Bool), answer);
        _builder.EmitBranch(end);

        _builder.Block = asked;
        BytecodeOperand said = _builder.EmitCall(BytecodeBuilder.DispatchOpFor(equals), BytecodeType.Bool, equals, left, right);
        _builder.EmitVoid(Op.Store, BytecodeType.Bool, null, said, answer);
        _builder.EmitBranch(end);

        _builder.Block = end;
        return _builder.Emit(Op.Load, BytecodeType.Bool, answer);
    }

    // An object's hash, its own when it has one; null hashes as 0
    private BytecodeOperand ObjectHash(BytecodeOperand value)
    {
        MethodSymbol getHashCode = RootMethod("getHashCode", 0);
        BytecodeOperand answer = _builder.EmitAlloca(BytecodeType.Int);
        BytecodeBlock asked = _builder.NewBlock("hash.asked");
        BytecodeBlock nothing = _builder.NewBlock("hash.null");
        BytecodeBlock end = _builder.NewBlock("hash.end");
        _builder.EmitBranchIf(Compared(Op.CmpEq, BytecodeType.Pointer, value, _builder.Emit(Op.ConstNull, BytecodeType.Pointer)),
            nothing, asked);

        _builder.Block = nothing;
        _builder.EmitVoid(Op.Store, BytecodeType.Int, null, _builder.ConstInt(0, BytecodeType.Int), answer);
        _builder.EmitBranch(end);

        _builder.Block = asked;
        BytecodeOperand hash = _builder.EmitCall(BytecodeBuilder.DispatchOpFor(getHashCode), BytecodeType.Int, getHashCode, value);
        _builder.EmitVoid(Op.Store, BytecodeType.Int, null, hash, answer);
        _builder.EmitBranch(end);

        _builder.Block = end;
        return _builder.Emit(Op.Load, BytecodeType.Int, answer);
    }

    // A struct put in a reference, for a parameter that takes an `any`
    private BytecodeOperand Boxed(BytecodeOperand value, AggregateType type)
    {
        BytecodeOperand boxed = _builder.EmitSymbol(Op.Box, BytecodeType.Pointer, type.Definition, value);
        if (_builder.Live && _builder.Block!.Instructions.Count > 0)
        {
            _builder.Block.Instructions[^1].SecondType = TypeOf(type);
            _builder.Block.Instructions[^1].DeclaredType = type;
        }

        return boxed;
    }
}
