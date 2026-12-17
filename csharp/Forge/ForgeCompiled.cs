#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

/// <summary>Two words of a struct, copied as one.</summary>
[EditorBrowsable(EditorBrowsableState.Never)]
[StructLayout(LayoutKind.Sequential)]
public struct ForgePair
{
    /// <summary>The first.</summary>
    public long First;

    /// <summary>The one after it.</summary>
    public long Second;
}

/// <summary>Functions compiled ahead of time into the host program, and what their code calls into.</summary>
/// <remarks>
/// <para>
/// A build writes Forge's lowering of the scripts it ships out as host code (<see cref="ASL.AOT.ForgeAOT"/>): a method a
/// function, its frame, heap and calls exactly Forge's. Each is registered under the hash of the lowering it was written
/// from. Whatever script Forge lowers afterwards (the shipped ones, an addon that arrived at run time), a function whose
/// hash is registered runs the compiled method and any other runs its instructions; both call each other the same way.
/// </para>
/// <para>
/// What the code does not write out itself it runs with the instruction's own handler, so a compiled
/// function and an interpreted one cannot disagree.
/// </para>
/// <para>
/// A function is written twice: its code, whose arguments and result are passed as any host method's are, and an entry
/// that takes them from a frame, for the interpreter and the host. Compiled code calls the first
/// (<see cref="ForgeCallee.Direct"/>). One that no collection can find anything in (it allocates nothing, and holds no
/// reference while it calls) keeps nothing in Forge's frame, which is then made only when it faults (<see cref="Frame"/>).
/// </para>
/// </remarks>
[EditorBrowsable(EditorBrowsableState.Never)]
public static unsafe class ForgeCompiled
{
    private static readonly Dictionary<UInt128, (nint Entry, nint Direct)> Bodies = [];

    // What a lowering says, gathered to be hashed at once
    [ThreadStatic]
    private static List<long>? _said;

    /// <summary>How many compiled functions the program has.</summary>
    public static int Registered
    {
        get { lock (Bodies) return Bodies.Count; }
    }

    /// <summary>How many functions lowered so far run compiled.</summary>
    public static int Attached { get; private set; }

    /// <summary>How many functions lowered since anything was registered had no compiled method.</summary>
    public static int Interpreted { get; private set; }

    /// <summary>What to do with a function lowered that has no compiled method, before it is left to its instructions: a
    /// test's, which compiles and registers it there and then.</summary>
    internal static Action<ForgeModule, nint, int>? Missing { get; set; }

    /// <summary>Adds a compiled function.</summary>
    /// <param name="high">The first half of its lowering's hash.</param>
    /// <param name="low">The second half.</param>
    /// <param name="entry">The method that takes its arguments from a frame: given the function's instructions and it.</param>
    /// <param name="direct">The method compiled code calls (<see cref="ForgeCallee.Direct"/>).</param>
    public static void Register(ulong high, ulong low, delegate*<ForgeInstruction*, ulong*, void> entry, void* direct)
    {
        lock (Bodies) Bodies[new UInt128(high, low)] = ((nint)entry, (nint)direct);
    }

    /// <summary>Gives a function just lowered its compiled method, when the program has it.</summary>
    internal static void Attach(ForgeModule module, ForgeCallee* callee, int count)
    {
        lock (Bodies)
        {
            if (Bodies.Count == 0 && Missing is null) return;
            UInt128 hash = Hash(module, callee, count);
            if (Missing is not null && !Bodies.ContainsKey(hash)) Missing(module, (nint)callee, count);
            if (Bodies.TryGetValue(hash, out (nint Entry, nint Direct) body))
            {
                callee->Compiled = (delegate*<ForgeInstruction*, ulong*, void>)body.Entry;
                callee->Direct = (void*)body.Direct;
                Attached++;
            }
            else
            {
                Interpreted++;
            }
        }
    }

