#nullable enable
using System;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// Structs and addresses, as the interpreter has them: a struct value has storage of its own,
/// copied field by field when assigned; an address is where a word lives (a frame slot, a field, a
/// static), for <c>ref</c> and <c>out</c> parameters and a struct method's <c>self</c>.
/// </summary>
/// <remarks>
/// <para>
/// A class's struct fields and a struct array's elements are embedded in their owner's allocation.
/// Eligible locals live in the frame; other struct values have their own heap allocation. A copy is of the
/// words, and of the structs inside it into the copy's own (CopyDeep): a value all the way down, so
/// changing a struct inside the copy leaves the original's alone.
/// </para>
/// <para>
/// An address is never a reference the collector follows: it points into a frame, an object or a
/// static block, not at the start of anything the heap made.
/// </para>
/// </remarks>
internal static unsafe class ForgeStructs
{
    /// <summary>A new object and its nested struct fields in one allocation.</summary>
    public static ulong* Make(ulong* f, TypeSymbol type)
    {
        ForgeStructStorage layout = ForgeStructStorage.Of(type);
        ulong* made = Sweeper.Allocate(f, layout.Words, Sweeper.Header(Sweeper.KindObject, (ulong)ForgeTypes.Id(type)));
        layout.Initialize(made, made, embedded: false);
        return made;
    }

    /// <summary>The words of one object copied into another of the same class.</summary>
    public static void Copy(ulong* into, ulong* from)
    {
        int fields = ForgeTypes.Infos[(int)(*from & 0xFFFFFFFF)].Fields;
        for (int i = 1; i <= fields; i++)
        {
            into[i] = from[i];
        }
    }

