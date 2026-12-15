#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Semantics;

/// <summary>Host objects on Forge: a host's object a script holds, calls and hands back.</summary>
/// <remarks>
/// <para>
/// A host object is a block of its own kind on Sweeper, <c>[header][slot]</c>, its slot an entry in a
/// table of the objects scripts hold. The same object always gets the same block, so two handed over
/// compare equal as references, and a script that changes it through its members changes the host's
/// object: nothing is copied.
/// </para>
/// <para>
/// The table holds an object for as long as its block lives: when Sweeper frees the block, the slot is
/// let go, and the host's collector is free to take the object when nothing else holds it.
/// </para>
/// </remarks>
internal static unsafe class ForgeForeign
{
    private static readonly List<object?> Objects = [null];
    private static readonly Stack<int> FreeSlots = [];
    private static readonly Dictionary<object, nint> Blocks = new(ReferenceEqualityComparer.Instance);

    /// <summary>How many host objects scripts hold.</summary>
    public static int Held => Blocks.Count;

    /// <summary>The block standing for a host object (the one it already has, or a new one); null for null.</summary>
    public static ulong* Of(ulong* f, object? target, TypeSymbol? type = null)
    {
        if (target is null)
        {
            return null;
        }

        uint typeId = type is null ? 0 : (uint)(f != null && ForgeModule.Of(((ForgeCallee*)f[ForgeStack.CalleeWord])->Module) is { } module
            ? module.TypeId(type) : ForgeTypes.Id(type));
        if (Blocks.TryGetValue(target, out nint existing))
        {
            var known = (ulong*)existing;
            if (typeId != 0 && (uint)*known == 0) *known |= typeId;
            return known;
        }

        ulong* block = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindForeign, typeId));
        int slot;
        if (FreeSlots.Count > 0)
        {
            slot = FreeSlots.Pop();
            Objects[slot] = target;
        }
        else
        {
            slot = Objects.Count;
            Objects.Add(target);
        }

        block[1] = (ulong)slot;
        Blocks[target] = (nint)block;
        return block;
    }

    /// <summary>The host object a block stands for.</summary>
    public static object? Target(ulong* block) => Objects[(int)block[1]];

    /// <summary>A collection's marking is over: every block it did not reach lets its object go (the
    /// cell itself is freed when its page is swept, later).</summary>
    public static void ReleaseUnmarked()
    {
        List<nint>? dead = null;
        foreach (nint block in Blocks.Values)
        {
            if ((*(ulong*)block & Sweeper.MarkBit) == 0)
            {
                (dead ??= []).Add(block);
            }
        }

        if (dead is null)
        {
            return;
        }

        foreach (nint block in dead)
        {
            Release((ulong*)block);

            // Slot 0 is no object's: nothing to let go again
            ((ulong*)block)[1] = 0;
        }
    }

    /// <summary>A block Sweeper frees: its object let go.</summary>
    public static void Release(ulong* block)
    {
        int slot = (int)block[1];
        if (Objects[slot] is { } target)
        {
            Blocks.Remove(target);
            Objects[slot] = null;
            FreeSlots.Push(slot);
        }
    }
}