    /// <summary>The hash of everything compiled code takes from a lowering: what each instruction does, its operands,
    /// where it goes, and the frame. What differs from one load to the next (addresses, class ids) is left out: the code
    /// reads those from the instructions as it runs.</summary>
    /// <remarks>Half of a SHA-256: an addon cannot be made to match a method that was not written from it.</remarks>
    internal static UInt128 Hash(ForgeModule module, ForgeCallee* callee, int count)
    {
        List<long> said = _said ??= [];
        said.Clear();
        void Mix(long value) => said.Add(value);
        void Name(string text)
        {
            said.Add(text.Length);
            foreach (char letter in text) said.Add(letter);
        }

        ForgeInstruction* code = callee->Code;
        long Place(ForgeInstruction* target) => target == null ? -1 : target - code;

        Mix(count);
        Mix(callee->FrameWords);
        Mix(callee->Parameters);
        Mix(callee->LocalsAt);
        Mix(callee->Locals);
        Mix(callee->ConstantsAt);
        Mix(callee->ConstantCount);
        Mix(callee->FloatsAt);
        Mix(callee->Floats);
        for (int i = 0; i < callee->ConstantCount; i++)
        {
            bool owned = module.Owns(callee->Constants[i]);
            Mix(owned ? 1 : 0);
            Mix(owned ? 0 : (long)callee->Constants[i]);
        }

        Mix(callee->ReferenceCount);
        Mix(callee->ClearedReferencesFrom);
        for (int i = 0; i < callee->ReferenceCount; i++) Mix(callee->ReferenceWords[i]);

        for (int i = 0; i < count; i++)
        {
            ForgeInstruction* ip = code + i;
            Handler handler = ForgeHandlers.Of(ip->Handler);
            Mix((long)handler.Kind);
            Mix(Place(ip->Taken));
            Mix(Place(ip->NotTaken));
            if (handler.Kind == HandlerKind.Other) continue;

            Name(handler.First);
            Name(handler.Second);
            Name(handler.Fit);
            Mix(handler.Ticks ? 1 : 0);
            if (handler.Kind is HandlerKind.Handled or HandlerKind.Override)
            {
                // Only the words it touches: the rest is the handler's own business
                foreach (int word in ForgeHandlers.Reads(ip, handler)) Mix(word);
                Mix(handler.Second.Contains('a', StringComparison.Ordinal) ? ip->A : -1);
                continue;
            }

            Mix(ip->A);
            Mix(ip->B);
            Mix(ip->C);
            switch (handler.Kind)
            {
                // D is a class's id, another one each run: read from the instruction
                case HandlerKind.NewObject or HandlerKind.NewArray:
                    break;
                case HandlerKind.LoadArrayInside or HandlerKind.LoadArrayInsideReal:
                    Mix(ip->D);
                    Mix((long)ip->Table);
                    break;

                // Where the values are, rather than where that is written down
                case HandlerKind.LoadWords or HandlerKind.SaveWords:
                    Mix(ip->D);
                    foreach (int place in Places(ip, handler.Kind)) Mix(place);
                    break;
                case HandlerKind.RealK or HandlerKind.CompareRealK or HandlerKind.BranchRealK:
                    Mix((long)ip->Real);
                    break;
                case HandlerKind.Math:
                    Mix(ip->D);
                    Name(ForgeLibrary.MathName(ip->Table));
                    break;
                case HandlerKind.SwitchDense or HandlerKind.SwitchSparse:
                    foreach ((long value, int target) in Cases(code, ip, handler.Kind))
                    {
                        Mix(value);
                        Mix(target);
                    }

                    break;
                case HandlerKind.Call or HandlerKind.CallReal or HandlerKind.CallDelegate or HandlerKind.CallDelegateReal:
                    var site = (ForgeCallSite*)ip->Table;
                    Mix(ip->D);

                    // A call of the function itself is compiled as one
                    Mix(site->Callee == null ? 0 : site->Callee == callee ? 2 : 1);
                    Mix(site->ArgumentCount);
                    for (int k = 0; k < site->ArgumentCount; k++) Mix(ForgeCallSite.Arguments(site)[k]);
                    break;
                default:
                    Mix(ip->D);
                    break;
            }
        }

        Span<byte> made = stackalloc byte[32];
        SHA256.HashData(MemoryMarshal.AsBytes(CollectionsMarshal.AsSpan(said)), made);
        return new UInt128(BitConverter.ToUInt64(made), BitConverter.ToUInt64(made[8..]));
    }