    // A new object of a class with struct fields (D: its id), the nested ones made with it
    public static ForgeInstruction* NewDeep(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)Make(f, ForgeTypes.TypeOf(ip->D));
        return ip + 1;
    }

    // An array of structs: B its length, D the struct's id; all elements share one allocation.
    public static ForgeInstruction* NewStructArray(ForgeInstruction* ip, ulong* f)
    {
        long length = (long)f[ip->B];
        if (length < 0 || length > int.MaxValue)
        {
            return ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        TypeSymbol element = ForgeTypes.TypeOf(ip->D);
        f[ip->A] = (ulong)MakeArray(f, length, (uint)ip->C, element);
        return ip + 1;
    }

    internal static ulong* MakeArray(ulong* f, long length, ulong info, TypeSymbol element)
    {
        ForgeStructStorage layout = ForgeStructStorage.Of(element);
        // Header + length, an ABI-compatible pointer per element, then owner pointer + storage per element.
        long words = checked(2 + length * (2 + layout.Words));
        ulong* array = Sweeper.Allocate(f, words, Sweeper.Header(Sweeper.KindArray, info));
        array[1] = (ulong)length;
        ulong* next = array + 2 + length;
        for (long i = 0; i < length; i++)
        {
            ulong* value = next + 1;
            layout.Initialize(value, array, embedded: true);
            array[2 + i] = (ulong)value;
            next += 1 + layout.Words;
            if (f != null) ForgeLimits.Tick(f);
        }

        return array;
    }

    // A struct assigned to where an address points (C: the word, when it is a slot of this frame; else
    // B holds the address): into the struct already there when it is of the same class, or a copy put there
    public static ForgeInstruction* StoreAt(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null)
        {
            return ip + 1;
        }

        ulong* at = ip->C >= 0 ? f + ip->C : (ulong*)f[ip->B];
        if (at == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        // A value all the way down: the structs inside it copied into the ones already there, not shared (one shared,
        // `copy.inner.v = 5` changed the struct it was copied from)
        var existing = (ulong*)*at;
        if (existing != null && Sweeper.KindOf(*existing) == Sweeper.KindObject
            && (*existing & 0xFFFFFFFF) == (*from & 0xFFFFFFFF))
        {
            CopyDeep(existing, from);
            return ip + 1;
        }

        ForgeTemporaries.Hold(from);
        ulong* copy = Make(f, ForgeTypes.TypeOf((int)(*from & 0xFFFFFFFF)));
        ForgeTemporaries.Release(1);
        CopyDeep(copy, from);
        *at = (ulong)copy;
        return ip + 1;
    }

    // A struct assigned into a struct object itself (B): its words copied in
    public static ForgeInstruction* StoreInto(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        var into = (ulong*)f[ip->B];
        if (from == null)
        {
            return ip + 1;
        }

        if (into == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        CopyDeep(into, from);
        return ip + 1;
    }

    // A struct local kept in the frame: its block at word C (a header like an object's, then its B fields,
    // zeroed), never collected (the frame's own reference words cover its references); A gets its address,
    // so anything that takes the struct by address reads it where it is. D is its class.
    public static ForgeInstruction* FrameStruct(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = f + ip->C;
        block[0] = Sweeper.ImmortalBit | Sweeper.Header(Sweeper.KindObject, (ulong)ip->D);
        for (int i = 1; i <= ip->B; i++)
        {
            block[i] = 0;
        }

        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // The same for a struct local nothing takes the address of (only its fields are read and written,
    // one by one): compiled code keeps such fields in registers, so it is told apart from FrameStruct
    public static ForgeInstruction* FrameStructLocal(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = f + ip->C;
        block[0] = Sweeper.ImmortalBit | Sweeper.Header(Sweeper.KindObject, (ulong)ip->D);
        for (int i = 1; i <= ip->B; i++)
        {
            block[i] = 0;
        }

        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // A struct put into an `any` (A, from the struct B points at): a copy of its own on the heap, the structs inside it
    // copied too, so changing the struct afterwards does not change what the `any` holds. It is an object of the
    // struct's class, so members, JSON and getType() read it as they read any object
    public static ForgeInstruction* Box(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->B];
        if (from == null)
        {
            f[ip->A] = 0;
            return ip + 1;
        }

        f[ip->A] = (ulong)Copied(f, from);
        return ip + 1;
    }

    // A struct read out of an `any` (A, from B): the object its box made, when it is one of the struct's class (C). A
    // store copies its words where it goes, so the box keeps its own
    public static ForgeInstruction* Unbox(ForgeInstruction* ip, ulong* f)
    {
        var block = (ulong*)f[ip->B];
        if (block == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "unboxed a null");
        }

        if (Sweeper.KindOf(*block) != Sweeper.KindObject || (int)(*block & 0xFFFFFFFF) != ip->C)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException",
                $"{ForgeDynamic.Describe(block)} is not a '{ForgeTypes.TypeOf(ip->C).Name}'");
        }

        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // A struct in the frame handed back: a copy of it on the heap (A, from the struct B points at), since
    // the frame is gone once the function returns
    public static ForgeInstruction* Materialize(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->B];
        if (from == null || (*from & Sweeper.ImmortalBit) == 0)
        {
            f[ip->A] = (ulong)from;
            return ip + 1;
        }

        ulong* copy = Make(f, ForgeTypes.TypeOf((int)(*from & 0xFFFFFFFF)));
        from = (ulong*)f[ip->B];
        CopyDeep(copy, from);
        f[ip->A] = (ulong)copy;
        return ip + 1;
    }

    // Addresses: of a slot of this frame (C), of an object's field (B the object, C its word), of a static (Table)
    public static ForgeInstruction* AddressOfSlot(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)(f + ip->C);
        return ip + 1;
    }

    public static ForgeInstruction* AddressOfField(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf(ip->D)}' was read through a null");
        }

        f[ip->A] = (ulong)(target + ip->C);
        return ip + 1;
    }

    // An element of an array of eight-byte elements (references, structs, longs, doubles): B the array, C the index
    public static ForgeInstruction* AddressOfElement(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        f[ip->A] = (ulong)(array + 2 + index);
        return ip + 1;
    }

    public static ForgeInstruction* AddressOfStatic(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)ip->Table;
        return ip + 1;
    }

    // Loads and stores through an address (B), at the slot rules' widths
    public static ForgeInstruction* LoadAt<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var at = (long*)f[ip->B];
        f[ip->A] = TFit.Fit(*at);
        return ip + 1;
    }

    public static ForgeInstruction* LoadAtReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        var at = (long*)f[ip->B];
        f[ip->A] = TFit.Fit(BitConverter.Int64BitsToDouble(*at));
        return ip + 1;
    }

    public static ForgeInstruction* StoreAtWord<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        *(ulong*)f[ip->B] = TFit.Fit((long)f[ip->D]);
        return ip + 1;
    }

    public static ForgeInstruction* StoreAtWordReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        *(ulong*)f[ip->B] = TFit.Fit(BitConverter.Int64BitsToDouble((long)f[ip->D]));
        return ip + 1;
    }

    /// <summary>A struct's copy of its own on the heap, the structs inside it copied too (what something live keeps
    /// <paramref name="from"/> alive while it is made).</summary>
    internal static ulong* Copied(ulong* f, ulong* from)
    {
        ulong* made = Make(f, ForgeTypes.TypeOf((int)(*from & 0xFFFFFFFF)));
        CopyDeep(made, from);
        return made;
    }

    // The words of one struct copied into another of its class (made with its own nested structs), each nested struct's
    // words copied into the one already there: nothing is allocated, so nothing moves while it copies
    internal static void CopyDeep(ulong* into, ulong* from)
    {
        RuntimeLayout layout = RuntimeLayout.Of(ForgeTypes.TypeOf((int)(*from & 0xFFFFFFFF)));
        for (int i = 0; i < layout.Shapes.Length; i++)
        {
            if (layout.StructFields[i] is not null && into[1 + i] != 0 && from[1 + i] != 0)
            {
                CopyDeep((ulong*)into[1 + i], (ulong*)from[1 + i]);
            }
            else
            {
                into[1 + i] = from[1 + i];
            }
        }
    }
}
