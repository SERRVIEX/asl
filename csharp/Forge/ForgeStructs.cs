#nullable enable
using System;
using System.Runtime.CompilerServices;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// Structs and addresses, as the interpreter has them: a struct value has storage of its own,
/// copied field by field when assigned; an address is where a word lives (a frame slot, a field, a
/// static), for <c>ref</c> and <c>out</c> parameters.
/// </summary>
/// <remarks>
/// <para>
/// A plain struct (<see cref="RuntimeLayout.IsPlain"/>) is its values where it is kept: in its owner's words, an
/// array's, a static's or the frame's, or an allocation of its own, each taking what it needs (ForgeCells). One only its
/// own function touches is kept a word a value instead, and converted where it is copied. Code holds a pointer to the word before the first
/// of them, and its address is that same pointer. Nothing there says what it is, so every instruction that has to know
/// is told. Any other struct is an object, with a header, behind the word that holds it (ForgeStructStorage). A copy is of
/// the words, and of the structs behind them into the copy's own: a value all the way down, so changing a struct
/// inside the copy leaves the original's alone.
/// </para>
/// <para>
/// A pointer into an object or an array keeps all of it alive (Sweeper.MarkHeld); one into a frame or the statics is
/// nothing to the collector.
/// </para>
/// </remarks>
internal static unsafe class ForgeStructs
{
    /// <summary>A new object and its nested struct fields in one allocation.</summary>
    public static ulong* Make(ulong* f, TypeSymbol type) => Make(f, ForgeTypes.Id(type));

    /// <summary>The same, of the class with this id.</summary>
    public static ulong* Make(ulong* f, int id)
    {
        ForgeStructPlan* plan = ForgeTypes.Infos[id].Plan;
        ulong* made = Sweeper.Allocate(f, plan->Words, Sweeper.Header(Sweeper.KindObject, (ulong)id));
        Embed(made, plan, made);
        return made;
    }

    // The structs inside an object: each one's pointer, owner and header
    private static void Embed(ulong* block, ForgeStructPlan* plan, ulong* owner)
    {
        ForgeNestedStruct* nested = ForgeStructPlan.Nested(plan);
        for (long i = 0; i < plan->NestedCount; i++)
        {
            ulong* child = block + nested[i].Offset;
            block[nested[i].Field] = (ulong)child;
            child[-1] = (ulong)owner;
            child[0] = nested[i].Header;
        }
    }

    // A new object of a class with struct fields (D: its id), the nested ones made with it
    public static ForgeInstruction* NewDeep(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)Make(f, ip->D);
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

