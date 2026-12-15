#nullable enable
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
    {
        if (callable is not ForgeReference { Kind: ObjectKind.Delegate } reference)
        {
            return default;
        }

        Value[] passed = arguments ?? [];
        ulong* f = ForgeStack.Calling;
        var words = new ulong[passed.Length];
        int held = 0;
        for (int i = 0; i < passed.Length; i++)
        {
            ulong* made = passed[i].Object is null ? null : ForgeValues.Made(f, passed[i]);
            if (made != null)
            {
                ForgeTemporaries.Hold(made);
                held++;
            }

            words[i] = made != null ? (ulong)made : (ulong)passed[i].Bits;
        }

        ForgeCallee* callee = ForgeCalls.Through(reference.Block, words, out ulong[] all);
        ulong* thrown = ForgeCalls.Invoke(callee, all, out ulong result);
        ForgeTemporaries.Release(held);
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
}