    /// <summary>A switch's cases and the instruction each goes to, as its table says them.</summary>
    internal static List<(long Value, int Target)> Cases(ForgeInstruction* code, ForgeInstruction* ip, HandlerKind kind)
    {
        var cases = new List<(long, int)>();
        long* table = ip->Table;
        if (kind == HandlerKind.SwitchDense)
        {
            for (long at = 0; at < table[1]; at++)
            {
                var target = (ForgeInstruction*)table[2 + at];
                if (target != ip->NotTaken) cases.Add((table[0] + at, (int)(target - code)));
            }
        }
        else
        {
            for (long at = 0; at < table[0]; at++)
            {
                cases.Add((table[1 + (at * 2)], (int)((ForgeInstruction*)table[2 + (at * 2)] - code)));
            }
        }

        return cases;
    }

    /// <summary>Whether a call of a method the runtime also has (its instruction's site) is for its handler: the receiver's
    /// class has one of its own, or there is no receiver.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Overrides(ForgeInstruction* ip, long receiver)
    {
        if (receiver == 0) return true;
        ulong header = *(ulong*)receiver;
        return Sweeper.KindOf(header) == Sweeper.KindObject && OverridesOf((ForgeCallSite*)ip->Table, (uint)header);
    }

    private static bool OverridesOf(ForgeCallSite* site, uint type)
        => type < (uint)site->TargetCount && site->Targets[type] != null;

    /// <summary>Two strings the same text (or both null).</summary>
    public static long SameText(long left, long right) => ForgeStringOps.Same((ulong*)left, (ulong*)right) ? 1 : 0;

    /// <summary>Two strings not the same text.</summary>
    public static long OtherText(long left, long right) => ForgeStringOps.Same((ulong*)left, (ulong*)right) ? 0 : 1;

    /// <summary>Two references equal: strings by their text, boxes by their value.</summary>
    public static long SameValue(long left, long right) => ForgeStringOps.SameValue((ulong*)left, (ulong*)right) ? 1 : 0;

    /// <summary>The hash of a reference: a string's of its text, a box's of its value.</summary>
    public static long HashOf(long value) => ForgeStringOps.HashOf((ulong*)value);

    /// <summary>The hash of a whole number.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long HashOfNumber(long value) => value.GetHashCode();

    /// <summary>Runs the rest of a function as instructions, from one its compiled code does not go on from.</summary>
    public static void Resume(ForgeInstruction* ip, ulong* f)
    {
        while (ip != null) ip = ip->Handler(ip, f);
    }

    /// <summary>Counts turns of a loop, or a call, against the script's time.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Charge(ForgeContext* x, ForgeCallee* t, int ticks)
    {
        x->Countdown -= ticks;
        if (x->Countdown <= 0) ForgeLimits.Look(x, t);
    }

    /// <summary>Whether there is room for a call after all, when its frame would not fit or the host's stack has not been
    /// looked at this far down; when not, it has thrown.</summary>
    /// <remarks>The host is asked how much of its stack is left, and not again until calls have gone a part of that
    /// further down.</remarks>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static bool Deeper(ForgeContext* x, ForgeCallee* t, ulong* f, int words)
    {
        if (f + words <= x->End && RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            byte here;
            x->RoomTo = (nuint)(&here) - (16 * 1024);
            return true;
        }

        // Thrown in a frame with nothing in it, which there is always room for
        int exceptionWord = ForgeStack.ExceptionWord;
        ForgeCallee empty = *t;
        empty.FrameWords = ForgeStack.FirstParameter;
        empty.ReferenceWords = &exceptionWord;
        empty.ReferenceCount = 1;
        new Span<ulong>(f, ForgeStack.FirstParameter).Clear();
        f[ForgeStack.ContextWord] = (ulong)x;
        f[ForgeStack.CalleeWord] = (ulong)(&empty);
        x->Threw = ForgeExceptions.Make(f, "System.StackOverflowException", "calls nested too deep");
        return false;
    }

    /// <summary>The frame of a function that keeps nothing in one, for a handler to run in.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Frame(ForgeContext* x, ForgeCallee* t, ulong* f)
    {
        ForgeStack.Enter(t, f);
        f[ForgeStack.ContextWord] = (ulong)x;
        for (int i = 0; i < t->ReferenceCount; i++) f[t->ReferenceWords[i]] = 0;
    }

