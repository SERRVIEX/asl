#nullable enable
using System;
using System.Buffers;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>What a Forge script runs in: the context its host functions are handed.</summary>
internal sealed unsafe class ForgeScriptContext : ScriptContext
{
    /// <summary>The module the script's code is lowered in.</summary>
    public ForgeModule Module { get; }

    public ForgeScriptContext(Compilation compilation, ForgeModule module)
        : base(compilation)
    {
        Module = module;
    }

    /// <summary>Calls a delegate or closure the script handed the host.</summary>
    /// <exception cref="ASLException">The script threw.</exception>
    public override Value Invoke(ScriptObject? callable, params Value[] arguments)
        => InvokeSpan(callable, arguments);

    /// <inheritdoc/>
    public override Value InvokeSpan(ScriptObject? callable, ReadOnlySpan<Value> arguments)
    {
        if (callable is not ForgeReference { Kind: ObjectKind.Delegate } reference)
        {
            return default;
        }

        using ForgeGate.Hold gate = ForgeGate.Enter();
        ulong* block = reference.Block;
        if (block == null)
        {
            throw new ObjectDisposedException(nameof(ASLScript));
        }

        // The captured receiver, if present, precedes the explicit arguments in the same frame.
        var callee = (ForgeCallee*)block[2];
        ulong target = block[1];
        int offset = target == 0 ? 0 : 1;
        int count = arguments.Length + offset;
        ulong[]? rented = null;
        Span<ulong> words = count <= 64
            ? stackalloc ulong[count]
            : (rented = ArrayPool<ulong>.Shared.Rent(count)).AsSpan(0, count);
        int held = 0;
        try
        {
            if (offset != 0) words[0] = target;
            ulong* f = ForgeStack.Calling;
            for (int i = 0; i < arguments.Length; i++)
            {
                Value argument = arguments[i];
                ulong* made = argument.Object is null ? null : ForgeValues.Made(f, argument);
                if (made != null)
                {
                    ForgeTemporaries.Hold(made);
                    held++;
                }
                words[offset + i] = made != null ? (ulong)made : (ulong)argument.Bits;
            }

            ulong* thrown = ForgeCalls.Invoke(callee, words, out ulong result);
            if (thrown != null)
            {
                throw ASLException.Of(thrown, owner: callee->Owner);
            }

            if (callee->Returns == ForgeCallee.ReturnsReference)
            {
                ForgeValues.TryValue((ulong*)result, out Value value, Module.Owner);
                return value;
            }

            return callee->Returns == ForgeCallee.ReturnsNothing ? default : Value.Int((long)result);
        }
        finally
        {
            ForgeTemporaries.Release(held);
            if (rented != null) ArrayPool<ulong>.Shared.Return(rented);
            GC.KeepAlive(reference);
        }
    }
}
