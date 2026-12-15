#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

using System.Collections.Concurrent;
using ASL.Runtime;

/// <summary>Forge objects the host holds: roots Sweeper keeps alive for as long as the host has them.</summary>
/// <remarks>
/// the host holds a <see cref="ForgeReference"/>, which holds a slot here; the collector marks every slot in
/// use. The reference gives its slot back when the host lets go of it (its finalizer, on whatever thread the
/// host's collector runs it), and the slot is reused at the next collection.
/// </remarks>
internal static unsafe class ForgeRoots
{
    private static readonly List<nint> Held = [];
    private static readonly List<int> Owners = [];
    private static readonly Stack<int> FreeSlots = [];
    private static readonly ConcurrentQueue<int> Let = new();

    /// <summary>Keeps a block alive; its slot.</summary>
    /// <param name="block">The block.</param>
    /// <param name="owner">The script it came from (its module's owner), or 0: what <see cref="Drop"/> lets go of.</param>
    public static int Hold(ulong* block, int owner = 0)
    {
        Drain();
        if (FreeSlots.Count > 0)
        {
            int slot = FreeSlots.Pop();
            Held[slot] = (nint)block;
            Owners[slot] = owner;
            return slot;
        }

        Held.Add((nint)block);
        Owners.Add(owner);
        return Held.Count - 1;
    }

    /// <summary>Lets go of every block a script handed the host, when the script is gone: its classes are forgotten, and
    /// nothing may mark an object of one. The slots stay taken until their references give them back.</summary>
    public static void Drop(int owner)
    {
        if (owner == 0)
        {
            return;
        }

        for (int slot = 0; slot < Held.Count; slot++)
        {
            if (Owners[slot] == owner)
            {
                Held[slot] = 0;
                Owners[slot] = 0;
            }
        }
    }

    /// <summary>The block a slot keeps.</summary>
    public static ulong* At(int slot) => (ulong*)Held[slot];

    /// <summary>Lets a slot go; safe from any thread.</summary>
    public static void Release(int slot) => Let.Enqueue(slot);

    /// <summary>Every block held, for the collector to mark.</summary>
    public static List<nint> All()
    {
        Drain();
        return Held;
    }

    private static void Drain()
    {
        while (Let.TryDequeue(out int slot))
        {
            Held[slot] = 0;
            Owners[slot] = 0;
            FreeSlots.Push(slot);
        }
    }
}

/// <summary>One of a Forge script's objects (or delegates), held by the host.</summary>
/// <remarks>
/// What a host function is handed for an object of the script's (a struct is copied instead), and what
/// it hands back to give the same object again. Kept alive on Sweeper for as long as the host holds this.
/// </remarks>
internal sealed unsafe class ForgeReference : ScriptObject
{
    private readonly int _slot;
    private readonly ObjectKind _kind;

    /// <inheritdoc/>
    public override ObjectKind Kind => _kind;

    /// <summary>The block.</summary>
    public ulong* Block => ForgeRoots.At(_slot);

    public ForgeReference(ulong* block, int owner = 0)
    {
        _slot = ForgeRoots.Hold(block, owner);
        ulong kind = Sweeper.KindOf(*block);
        _kind = kind == Sweeper.KindDelegate ? ObjectKind.Delegate
            : kind == Sweeper.KindArray ? ObjectKind.Array
            : ObjectKind.Instance;
        int id = (int)(*block & 0xFFFFFFFF);
        Type = kind == Sweeper.KindObject && id > 0 ? ForgeTypes.TypeOf(id) : null;
    }

    ~ForgeReference() => ForgeRoots.Release(_slot);
}
