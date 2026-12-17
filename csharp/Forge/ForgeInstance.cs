#nullable enable
using System;
using System.Linq;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>One of a Forge script's objects (or delegates), held by the host.</summary>
/// <remarks>Kept alive on Sweeper for as long as the host holds this.</remarks>
internal sealed unsafe class ForgeInstance : ASLInstance
{
    private readonly ForgeReference _reference;
    private readonly ForgeScript? _script;

    /// <summary>The script it belongs to, when it is known.</summary>
    internal ForgeScript? From => _script;

    /// <summary>The block; once its script is gone, it is let go of with it.</summary>
    public ulong* Block => _script is { IsDisposed: true }
        ? throw new ObjectDisposedException(TypeName ?? "ASLInstance", "the script this object belongs to is disposed")
        : _reference.Block;

    /// <inheritdoc/>
    public override string? TypeName => _reference.Type?.QualifiedName;

    // Held under its script's owner (or the one given, when the script is not at hand): let go of with that script
    public ForgeInstance(ulong* block, ForgeScript? script = null, int owner = 0)
    {
        _reference = new ForgeReference(block, script?.Owner ?? owner);
        _script = script;
    }

    /// <inheritdoc/>
    public override object? Get(string member)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        if (_script is { } script && Method(script, member, 1) is { } getter)
        {
            return script.Invoke(getter, this, []);
        }

        (RuntimeLayout layout, int index, FieldSymbol field) = Field(member);
        return ForgeValues.ObjectOf(ForgeStructs.ReadField(ForgeStack.Calling, Block, layout, index), field.Type, _script);
    }

    /// <inheritdoc/>
    public override void Set(string member, object? value)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        if (_script is { } script && Method(script, member, 2) is { } setter)
        {
            script.Invoke(setter, this, [value]);
            return;
        }

        (RuntimeLayout layout, int index, FieldSymbol field) = Field(member);
        ulong word = ForgeValues.ArgumentOf(ForgeStack.Calling, value, field.Type, member);
        ForgeStructs.WriteField(ForgeStack.Calling, Block, layout, index, word);
    }

    /// <inheritdoc/>
    public override object? Call(string method, params object?[] arguments)
    {
        object?[] passed = arguments ?? [];
        ForgeScript script = Script();
        ObjectDisposedException.ThrowIf(script.IsDisposed, this);
        (BytecodeFunction function, object?[] full) = ForgeScript.WithDefaults(arity => Method(script, method, arity), passed, 1)
            ?? throw new ArgumentException($"'{TypeName}' has no method '{method}' taking {passed.Length} argument{(passed.Length == 1 ? "" : "s")}", nameof(method));
        return script.Invoke(function, this, full);
    }

    /// <inheritdoc/>
    public override object? Invoke(params object?[] arguments)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        if (Sweeper.KindOf(*Block) != Sweeper.KindDelegate)
        {
            throw new InvalidOperationException($"'{TypeName ?? "this"}' is not a delegate");
        }

        ForgeScript script = Script();
        var callee = (ForgeCallee*)Block[2];
        BytecodeFunction function = script.Lowered.FunctionOf(callee)
            ?? throw new InvalidOperationException("the delegate's function is not the script's");

        // A carried target (a closure's captures, a method's object) goes first, as the script passes it
        ulong target = Block[1];
        if (target == 0)
        {
            return script.Invoke(function, null, arguments ?? []);
        }

        return script.Invoke(function, new ForgeInstance((ulong*)target, script), arguments ?? []);
    }

    /// <inheritdoc/>
    public override string ToString()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        return ForgeJSONObjects.TextOf(ForgeStack.Calling, Block);
    }

    private ForgeScript Script()
        => _script ?? throw new InvalidOperationException("an exception object reads its fields only");

    private BytecodeFunction? Method(ForgeScript script, string member, int arity)
    {
        TypeSymbol? type = _reference.Type;
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            // A generic's instantiation keeps its methods under the generic's name, the type's arguments last:
            // `List<int>`'s get is `List.get<int>`
            string name = at.InstantiatedFrom is { } generic && at.QualifiedName.StartsWith(generic.QualifiedName, StringComparison.Ordinal)
                ? generic.QualifiedName + "." + member + at.QualifiedName[generic.QualifiedName.Length..]
                : at.QualifiedName + "." + member;
            if (script.Module.Functions.FirstOrDefault(f => f.Name == name && f.ParameterTypes.Count == arity) is { } found)
            {
                return found;
            }
        }

        return null;
    }

    private (RuntimeLayout Layout, int Index, FieldSymbol Field) Field(string member)
    {
        if (_reference.Type is { } type && ScriptContext.FieldOf(type, member) is { } field)
        {
            return (RuntimeLayout.Of(type), RuntimeLayout.IndexOf(type, field), field);
        }

        throw new ArgumentException($"'{TypeName}' has no field or property '{member}'", nameof(member));
    }
}
