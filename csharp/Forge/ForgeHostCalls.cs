#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Image;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Calls from Forge into functions a host binds: files, the network, its own natives.</summary>
/// <remarks>
/// <para>
/// Each site resolves its binding in the current module context. Changing the host or adding an
/// overload invalidates the cached slot. A missing binding raises <c>NotImplementedException</c>.
/// </para>
/// <para>
/// The arguments become the runtime's values (<see cref="ForgeValues"/>) and the result comes back the
/// same way; what the host throws is what the script catches. While the host runs, the calling frame
/// is <see cref="ForgeStack.Calling"/>, so the host can call back into the script (a handler it was
/// given) and its frames go on after this one. A call through here is a managed call with values
/// made, not one native instruction: the standard functions that run hot have handlers of their own
/// (<see cref="ForgeLibrary"/>).
/// </para>
/// </remarks>
internal static unsafe class ForgeHostCalls
{
    public const int KindNumber = 0;
    public const int KindReal = 1;
    public const int KindReference = 2;
    public const int KindNothing = 3;

    /// <summary>A plain struct: this and its class's id.</summary>
    public const int KindStruct = 4;

    private static readonly List<HostSite?> Sites = [];
    private static readonly Stack<int> FreeSites = [];
    private static readonly Dictionary<int, ScriptContext> Contexts = [];

    // ForgeGate serializes calls. A nested call only sees buffers that have already been returned.
    // Exact lengths matter to hosts that use arguments.Length to dispatch overloads.
    private static readonly Stack<Value[]>?[] Available = new Stack<Value[]>?[ASLXFormat.MostOperands + 1];

    /// <summary>The context a module's calls go to.</summary>
    public static void Attach(int module, ScriptContext? context)
    {
        if (context is null)
        {
            Contexts.Remove(module);
        }
        else
        {
            Contexts[module] = context;
        }
    }

    /// <summary>A call site: the function's name, where its arguments are and what they are; its number.</summary>
    public static int Site(int module, string name, int[] words, int[] kinds, int result, ASLType type)
    {
        var made = new HostSite(module, name, words, kinds, result, type);
        if (FreeSites.Count > 0)
        {
            int free = FreeSites.Pop();
            Sites[free] = made;
            return free;
        }

        Sites.Add(made);
        return Sites.Count - 1;
    }

    /// <summary>The frame words a site passes (what compiled code must have up to date before it).</summary>
    public static int[] WordsOf(int site) => Sites[site]?.Words ?? [];

    /// <summary>Forgets a module's sites and context (it is gone).</summary>
    public static void Forget(int module)
    {
        Contexts.Remove(module);
        for (int i = 0; i < Sites.Count; i++)
        {
            if (Sites[i]?.Module == module)
            {
                Sites[i] = null;
                FreeSites.Push(i);
            }
        }
    }

    // A call to a host function: D is the site
    public static ForgeInstruction* Call(ForgeInstruction* ip, ulong* f)
    {
        HostSite site = Sites[(int)ip->D]!;
        ScriptContext? context = Contexts.GetValueOrDefault(site.Module);
        int count = site.Words.Length;
        if (context is null || context.Host.Resolve(site.Name, count, ref site.Binding) is not { } entry)
        {
            return ForgeExceptions.Raise(ip, f, "System.NotImplementedException", $"'{site.Name}' has no body");
        }

        if (count == 0 || !entry.Borrowed || count >= Available.Length)
        {
            return Dispatch(ip, f, site, context, entry.Function, count == 0 ? [] : new Value[count]);
        }

        Stack<Value[]> pool = Available[count] ??= new Stack<Value[]>();
        Value[] arguments = pool.TryPop(out Value[]? buffer) ? buffer : new Value[count];
        try
        {
            return Dispatch(ip, f, site, context, entry.Function, arguments);
        }
        finally
        {
            // Release managed references even when conversion or the native itself failed.
            Array.Clear(arguments);
            pool.Push(arguments);
        }
    }

    private static ForgeInstruction* Dispatch(ForgeInstruction* ip, ulong* f, HostSite site,
        ScriptContext context, HostFunction function, Value[] arguments)
    {
        int owner = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Owner;
        for (int i = 0; i < arguments.Length; i++)
        {
            ulong word = f[site.Words[i]];
            if (site.Kinds[i] >= KindStruct)
            {
                if (word != 0) arguments[i] = ForgeValues.StructOf((ulong*)word, ForgeTypes.TypeOf(site.Kinds[i] - KindStruct), owner);
            }
            else if (site.Kinds[i] != KindReference)
            {
                arguments[i] = Value.Int((long)word);
            }
            else if (!ForgeValues.TryValue((ulong*)word, out arguments[i], owner))
            {
                return ForgeExceptions.Raise(ip, f, "System.NotImplementedException",
                    $"'{site.Name}' was given something the host cannot read");
            }
        }

        Value produced;
        ulong* outer = ForgeStack.Calling;
        ForgeStack.Calling = f;
        try
        {
            produced = function(context, arguments);
        }
        catch (Exception thrown)
        {
            ForgeStack.Calling = outer;
            ForgeLimits.Returned(f);
            if (thrown is ASLException { Thrown: ForgeInstance fromScript })
            {
                // A script exception that came back through the host goes on as itself
                return ForgeExceptions.Throw(ip, f, fromScript.Block);
            }

            Exception real = RuntimeRules.Unwrapped(thrown);
            return ForgeExceptions.Raise(ip, f, RuntimeRules.FaultFor(real), real.Message);
        }

        ForgeStack.Calling = outer;
        ForgeLimits.Returned(f);
        switch (site.Result)
        {
            case KindNothing:
                break;
            case KindReference:
                ulong* made = ForgeValues.Made(f, produced, site.Type);
                if ((made == null && !produced.IsNull) || (made != null && Layout.StructOf(site.Type) is { } given && !ForgeValues.IsOf(made, given)))
                {
                    return ForgeExceptions.Raise(ip, f, "System.NotImplementedException",
                        $"'{site.Name}' gave back something Forge cannot hold");
                }

                f[ip->A] = (ulong)made;
                break;
            default:
                f[ip->A] = (ulong)produced.Bits;
                break;
        }

        return ip + 1;
    }

    private sealed record HostSite(int Module, string Name, int[] Words, int[] Kinds, int Result, ASLType Type)
    {
        public HostFunctions.Binding Binding;
    }
}
