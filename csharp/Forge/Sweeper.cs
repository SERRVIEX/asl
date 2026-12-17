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
/// Small blocks come from pages of one size each, aligned to what they take: an allocation takes the next cell of that size's run of
/// free ones, side by side and cleared together. Large ones are allocated alone.
/// </para>
/// <para>
/// The collector is a precise mark and sweep that never moves anything. Its roots are the frames on
/// Forge's stack — each function says which of its words hold references (ForgeCallee.ReferenceWords) —
/// and the static fields of every module. What a frame holds may point inside a block (a struct in an object's or an
/// array's own words, a field handed out by address): the page it is on, or the large block it is in, says which. A
/// word of the heap never does. It runs when enough has been allocated since the last time,
/// from the allocation that tips it over, before that allocation is made.
/// </para>
/// <para>
/// The sweep is lazy, as Go's and Boehm's are: a collection marks, counts what it reached (a small
/// block's size class rides in its header) and sweeps only the large blocks; a page of small ones is
/// swept a run at a time, by the allocation that needs the next one. A pause is the mark,
/// and the sweep is spread over the allocations after it, on cells about to be used anyway.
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

    /// <summary>An array whose elements are plain structs, each its words and nothing more: how many is the array's width.</summary>
    public const ulong ArrayOfStructs = 1UL << 9;

    private const int PageShift = 14;
    private const int PageBytes = 1 << PageShift;
    private const int LargestCellWords = 256;
    private const long LargeKeptLimit = 64L << 20;
    private const long LargestKept = 16L << 20;
    private static readonly int[] CellWords = [2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 48, 64, 96, 128, 192, 256];
    private static readonly byte[] ClassOfWords = MakeClasses();
    private static readonly List<nint>[] Pages = [.. CellWords.Select(_ => new List<nint>())];
    private static readonly State* Heap = MakeState();

    // Every page by its address, open addressing: the page's number (0 for none), and its size class. What finds the block
    // an address is inside
    private static nint* _pageKeys = (nint*)NativeMemory.AllocZeroed(256 * (nuint)sizeof(nint));
    private static byte* _pageSizes = (byte*)NativeMemory.AllocZeroed(256);
    private static int _pageRoom = 256;
    private static int _pageCount;

    // The large blocks in order of address, made by the first mark of a collection that asks
    private static long[] _largeStarts = [];
    private static long[] _largeEnds = [];
    private static int _largeSorted = -1;
    private static readonly List<(nint Block, long Bytes, long Room)> Large = [];

    // Large blocks a collection freed, kept by size (sixteen buckets per doubling) for the next ones: a
    // frame that makes the same big lists every time takes them back instead of asking the system for
    // fresh, faulting pages; up to LargeKeptLimit bytes
    private static readonly Dictionary<long, Stack<nint>> LargeKept = [];
    private static readonly List<(nint Words, nint References, int Count)> StaticRoots = [];
    private static readonly List<nint> EmbeddedMarks = [];
    private static long _largeKeptBytes;
    private static long _allocated;
    private static long _total;
    private static long _threshold = 16 << 20;

    private static long? _forcedThreshold;

    /// <summary>How many collections have run.</summary>
    public static int Collections { get; private set; }

    /// <summary>Bytes held after the last collection.</summary>
    public static long Live { get; private set; }

    /// <summary>Every byte allocated since the process started.</summary>
    public static long Allocated => _total + _allocated + Heap->BudgetGiven - Heap->Budget;

    /// <summary>How many heap allocations scripts have made, including arrays allocated as one slab.</summary>
    public static long Allocations => Heap->Allocations;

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
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Allocate(ulong* frame, long words, ulong header)
    {
        if (words > LargestCellWords) return AllocateLarge(frame, words, header);
        int size = ClassOfWords[words];
        return Small(Heap, frame, OwnerOf(frame), words * sizeof(ulong), size, header | (ulong)(size + 1) << ClassShift);
    }

    /// <summary>Whose a block is: the script whose code is running, counted against its limit and everyone's.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int OwnerOf(ulong* frame)
        => frame != null && frame[ForgeStack.CalleeWord] != 0 ? ((ForgeCallee*)frame[ForgeStack.CalleeWord])->Owner : 0;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static ulong* Small(State* heap, ulong* frame, int owner, long bytes, int size, ulong header)
    {
        if (owner == heap->BudgetOwner && bytes <= heap->Budget)
        {
            heap->Budget -= bytes;
        }
        else
        {
            Spend(frame, owner, bytes);
        }

        heap->Allocations++;
        Run* run = (Run*)heap->Runs + size;
        ulong* block = run->Next;
        if (block == run->End) block = Refill(run, size);
        run->Next = block + run->Cell;
        block[0] = header | (ulong)owner << OwnerShift;
        return block;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static ulong* AllocateLarge(ulong* frame, long words, ulong header)
    {
        long bytes = words * sizeof(ulong);
        int owner = OwnerOf(frame);
        if (owner == Heap->BudgetOwner && bytes <= Heap->Budget)
        {
            Heap->Budget -= bytes;
        }
        else
        {
            Spend(frame, owner, bytes);
        }

        Heap->Allocations++;
        ulong* block;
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
        block[0] = header | (ulong)owner << OwnerShift;
        return block;
    }

    /// <summary>Drops the budget (a limit or the threshold changed): the next allocation works it out again.</summary>
    public static void Rebudget()
    {
        long spent = Heap->BudgetGiven - Heap->Budget;
        _allocated += spent;
        if (Heap->BudgetOwner >= 0)
        {
            ForgeLimits.Spent(Heap->BudgetOwner, spent);
        }

        Heap->BudgetOwner = -1;
        Heap->Budget = 0;
        Heap->BudgetGiven = 0;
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

        // What the last one left unswept, finished first: its marks cleared before these are made
        State* heap = Heap;
        for (int size = 0; size < CellWords.Length; size++)
        {
            FinishSweep((Run*)heap->Runs + size, size);
        }

        // Nothing left over from a collection something interrupted
        heap->Marks = 0;
        heap->Marked = 0;
        heap->KeptBytes = 0;
        _largeSorted = -1;
        ForgeLimits.Recount();

        // The frames: from the bottom of the stack up to the one allocating, each right after the last
        if (frame != null)
        {
            for (ulong* at = ForgeStack.Base; at <= frame;)
            {
                var callee = (ForgeCallee*)at[ForgeStack.CalleeWord];
                for (int i = 0; i < callee->ReferenceCount; i++)
                {
                    MarkHeld(heap, at[callee->ReferenceWords[i]]);
                }

                at += callee->FrameWords;
            }
        }

        foreach (nint held in ForgeRoots.All())
        {
            MarkHeld(heap, (ulong)held);
        }

        foreach (nint held in ForgeProperties.Roots) Mark(heap, (ulong)held);

        foreach (nint held in ForgeTemporaries.All)
        {
            MarkHeld(heap, (ulong)held);
        }

        foreach ((nint words, nint references, int count) in StaticRoots)
        {
            for (int i = 0; i < count; i++)
            {
                Mark(heap, ((ulong*)words)[((int*)references)[i]]);
            }
        }

        ForgeJSONObjects.ShapeSweep? shapes = collectShapes ? ForgeJSONObjects.BeginShapeSweep() : null;
        Drain(heap, shapes);
        Counted(heap);
        shapes?.Finish();

        // Embedded headers are not swept separately: their owner's allocation is. Clear their marks
        // now, while every owner reached through an interior pointer is still known live.
        foreach (nint marked in EmbeddedMarks) *(ulong*)marked &= ~MarkBit;
        EmbeddedMarks.Clear();

        // A host object's block not reached lets its object go now, not when its page is swept: until
        // then the host could hand the same object in again and be given the dead block
        ForgeForeign.ReleaseUnmarked();
        Live = heap->Marked + SweepLarge();
        for (int size = 0; size < CellWords.Length; size++)
        {
            Run* run = (Run*)heap->Runs + size;
            run->Next = run->End = null;
            run->Page = run->At = 0;
        }

        PeakLive = Math.Max(PeakLive, Live);
        _total += _allocated;
        _allocated = 0;
        _threshold = Math.Max(16L << 20, Live * 2);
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
        _allocated += bytes;
        Heap->BudgetOwner = owner;
        Heap->Budget = Heap->BudgetGiven = Math.Max(room, 0);
    }

    // Marks the block a frame's word points at, or inside. What points at none (a struct kept in a frame, a static, a
    // string constant) keeps nothing alive
    private static void MarkHeld(State* heap, ulong word)
    {
        word &= ~ForgeCells.Narrow;
        if (word == 0) return;
        nint page = (nint)(word >> PageShift);
        int at = SlotOf(page);
        while (_pageKeys[at] != 0 && _pageKeys[at] != page) at = (at + 1) & (_pageRoom - 1);
        ulong* block;
        if (_pageKeys[at] == page)
        {
            Run* run = (Run*)heap->Runs + _pageSizes[at];
            uint cell = (uint)(word & (PageBytes - 1)) / sizeof(ulong) / (uint)run->Cell;
            if (cell >= (uint)run->Cells) return;
            block = (ulong*)(page << PageShift) + cell * (uint)run->Cell;
        }
        else
        {
            block = LargeHolding(word);
        }

        if (block != null && *block != 0) Mark(heap, (ulong)block);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int SlotOf(nint page) => (int)(((ulong)page * 0x9E3779B97F4A7C15UL) >> 32) & (_pageRoom - 1);

    private static ulong* LargeHolding(ulong word)
    {
        if (_largeSorted < 0)
        {
            _largeSorted = Large.Count;
            if (_largeStarts.Length < Large.Count)
            {
                _largeStarts = new long[Large.Count * 2];
                _largeEnds = new long[Large.Count * 2];
            }

            for (int i = 0; i < Large.Count; i++)
            {
                _largeStarts[i] = Large[i].Block;
                _largeEnds[i] = Large[i].Block + (nint)Large[i].Bytes;
            }

            Array.Sort(_largeStarts, _largeEnds, 0, _largeSorted);
        }

        int low = 0, high = _largeSorted;
        while (low < high)
        {
            int middle = (low + high) >> 1;
            if ((ulong)_largeStarts[middle] <= word) low = middle + 1;
            else high = middle;
        }

        return low > 0 && word < (ulong)_largeEnds[low - 1] ? (ulong*)_largeStarts[low - 1] : null;
    }

    // A new page, findable by any address in it
    private static ulong* MakePage(int size)
    {
        if (_pageCount * 2 >= _pageRoom)
        {
            nint* keys = _pageKeys;
            byte* sizes = _pageSizes;
            int room = _pageRoom;
            _pageRoom = room * 2;
            _pageKeys = (nint*)NativeMemory.AllocZeroed((nuint)_pageRoom, (nuint)sizeof(nint));
            _pageSizes = (byte*)NativeMemory.AllocZeroed((nuint)_pageRoom);
            for (int i = 0; i < room; i++)
            {
                if (keys[i] != 0) Put(keys[i], sizes[i]);
            }

            NativeMemory.Free(keys);
            NativeMemory.Free(sizes);
        }

        void* made = NativeMemory.AlignedAlloc(PageBytes, PageBytes);
        NativeMemory.Clear(made, PageBytes);
        Put((nint)made >> PageShift, (byte)size);
        _pageCount++;
        return (ulong*)made;

        static void Put(nint page, byte size)
        {
            int at = SlotOf(page);
            while (_pageKeys[at] != 0) at = (at + 1) & (_pageRoom - 1);
            _pageKeys[at] = page;
            _pageSizes[at] = size;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Mark(State* heap, ulong word)
    {
        var block = (ulong*)word;
        if (block == null) return;
        ulong header = *block;
        if ((header & (MarkBit | ImmortalBit)) != 0) return;
        if ((header & EmbeddedBit) != 0)
        {
            MarkEmbedded(heap, block);
            return;
        }

        *block = header | MarkBit;
        int size = (int)(header >> ClassShift) & 31;
        if (size != 0)
        {
            long bytes = ((Run*)heap->Runs)[size - 1].Cell * sizeof(ulong);
            int owner = (int)(header >> OwnerShift);
            if (owner != heap->KeptOwner)
            {
                Counted(heap);
                heap->KeptOwner = owner;
            }

            heap->KeptBytes += bytes;
        }

        Push(heap, block);
    }

    // A struct with a header of its own inside another block: it keeps the whole block alive, and is scanned as any
    // object is without being counted as an allocation.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void MarkEmbedded(State* heap, ulong* block)
    {
        Mark(heap, block[-1]);
        *block |= MarkBit;
        EmbeddedMarks.Add((nint)block);
        Push(heap, block);
    }

    // What was marked of one owner's, counted as its own (blocks of one owner come together)
    private static void Counted(State* heap)
    {
        if (heap->KeptBytes == 0) return;
        heap->Marked += heap->KeptBytes;
        ForgeLimits.Kept(heap->KeptOwner, heap->KeptBytes);
        heap->KeptBytes = 0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Push(State* heap, ulong* block)
    {
        if (heap->Marks == heap->MarkRoom) GrowMarks(heap);
        heap->MarkStack[heap->Marks++] = (nint)block;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void GrowMarks(State* heap)
    {
        heap->MarkRoom = Math.Max(1024, heap->MarkRoom * 2);
        heap->MarkStack = (nint*)NativeMemory.Realloc(heap->MarkStack, (nuint)(heap->MarkRoom * sizeof(nint)));
    }

    // Follows the references of everything marked, until nothing new is
    private static void Drain(State* heap, ForgeJSONObjects.ShapeSweep? shapes)
    {
        while (heap->Marks > 0)
        {
            var block = (ulong*)heap->MarkStack[--heap->Marks];
            ulong header = *block;
            if ((header & PropertiesBit) != 0) Mark(heap, (ulong)ForgeProperties.Storage(block));
            switch (KindOf(header))
            {
                case KindObject:
                    {
                        int id = (int)(header & 0xFFFFFFFF);
                        shapes?.Mark(ForgeTypes.TypeOf(id));
                        ForgeTypeInfo* info = ForgeTypes.Infos + id;
                        int* words = info->ReferenceWords;
                        for (int* end = words + info->ReferenceCount; words < end; words++)
                        {
                            Mark(heap, block[*words]);
                        }

                        break;
                    }

                // A delegate: its target is a reference, its callee is code
                case KindDelegate:
                    Mark(heap, block[1]);
                    break;

                case KindArray when (header & ArrayOfStructs) != 0:
                    {
                        shapes?.Mark(ForgeArrays.DeclaredElement(header));
                        ForgeTypeInfo* info = ForgeTypes.Infos + ForgeArrays.StructOf(header);
                        int count = info->ReferenceCount;
                        if (count == 0) break;
                        int* words = info->ReferenceWords;

                        // (A struct with a reference in it takes whole words)
                        long stride = info->Bytes / sizeof(ulong);
                        ulong* element = block + 1;
                        for (long left = (long)block[1]; left > 0; left--, element += stride)
                        {
                            for (int i = 0; i < count; i++) Mark(heap, element[words[i]]);
                        }

                        break;
                    }

                case KindArray when (header & ArrayOfReferences) != 0:
                    {
                        shapes?.Mark(ForgeArrays.DeclaredElement(header));
                        long length = (long)block[1];
                        for (long i = 0; i < length; i++)
                        {
                            Mark(heap, block[2 + i]);
                        }

                        break;
                    }
            }
        }
    }

    // The next run of free cells of a size, cleared: from the pages the last collection left unswept, a run at a time,
    // else a new page, all of it free
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static ulong* Refill(Run* run, int size)
    {
        List<nint> pages = Pages[size];
        int cell = run->Cell;
        while (run->Page < pages.Count)
        {
            var start = (ulong*)pages[run->Page];
            ulong* end = start + run->Cells * cell;
            ulong* at = start + run->At * cell;

            // The cells reached are kept, unmarked for the next collection
            for (; at < end && (*at & MarkBit) != 0; at += cell) *at &= ~MarkBit;
            ulong* free = at;
            for (; at < end && (*at & MarkBit) == 0; at += cell)
                if ((*at & (PropertiesBit | EmbeddedPropertiesBit)) != 0) ForgeProperties.Forget(at);

            if (at == end)
            {
                run->Page++;
                run->At = 0;
            }
            else
            {
                run->At = (int)((at - start) / cell);
            }

            if (free == at) continue;
            new Span<ulong>(free, (int)(at - free)).Clear();
            run->End = at;
            return run->Next = free;
        }

        ulong* made = MakePage(size);
        pages.Add((nint)made);
        run->Page = pages.Count;
        run->At = 0;
        run->End = made + run->Cells * cell;
        return run->Next = made;
    }

    // The marks the last collection left, cleared on the pages not swept since; what they free is found by the next
    private static void FinishSweep(Run* run, int size)
    {
        List<nint> pages = Pages[size];
        for (; run->Page < pages.Count; run->Page++, run->At = 0)
        {
            var start = (ulong*)pages[run->Page];
            for (int c = run->At; c < run->Cells; c++)
            {
                ulong* block = start + c * run->Cell;
                if ((*block & MarkBit) != 0)
                {
                    *block &= ~MarkBit;
                }
                else if ((*block & (PropertiesBit | EmbeddedPropertiesBit)) != 0)
                {
                    ForgeProperties.Forget(block);
                    *block = 0;
                }
            }
        }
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

            Large[i] = Large[^1];
            Large.RemoveAt(Large.Count - 1);
        }

        return live;
    }

    private static State* MakeState()
    {
        var heap = (State*)NativeMemory.AllocZeroed((nuint)sizeof(State));
        heap->BudgetOwner = -1;
        heap->KeptOwner = -1;
        for (int size = 0; size < CellWords.Length; size++)
        {
            Run* run = (Run*)heap->Runs + size;
            run->Cell = CellWords[size];
            run->Cells = PageBytes / sizeof(ulong) / CellWords[size];
        }

        return heap;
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

    /// <summary>What every allocation touches, kept together.</summary>
    private struct State
    {
        // The budget: bytes one owner may still take before a limit or the next collection could be reached,
        // worked out on the slow path, so the fast one is a single compare; what it has taken is counted
        // against the owner (ForgeLimits) when the budget is worked out again
        public long Budget;
        public long BudgetGiven;
        public int BudgetOwner;

        // What marking counts: the bytes of the owner whose blocks it is meeting, and of all
        public int KeptOwner;
        public long KeptBytes;
        public long Marked;
        public long Allocations;

        public nint* MarkStack;
        public long Marks;
        public long MarkRoom;

        // A Run for each size
        public fixed byte Runs[18 * 32];
    }

    /// <summary>The cells of a size being handed out, and where the sweep goes on when they run out.</summary>
    private struct Run
    {
        public ulong* Next;
        public ulong* End;

        // The next page to sweep and the cell in it; the count of pages when all are swept
        public int Page;
        public int At;

        // Words in a cell, and cells in a page
        public int Cell;
        public int Cells;
    }
}
