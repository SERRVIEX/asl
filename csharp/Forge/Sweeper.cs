#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

/// <summary>
/// Sweeper, ASL's own heap and garbage collector: every object, array and string Forge makes, none of
/// them known to the host runtime.
/// </summary>
/// <remarks>
/// <para>
/// Every block starts with a header word: its kind (object, array, string) and what the collector needs
/// to scan it (a class id, or how an array's elements are kept), a mark bit, and a bit for blocks that
/// are never collected (a function's string constants). A reference is the block's address; null is 0.
/// </para>
/// <para>
/// Small blocks come from pages of one size each: an allocation takes a cell off that
/// size's free list, or carves the next one off the current page. Large ones are allocated alone.
/// </para>
/// <para>
/// The collector is a precise mark and sweep that never moves anything. Its roots are the frames on
/// Forge's stack — each function says which of its words hold references (ForgeCallee.ReferenceWords) —
/// and the static fields of every module; it runs when enough has been allocated since the last time,
/// from the allocation that tips it over, before that allocation is made.
/// </para>
/// <para>
/// The sweep is lazy, as Go's and Boehm's are: a collection marks, counts what it reached (a small
/// block's size class rides in its header) and sweeps only the large blocks; each page of small ones is
/// swept when its size runs out of free cells, by the allocation that needs one. A pause is the mark,
/// and the sweep is spread over the allocations after it, on pages about to be used anyway.
/// </para>
/// </remarks>
internal static unsafe class Sweeper
{
    public const ulong KindObject = 1;
    public const ulong KindArray = 2;
    public const ulong KindString = 3;
    public const ulong KindBox = 4;
    public const ulong KindDelegate = 5;
    public const ulong KindForeign = 8;
    /// <summary>A struct header inside another allocation; its preceding word points to that owner.</summary>
    public const ulong EmbeddedBit = 1UL << 39;
    /// <summary>An allocation whose embedded structs have dynamic property storage to release with it.</summary>
    public const ulong EmbeddedPropertiesBit = 1UL << 38;
    public const ulong MarkBit = 1UL << 40;
    public const ulong ImmortalBit = 1UL << 41;
    public const ulong PropertiesBit = 1UL << 42;

    // A small block's size class (plus one; 0 for a large block), in the five bits above PropertiesBit:
    // what marking counts it as
    private const int ClassShift = 43;

    /// <summary>Where a block's owner (the script that made it, ForgeLimits) sits in its header: the top
    /// 16 bits, which nothing else uses.</summary>
    public const int OwnerShift = 48;

    // An array's info: how wide its elements are, and whether they are references
    public const ulong ArrayOfReferences = 1UL << 8;

    private const int PageBytes = 16 * 1024;
    private const int LargestCellWords = 256;
    private const long LargeKeptLimit = 64L << 20;
    private const long LargestKept = 16L << 20;
    private static readonly int[] CellWords = [2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 48, 64, 96, 128, 192, 256];
    private static readonly byte[] ClassOfWords = MakeClasses();
    private static readonly ulong*[] Free = new ulong*[CellWords.Length];
    private static readonly Page?[] Current = new Page?[CellWords.Length];

    // For each size, the first of its pages the last collection left unswept (all of them when it is the count)
    private static readonly int[] Unswept = new int[CellWords.Length];
    private static readonly List<Page>[] Pages = [.. CellWords.Select(_ => new List<Page>())];
    private static readonly List<(nint Block, long Bytes, long Room)> Large = [];

    // Large blocks a collection freed, kept by size (sixteen buckets per doubling) for the next ones: a
    // frame that makes the same big lists every time takes them back instead of asking the system for
    // fresh, faulting pages; up to LargeKeptLimit bytes
    private static readonly Dictionary<long, Stack<nint>> LargeKept = [];
    private static readonly List<(nint Words, nint References, int Count)> StaticRoots = [];
    private static readonly List<nint> MarkStack = [];
    private static readonly List<nint> EmbeddedMarks = [];
    private static long _largeKeptBytes;
    private static long _allocated;
    private static long _marked;
    private static long _total;
    private static long _threshold = 8 << 20;

    // The budget: bytes one owner may still take before a limit or the next collection could be reached,
    // worked out on the slow path, so the fast one is a single compare; what it has taken is counted
    // against the owner (ForgeLimits) when the budget is worked out again
    private static int _budgetOwner = -1;
    private static long _budget;
    private static long _budgetGiven;
    private static long? _forcedThreshold;

    /// <summary>How many collections have run.</summary>
    public static int Collections { get; private set; }