    /// <summary>Leaves a function from its frame: what it gave back, or what it threw.</summary>
    public static long Out(ForgeContext* x, ulong* f)
    {
        x->Threw = (ulong*)f[1];
        return (long)f[0];
    }

    /// <summary>An instruction left to its handler, which raises why, and out of the function: up to three operands,
    /// their words packed sixteen bits each (0: none).</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static long Fault(ForgeContext* x, ForgeCallee* t, ulong* f, int at, long words, ulong a, ulong b, ulong d)
    {
        if ((ushort)words != 0) f[(ushort)words] = a;
        if ((ushort)(words >> 16) != 0) f[(ushort)(words >> 16)] = b;
        if ((ushort)(words >> 32) != 0) f[(ushort)(words >> 32)] = d;
        ForgeInstruction* ip = t->Code + at;
        ip->Handler(ip, f);
        return Out(x, f);
    }

    /// <summary><see cref="Fault"/> for a function without a frame, which gets one first.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static long FaultOut(ForgeContext* x, ForgeCallee* t, ulong* f, int at, long words, ulong a, ulong b, ulong d)
    {
        Frame(x, t, f);
        return Fault(x, t, f, at, words, a, b, d);
    }

    /// <summary>What was called threw, and this frame catches it.</summary>
    public static void Caught(ForgeContext* x, ulong* f)
    {
        f[ForgeStack.ExceptionWord] = (ulong)x->Threw;
        x->Threw = null;
    }

    /// <summary>Where the values of the struct an instruction copies to or from the frame are in memory.</summary>
    internal static ReadOnlySpan<int> Places(ForgeInstruction* ip, HandlerKind kind)
        => new(ip->Table, kind == HandlerKind.LoadWords ? ip->D : ip->C);

    /// <summary>What an address points at: a whole word, or, when it says so, what takes less.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static float SingleAt(long address)
        => (address & (long)ForgeCells.Narrow) != 0 ? *(float*)(address & ~(long)ForgeCells.Narrow) : (float)*(double*)address;

    /// <inheritdoc cref="SingleAt"/>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long IntAt(long address)
        => (address & (long)ForgeCells.Narrow) != 0 ? *(int*)(address & ~(long)ForgeCells.Narrow) : *(long*)address;

    /// <inheritdoc cref="SingleAt"/>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long ByteAt(long address)
        => (address & (long)ForgeCells.Narrow) != 0 ? *(byte*)(address & ~(long)ForgeCells.Narrow) : *(long*)address;

    /// <summary>A value put where an address points.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PutAt(long address, float value)
    {
        if ((address & (long)ForgeCells.Narrow) != 0) *(float*)(address & ~(long)ForgeCells.Narrow) = value;
        else *(double*)address = value;
    }

    /// <inheritdoc cref="PutAt(long, float)"/>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PutAt(long address, int value)
    {
        if ((address & (long)ForgeCells.Narrow) != 0) *(int*)(address & ~(long)ForgeCells.Narrow) = value;
        else *(long*)address = value;
    }

    /// <inheritdoc cref="PutAt(long, float)"/>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PutAt(long address, byte value)
    {
        if ((address & (long)ForgeCells.Narrow) != 0) *(byte*)(address & ~(long)ForgeCells.Narrow) = value;
        else *(long*)address = value;
    }

    /// <summary>A struct's bytes copied into another of its class.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void MoveBytes(long into, long from, int bytes) => ForgeStructs.Move((ulong*)into, (ulong*)from, bytes);

    /// <summary>A new object: its words (header counted) and its class's id.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long Allocate(ulong* f, int words, int classId)
        => (long)Sweeper.Allocate(f, words, Sweeper.Header(Sweeper.KindObject, (ulong)classId));

    /// <summary>A new array of a length already known to be one; <paramref name="info"/> says what it holds.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long AllocateArray(ulong* f, long length, int size, int info)
    {
        ulong* block = Sweeper.Allocate(f, 2 + (((length * size) + 7) / 8), Sweeper.Header(Sweeper.KindArray, (uint)info));
        block[1] = (ulong)length;
        return (long)block;
    }

    /// <summary>A real as an integer, as Forge converts one.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long RealToInt(double real) => Runtime.IntegerConversion.FromReal(real);
}