        f[ip->A] = (ulong)MakeArray(f, length, (uint)ip->C, ip->D);
        return ip + 1;
    }

    internal static ulong* MakeArray(ulong* f, long length, ulong info, int element)
    {
        if ((info & Sweeper.ArrayOfStructs) != 0)
        {
            ulong* inline = Sweeper.Allocate(f, checked(2 + ForgeArrays.WordsFor(info, length)), Sweeper.Header(Sweeper.KindArray, info));
            inline[1] = (ulong)length;
            return inline;
        }

        ForgeStructPlan* plan = ForgeTypes.Infos[element].Plan;
        ulong header = Sweeper.Header(Sweeper.KindObject, (uint)element) | Sweeper.EmbeddedBit;
        // Header + length, a pointer per element, then owner pointer + storage per element.
        long words = checked(2 + length * (2 + plan->Words));
        ulong* array = Sweeper.Allocate(f, words, Sweeper.Header(Sweeper.KindArray, info));
        array[1] = (ulong)length;
        ulong* value = array + 3 + length;
        for (long i = 0; i < length; i++, value += 1 + plan->Words)
        {
            value[-1] = (ulong)array;
            value[0] = header;
            Embed(value, plan, array);
            array[2 + i] = (ulong)value;
            if (f != null) ForgeLimits.Tick(f);
        }

        return array;
    }

    // A struct with a header (D) assigned where an address points (B), of whatever class it turns out to be: into the
    // struct already there when it is one of that class, or a copy put there (a static's first, a generic's)
    public static ForgeInstruction* StoreAt(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null)
        {
            return ip + 1;
        }

        Put(f, (ulong*)f[ip->B], from);
        return ip + 1;
    }

    // A plain struct (D, of the class C) assigned where an address points (B) at the word of one behind it: a static
    // declared a type parameter
    public static ForgeInstruction* StorePlainAt(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null) return ip + 1;
        var at = (ulong*)f[ip->B];
        var existing = (ulong*)*at;
        if (existing != null && (uint)*existing == (uint)ip->C) Move(existing, from, ForgeTypes.Infos[ip->C].Bytes);
        else *at = (ulong)Boxed(f, from, ip->C);
        return ip + 1;
    }

    // The same into a local (C: its word)
    public static ForgeInstruction* StoreLocal(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null)
        {
            return ip + 1;
        }

        Put(f, f + ip->C, from);
        return ip + 1;
    }

    internal static void Put(ulong* f, ulong* at, ulong* from)
    {
        var existing = (ulong*)*at;
        if (existing != null && (uint)*existing == (uint)*from) CopyDeep(f, existing, from);
        else *at = (ulong)Copied(f, from);
    }

    // A plain struct (D) assigned to another (B), C bytes. From nothing, nothing is copied
    public static ForgeInstruction* MoveWords(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null) return ip + 1;
        var into = (ulong*)f[ip->B];
        if (into == null) return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        Move(into, from, ip->C);
        return ip + 1;
    }

    // A struct (D) assigned into one (B), both with a header, of whatever class it turns out to be
    public static ForgeInstruction* StoreInto(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->D];
        if (from == null) return ip + 1;
        var into = (ulong*)f[ip->B];
        if (into == null) return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        CopyDeep(f, into, from);
        return ip + 1;
    }

    /// <summary>The values of a plain struct copied over another's: both pointers to the word before the first.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static void Move(ulong* into, ulong* from, long bytes)
    {
        long words = bytes / sizeof(ulong);
        for (long i = 1; i <= words; i++) into[i] = from[i];
        byte* to = (byte*)(into + 1), source = (byte*)(from + 1);
        long at = words * sizeof(ulong);
        if ((bytes & sizeof(int)) != 0)
        {
            *(int*)(to + at) = *(int*)(source + at);
            at += sizeof(int);
        }

        for (; at < bytes; at++) to[at] = source[at];
    }

    // A struct kept a word a value in the frame (from word C on) assigned from a pointer to one (B): Table the places of its
    // D values. With A 1, from what may be nothing (a static read before it is first set): then not at all
    public static ForgeInstruction* LoadWords(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->B];
        if (from == null)
        {
            return ip->A != 0 ? ip + 1
                : ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied from nothing");
        }

        var places = (int*)ip->Table;
        ulong* into = f + ip->C + 1;
        for (int i = 0; i < ip->D; i++) into[i] = ForgeCells.Read(from, places[i]);
        return ip + 1;
    }

    // A struct (B) assigned from one kept a word a value in the frame (from word D on): Table the places of its C values
    public static ForgeInstruction* SaveWords(ForgeInstruction* ip, ulong* f)
    {
        var into = (ulong*)f[ip->B];
        if (into == null) return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        var places = (int*)ip->Table;
        ulong* from = f + ip->D + 1;
        for (int i = 0; i < ip->C; i++) ForgeCells.Write(into, places[i], from[i]);
        return ip + 1;
    }

    // A struct kept in the frame (from word A on, C words) assigned from another one kept there (from word B)
    public static ForgeInstruction* CopyWords(ForgeInstruction* ip, ulong* f)
    {
        Move(f + ip->A, f + ip->B, ip->C * sizeof(ulong));
        return ip + 1;
    }

    // The struct in an object's own words (A), from the object (B): it is C bytes on from it
    public static ForgeInstruction* Embedded(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = (ulong)((byte*)target + ip->C);
        return ip + 1;
    }

    // A struct kept in the frame, from word C on: its B words zeroed, and A its pointer, so anything that takes the struct
    // reads it where it is. Never collected: the frame's own reference words cover its references
    public static ForgeInstruction* FrameStruct(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = f + ip->C;
        for (long i = 1; i <= ip->B; i++) block[i] = 0;
        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // The same for a struct nothing takes the address of (its words are only read and written where they are, and copied):
    // there is nothing to it but them, which compiled code keeps in registers
    public static ForgeInstruction* FrameStructLocal(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = f + ip->C;
        for (long i = 1; i <= ip->B; i++) block[i] = 0;
        return ip + 1;
    }

    // A struct put into an `any` (A, from the struct B points at, of the class C, 0 for one whose header says): a copy of its own on the heap, the
    // structs inside it copied too, so changing the struct afterwards does not change what the `any` holds. It is an
    // object of the struct's class, so members, JSON and getType() read it as they read any object
    public static ForgeInstruction* Box(ForgeInstruction* ip, ulong* f)
    {
        var from = (ulong*)f[ip->B];
        f[ip->A] = from == null ? 0 : (ulong)Boxed(f, from, ip->C != 0 ? ip->C : (int)*from);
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

    // Addresses: of a slot of this frame (C), of an object's field (B the object, C its word), of a static (Table), and of a
    // plain struct's field that takes less than a word (B the struct, C the bytes into it), which says so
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

    public static ForgeInstruction* AddressOfCell(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf(ip->D)}' was read through a null");
        }

        f[ip->A] = (ulong)((byte*)target + ip->C) | ForgeCells.Narrow;
        return ip + 1;
    }

    // The same of a field declared a type parameter: a plain struct there is an address already, behind the word
    public static ForgeInstruction* AddressOfOpenField(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf(ip->D)}' was read through a null");
        }

        f[ip->A] = IsPlainAt(target, ip->C) ? target[ip->C] : (ulong)(target + ip->C);
        return ip + 1;
    }

    // Whether the word of an object points at a plain struct of its own
    private static bool IsPlainAt(ulong* target, int word)
    {
        ForgeStructPlan* plan = ForgeTypes.Infos[(uint)*target].Plan;
        ForgeNestedStruct* nested = ForgeStructPlan.Nested(plan);
        for (long i = 0; i < plan->NestedCount; i++)
        {
            if (nested[i].Field == word) return nested[i].Plain != 0;
        }

        return false;
    }

    // An element of an array of plain structs (A): B the array, C the index, D the bytes of each
    public static ForgeInstruction* ElementStruct(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        f[ip->A] = (ulong)((byte*)(array + 1) + index * ip->D);
        return ip + 1;
    }

    // The address of an element of an array of eight-byte elements (references, longs, doubles) or of structs: B the
    // array, C the index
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

        f[ip->A] = (ulong)((*array & Sweeper.ArrayOfStructs) != 0 ? ForgeArrays.Place(array, index) : array + 2 + index);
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

    // The same of what may take less than a word where the address points, which then says so
    public static ForgeInstruction* LoadAtCell<TElement, TFit>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit((long)CellAt<TElement>(f[ip->B]));
        return ip + 1;
    }

    public static ForgeInstruction* StoreAtCell<TElement>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
    {
        PutAt<TElement>(f[ip->B], f[ip->D]);
        return ip + 1;
    }

    /// <summary>What an address points at, as code works with it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static ulong CellAt<TElement>(ulong address)
        where TElement : struct, IElement
        => (address & ForgeCells.Narrow) != 0 ? TElement.Load((byte*)(address & ~ForgeCells.Narrow), 0) : *(ulong*)address;

    /// <summary>A value put where an address points.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static void PutAt<TElement>(ulong address, ulong value)
        where TElement : struct, IElement
    {
        if ((address & ForgeCells.Narrow) != 0)
        {
            TElement.Store((byte*)(address & ~ForgeCells.Narrow), 0, value);
            return;
        }

        // A whole word holds what the value is once narrowed
        ulong narrowed = 0;
        TElement.Store((byte*)&narrowed, 0, value);
        *(ulong*)address = TElement.Load((byte*)&narrowed, 0);
    }

    /// <summary>A struct's copy of its own on the heap, the structs inside it copied too: its class is the one its header says.</summary>
    internal static ulong* Copied(ulong* f, ulong* from) => Boxed(f, from, (int)*from);

    /// <summary>The same of any struct of a class, one with no header too.</summary>
    internal static ulong* Boxed(ulong* f, ulong* from, int id)
    {
        ForgeTemporaries.Hold(from);
        ulong* made = Make(f, id);
        ForgeStructPlan* plan = ForgeTypes.Infos[id].Plan;
        if (plan->NestedCount == 0) Move(made, from, ForgeTypes.Infos[id].Bytes);
        else CopyLoose(f, made, from, ForgeTypes.Infos[(uint)*from].Plan);
        ForgeTemporaries.Release(1);
        return made;
    }

    /// <summary>The words of one struct copied into another, both with headers, each struct's behind it into the one
    /// already there.</summary>
    internal static void CopyDeep(ulong* f, ulong* into, ulong* from)
    {
        ForgeStructPlan* plan = ForgeTypes.Infos[(uint)*from].Plan;
        if (plan->NestedCount == 0) Move(into, from, ForgeTypes.Infos[(uint)*from].Bytes);
        else CopyLoose(f, into, from, plan);
    }

    /// <summary>What an object's field holds, as anything that can be held by itself: a struct in the object's own words
    /// as a copy of its own, anything else the word.</summary>
    internal static ulong ReadField(ulong* f, ulong* target, RuntimeLayout layout, int index)
        => layout.Inline[index]
            ? (ulong)Boxed(f, ForgeCells.Inside(target, layout.Places[index]), ForgeTypes.Id(layout.StructFields[index]!))
            : ForgeCells.Read(target, layout.Places[index]);

    /// <summary>A word put into an object's field; a struct (one with a header) copied over the one there.</summary>
    internal static void WriteField(ulong* f, ulong* target, RuntimeLayout layout, int index, ulong word)
    {
        int place = layout.Places[index];
        if (layout.StructFields[index] is not { } held) ForgeCells.Write(target, place, word);
        else if (word == 0) return;
        else if (layout.Inline[index]) Move(ForgeCells.Inside(target, place), (ulong*)word, RuntimeLayout.Of(held).Bytes);
        else Put(f, target + layout.Words[index], (ulong*)word);
    }

    /// <summary>An element of an array of structs as a copy of its own.</summary>
    internal static ulong* ReadElement(ulong* f, ulong* array, long index)
        => (*array & Sweeper.ArrayOfStructs) != 0
            ? Boxed(f, ForgeArrays.Place(array, index), ForgeArrays.StructOf(*array))
            : Copied(f, (ulong*)array[2 + index]);

    /// <summary>A struct (one with a header) copied over an element of an array of structs.</summary>
    internal static void WriteElement(ulong* f, ulong* array, long index, ulong* from)
    {
        if (from == null) return;
        if ((*array & Sweeper.ArrayOfStructs) != 0) Move(ForgeArrays.Place(array, index), from, ForgeArrays.StrideOf(*array));
        else Put(f, array + 2 + index, from);
    }

    // With a generic struct somewhere inside: what is there may be of another class than what it is given, and is then a
    // copy of its own
    private static void CopyLoose(ulong* f, ulong* into, ulong* from, ForgeStructPlan* plan)
    {
        ForgeTemporaries.Hold(into);
        ForgeNestedStruct* nested = ForgeStructPlan.Nested(plan);
        int fields = ForgeTypes.Infos[(uint)*from].Bytes / sizeof(ulong);
        long inside = 0;
        for (long at = 1; at <= fields; at++)
        {
            while (inside < plan->NestedCount && nested[inside].Field < at) inside++;
            if (inside >= plan->NestedCount || nested[inside].Field != at) into[at] = from[at];
            else if (from[at] != 0) Put(f, into + at, (ulong*)from[at]);
        }

        ForgeTemporaries.Release(1);
    }
}