    /// <summary>Bytes held after the last collection.</summary>
    public static long Live { get; private set; }

    /// <summary>Every byte allocated since the process started.</summary>
    public static long Allocated => _total + _allocated;

    /// <summary>How many heap allocations scripts have made, including arrays allocated as one slab.</summary>
    public static long Allocations { get; private set; }

    /// <summary>The most bytes held after any collection.</summary>
    public static long PeakLive { get; private set; }

    /// <summary>The largest immediately reusable large block, or zero; for heap diagnostics.</summary>
    internal static long LargestCachedLargeRoom
    {
        get
        {
            long largest = 0;
            foreach ((long room, Stack<nint> blocks) in LargeKept)
                if (blocks.Count != 0) largest = Math.Max(largest, room);
            return largest;
        }
    }

    // Sixteen equal buckets between successive powers of two keep slack below 1/16 of the
    // request. In particular, an array header must not double a power-of-two payload's room.
    // Oversized blocks still have exact room and are never cached, as before.
    internal static long LargeRoom(long bytes)
    {
        if (bytes > LargestKept) return bytes;
        long quantum = (long)System.Numerics.BitOperations.RoundUpToPowerOf2((ulong)bytes) >> 5;
        return (bytes + quantum - 1) & -quantum;
    }

    /// <summary>For tests: collect after this many bytes instead of the usual threshold.</summary>
    public static long? ForcedThreshold
    {
        get => _forcedThreshold;
        set
        {
            Rebudget();
            _forcedThreshold = value;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong Header(ulong kind, ulong info) => (kind << 32) | info;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong KindOf(ulong header) => (header >> 32) & 0x3F;

    /// <summary>A zeroed block of this many words, its header written; may collect first.</summary>
    /// <param name="frame">The frame allocating: the innermost one, where the walk of the stack ends.</param>
    /// <param name="words">Its size in words, the header included.</param>
    /// <param name="header">Its header.</param>
    public static ulong* Allocate(ulong* frame, long words, ulong header)
    {
        long bytes = words * sizeof(ulong);

        // Whose it is: the script whose code is running, counted against its limit and everyone's
        int owner = frame != null && frame[ForgeStack.CalleeWord] != 0 ? ((ForgeCallee*)frame[ForgeStack.CalleeWord])->Owner : 0;
        if (owner == _budgetOwner && bytes <= _budget)
        {
            _budget -= bytes;
        }
        else
        {
            Spend(frame, owner, bytes);
        }

        header |= (ulong)owner << OwnerShift;

        _allocated += bytes;
        Allocations++;
        ulong* block;
        if (words <= LargestCellWords)
        {
            int size = ClassOfWords[words];
            header |= (ulong)(size + 1) << ClassShift;
            block = Free[size];
            if (block == null)
            {
                block = Refill(size);
            }

            if (block != null)
            {
                Free[size] = (ulong*)block[1];
                int cell = CellWords[size];
                for (int i = 0; i < cell; i++)
                {
                    block[i] = 0;
                }
            }
            else
            {
                block = Carve(size);
            }
        }
        else
        {
            long rounded = LargeRoom(bytes);
            if (LargeKept.TryGetValue(rounded, out Stack<nint>? kept) && kept.Count > 0)
            {
                block = (ulong*)kept.Pop();
                _largeKeptBytes -= rounded;
                new Span<byte>(block, (int)rounded).Clear();
            }
            else
            {
                block = (ulong*)NativeMemory.AllocZeroed((nuint)rounded);
            }

            Large.Add(((nint)block, bytes, rounded));
        }

        block[0] = header;
        return block;
    }

    /// <summary>Drops the budget (a limit or the threshold changed): the next allocation works it out again.</summary>
    public static void Rebudget()
    {
        if (_budgetOwner >= 0)
        {
            ForgeLimits.Spent(_budgetOwner, _budgetGiven - _budget);
        }

        _budgetOwner = -1;
        _budget = 0;
        _budgetGiven = 0;
    }

    /// <summary>Statics to treat as roots: their words, and which of them hold references.</summary>
    public static void AddRoots(ulong* words, int* references, int count)
    {
        if (count > 0)
        {
            StaticRoots.Add(((nint)words, (nint)references, count));
        }
    }

    /// <summary>Statics no longer to treat as roots (their module is gone).</summary>
    public static void RemoveRoots(ulong* words) => StaticRoots.RemoveAll(r => r.Words == (nint)words);

    /// <summary>Marks everything reachable from the roots and frees the rest.</summary>
    /// <param name="frame">The innermost frame on Forge's stack, or null when no run is in progress.</param>
    /// <param name="collectShapes">Also trace generated types at a safe boundary between documents.</param>
    public static void Collect(ulong* frame, bool collectShapes = false)
    {
        Rebudget();
        Collections++;

        // What the last one left unswept, swept first: its marks cleared before these are made
        for (int size = 0; size < CellWords.Length; size++)
        {
            while (Unswept[size] < Pages[size].Count)
            {
                SweepPage(Pages[size][Unswept[size]++], size);
            }
        }

        // Nothing left over from a collection something interrupted
        MarkStack.Clear();
        ForgeLimits.Recount();
        _marked = 0;

        // The frames: from the bottom of the stack up to the one allocating, each right after the last
        if (frame != null)
        {
            for (ulong* at = ForgeStack.Base; at <= frame;)
            {
                var callee = (ForgeCallee*)at[ForgeStack.CalleeWord];
                for (int i = 0; i < callee->ReferenceCount; i++)
                {
                    Mark(at[callee->ReferenceWords[i]]);
                }

                at += callee->FrameWords;
            }
        }

        foreach (nint held in ForgeRoots.All())
        {
            Mark((ulong)held);
        }

        foreach (nint held in ForgeProperties.Roots) Mark((ulong)held);

        foreach (nint held in ForgeTemporaries.All)
        {
            Mark((ulong)held);
        }

        foreach ((nint words, nint references, int count) in StaticRoots)
        {
            for (int i = 0; i < count; i++)
            {
                Mark(((ulong*)words)[((int*)references)[i]]);
            }
        }

        ForgeJSONObjects.ShapeSweep? shapes = collectShapes ? ForgeJSONObjects.BeginShapeSweep() : null;
        Drain(shapes);
        shapes?.Finish();

        // Embedded headers are not swept separately: their owner's allocation is. Clear their marks
        // now, while every owner reached through an interior pointer is still known live.
        foreach (nint marked in EmbeddedMarks) *(ulong*)marked &= ~MarkBit;
        EmbeddedMarks.Clear();

        // A host object's block not reached lets its object go now, not when its page is swept: until
        // then the host could hand the same object in again and be given the dead block
        ForgeForeign.ReleaseUnmarked();
        Live = _marked + SweepLarge();
        for (int size = 0; size < CellWords.Length; size++)
        {
            Free[size] = null;
            Unswept[size] = 0;
        }

        PeakLive = Math.Max(PeakLive, Live);
        _total += _allocated;
        _allocated = 0;
        _threshold = Math.Max(8L << 20, Live * 2);
    }

    // The slow path of an allocation: the budget's bytes counted, the limits and the threshold looked at
    // (collecting first when one is reached, as every allocation once did), and a new budget given
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Spend(ulong* frame, int owner, long bytes)
    {
        Rebudget();
        if (ForgeLimits.Over(owner, bytes, Live, _allocated))
        {
            Collect(frame);
            ForgeLimits.StillOver(owner, bytes, Live);
            ForgeLimits.Over(owner, bytes, Live, 0);
        }
        else if (_allocated + bytes > (_forcedThreshold ?? _threshold))
        {
            Collect(frame);
        }

        // What it may take from here before the threshold, everyone's limit or its own could be reached
        long room = (_forcedThreshold ?? _threshold) - (_allocated + bytes);
        room = Math.Min(room, ForgeLimits.HeapLimit - Live - (_allocated + bytes));
        room = Math.Min(room, ForgeLimits.RoomOf(owner));
        _budgetOwner = owner;
        _budget = _budgetGiven = Math.Max(room, 0);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Mark(ulong word)
    {
        var block = (ulong*)word;
        if (block == null || (*block & (MarkBit | ImmortalBit)) != 0)
        {
            return;
        }

        ulong header = *block;
        if ((header & EmbeddedBit) != 0)
        {
            // An element or nested field can be the only root (a ref argument or a host-held value).
            // It keeps the whole slab alive; scan it normally without counting it as an allocation.
            Mark(block[-1]);
            *block = header | MarkBit;
            EmbeddedMarks.Add((nint)block);
            MarkStack.Add((nint)block);
            return;
        }

        *block = header | MarkBit;
        int size = (int)(header >> ClassShift) & 31;
        if (size != 0)
        {
            long bytes = CellWords[size - 1] * sizeof(ulong);
            _marked += bytes;
            ForgeLimits.Kept((int)(header >> OwnerShift), bytes);
        }

        MarkStack.Add((nint)block);
    }

    // Follows the references of everything marked, until nothing new is
    private static void Drain(ForgeJSONObjects.ShapeSweep? shapes)
    {
        while (MarkStack.Count > 0)
        {
            var block = (ulong*)MarkStack[^1];
            MarkStack.RemoveAt(MarkStack.Count - 1);
            ulong header = *block;
            if ((header & PropertiesBit) != 0) Mark((ulong)ForgeProperties.Storage(block));
            switch (KindOf(header))
            {
                case KindObject:
                    {
                        int id = (int)(header & 0xFFFFFFFF);
                        shapes?.Mark(ForgeTypes.TypeOf(id));
                        ForgeTypeInfo* info = ForgeTypes.Infos + id;
                        for (int i = 0; i < info->ReferenceCount; i++)
                        {
                            Mark(block[info->ReferenceWords[i]]);
                        }

                        break;
                    }

                // A delegate: its target is a reference, its callee is code
                case KindDelegate:
                    Mark(block[1]);
                    break;

                case KindArray when (header & ArrayOfReferences) != 0:
                    {
                        shapes?.Mark(ForgeArrays.DeclaredElement(header));
                        long length = (long)block[1];
                        for (long i = 0; i < length; i++)
                        {
                            Mark(block[2 + i]);
                        }

                        break;
                    }
            }
        }
    }

    // An allocation of a size with no free cell: the next page the last collection left unswept is swept,
    // until one gives a cell; null when none is left (a new cell is carved)
    private static ulong* Refill(int size)
    {
        List<Page> pages = Pages[size];
        while (Unswept[size] < pages.Count)
        {
            SweepPage(pages[Unswept[size]++], size);
            if (Free[size] != null)
            {
                return Free[size];
            }
        }

        return null;
    }

    // Frees a page's cells the last marking did not reach and unmarks the ones it did (counted then)
    private static void SweepPage(Page page, int size)
    {
        int cell = CellWords[size];
        ulong* free = Free[size];
        ulong* start = page.Start;
        for (int c = 0; c < page.Used; c++)
        {
            ulong* block = start + (c * cell);
            ulong header = *block;
            if ((header & MarkBit) != 0)
            {
                *block = header & ~MarkBit;
                continue;
            }

            if ((header & (PropertiesBit | EmbeddedPropertiesBit)) != 0)
            {
                ForgeProperties.Forget(block);
            }

            *block = 0;
            block[1] = (ulong)free;
            free = block;
        }

        Free[size] = free;
    }

    // Frees the large blocks not marked and unmarks the rest; answers the bytes those hold
    private static long SweepLarge()
    {
        long live = 0;
        for (int i = Large.Count - 1; i >= 0; i--)
        {
            var block = (ulong*)Large[i].Block;
            if ((*block & MarkBit) != 0)
            {
                *block &= ~MarkBit;
                live += Large[i].Bytes;
                ForgeLimits.Kept((int)(*block >> OwnerShift), Large[i].Bytes);
                continue;
            }

            if ((*block & (PropertiesBit | EmbeddedPropertiesBit)) != 0) ForgeProperties.Forget(block);
            long size = Large[i].Room;
            if (size <= LargestKept && _largeKeptBytes + size <= LargeKeptLimit)
            {
                if (!LargeKept.TryGetValue(size, out Stack<nint>? kept))
                {
                    LargeKept[size] = kept = new Stack<nint>();
                }

                kept.Push((nint)block);
                _largeKeptBytes += size;
            }
            else
            {
                NativeMemory.Free(block);
            }

            Large.RemoveAt(i);
        }

        return live;
    }

    private static ulong* Carve(int size)
    {
        int cell = CellWords[size];
        Page? page = Current[size];
        if (page is null || page.Used == page.Cells)
        {
            page = new Page((ulong*)NativeMemory.AllocZeroed(PageBytes), PageBytes / sizeof(ulong) / cell);
            Pages[size].Add(page);
            Current[size] = page;

            // Carved from only once every page of the size is swept: a new one has nothing to sweep
            Unswept[size] = Pages[size].Count;
        }

        return page.Start + (page.Used++ * cell);
    }

    private static byte[] MakeClasses()
    {
        var classes = new byte[LargestCellWords + 1];
        int size = 0;
        for (int words = 0; words <= LargestCellWords; words++)
        {
            while (CellWords[size] < words)
            {
                size++;
            }

            classes[words] = (byte)size;
        }

        return classes;
    }

    private sealed class Page(ulong* start, int cells)
    {
        public ulong* Start { get; } = start;

        public int Cells { get; } = cells;

        public int Used { get; set; }
    }
}
