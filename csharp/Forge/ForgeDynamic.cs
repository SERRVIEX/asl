#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Lexing;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// A member of an <c>any</c> read or written by its name: looked up on what the value is when it
/// runs: an object's field or property, a string's or an array's <c>length</c>. A missing member reads as null;
/// reading through null is a fault. A write must fit the field's or setter's type.
/// </summary>
/// <remarks>The name is the instruction's table: its id in <see cref="ForgeExceptions"/>' names.</remarks>
internal static unsafe class ForgeDynamic
{
    // Each class's fields by name, found once (by its symbol: an id is used again once its script is gone)
    private static readonly Dictionary<TypeSymbol, Dictionary<string, Found>> Fields = [];

    // A bounded set of hot instruction sites. Hits need neither a module lookup nor the two field dictionaries.
    // Only declared field metadata is cached: an object's current value and its added properties are always read.
    private static readonly FieldSite?[] Sites = new FieldSite[256];

    // The declared fields found last, by the instruction that asked and the class it met: no name is compared
    private const int HitCount = 512;
    private static readonly FieldHit* Hits = (FieldHit*)NativeMemory.AllocZeroed(HitCount, (nuint)sizeof(FieldHit));

    // Get: A the result, B the value. A member it has not is null
    public static ForgeInstruction* Get(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        FieldHit* hit = HitOf(ip, f, target);
        if (hit != null && hit->Kind != BytecodeTypeKind.Struct)
        {
            ulong word = ForgeCells.Read(target, hit->Place);
            if (hit->Kind != BytecodeTypeKind.Ptr)
            {
                ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, hit->Tag));
                box[1] = word;
                word = (ulong)box;
            }

            f[ip->A] = word;
            return ip + 1;
        }

        return Read(ip, f, target, ForgeExceptions.NameOf((int)(nint)ip->Table));
    }

    // A single-use read immediately unboxed: a declared primitive needs no temporary heap box.
    // Keep the original unbox next in memory, so every other receiver follows exactly the old path.
    public static ForgeInstruction* GetUnboxed<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var target = (ulong*)f[ip->B];
        FieldHit* hit = HitOf(ip, f, target);
        if (hit != null && hit->Number)
        {
            ForgeInstruction* unbox = ip + 1;
            ulong word = ForgeCells.Read(target, hit->Place);
            var wanted = (BytecodeTypeKind)(unbox->D & 0xFF);
            ulong? fitted = hit->Kind == wanted ? word : FitNumber(hit->Tag, word, wanted, unbox->D == ForgeCasts.CharTag);
            if (fitted is { } fit)
            {
                f[ip->A] = 0; // release any box left by an earlier fallback at this loop site
                f[unbox->A] = TFit.Fit((long)fit);
                return ip + 2;
            }
        }

        return Read(ip, f, target, ForgeExceptions.NameOf((int)(nint)ip->Table));
    }

    // Set: B the object, C the value
    public static ForgeInstruction* Set(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        var value = (ulong*)f[ip->C];
        FieldHit* hit = HitOf(ip, f, target);
        if (hit != null)
        {
            if (hit->Open)
            {
                ForgeCells.Write(target, hit->Place, (ulong)value);
                return ip + 1;
            }

            if (hit->Number && value != null && Sweeper.KindOf(*value) == Sweeper.KindBox && (uint)*value == hit->Tag)
            {
                ForgeCells.Write(target, hit->Place, value[1]);
                return ip + 1;
            }
        }

        return Write(ip, f, target, ForgeExceptions.NameOf((int)(nint)ip->Table), value);
    }

    // What is written in a struct read out of a place (`data.pos.x = 1`) is written in that place: the struct read (C)
    // copied back over the one it is a copy of, in an object (B, by the instruction's name). What was read is no such
    // copy: nothing
    public static ForgeInstruction* SetBack(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->C];
        if (IsStruct(value)) Back(ip, f, (ulong*)f[ip->B], ForgeExceptions.NameOf((int)(nint)ip->Table), value);
        return ip + 1;
    }

    // The same for an array's element (`list[0].x = 1`): C its index, D the struct
    public static ForgeInstruction* SetItemBack(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->D];
        var owner = (ulong*)f[ip->B];
        var indices = (ulong*)f[ip->C];
        if (!IsStruct(value) || !IsList(indices) || indices[1] != 1) return ip + 1;
        var at = (ulong*)indices[2];
        if (Key(at) is { } member && !IsPosition(owner, member))
        {
            Back(ip, f, owner, member, value);
            return ip + 1;
        }

        if (Sweeper.KindOf(*owner) != Sweeper.KindArray || ItemKind(owner) != BytecodeTypeKind.Struct || !IsOf(value, ForgeArrays.StructOf(*owner))
            || !Position(ip, f, owner, at, out long index, out _)) return ip + 1;
        ForgeStructs.WriteElement(f, owner, index, value);
        return ip + 1;
    }

    private static bool IsStruct(ulong* value)
        => value != null && Sweeper.KindOf(*value) == Sweeper.KindObject && (uint)*value is not 0 and < ForgeCasts.BoxTag
            && ForgeTypes.TypeOf((int)(uint)*value).AggregateKind == AggregateKind.Struct;

    private static void Back(ForgeInstruction* ip, ulong* f, ulong* target, string name, ulong* value)
    {
        if (FieldOf(ip, f, target, name) is not { Kind: BytecodeTypeKind.Struct } field) return;
        var inside = field.Inline == 0 ? (ulong*)ForgeCells.Read(target, field.Place) : ForgeCells.Inside(target, field.Place);
        if (inside != null && IsOf(value, field.Inline == 0 ? (int)(uint)*inside : field.Inline)) ForgeStructs.CopyDeep(f, inside, value);
    }

    /// <summary>The field the instruction's own name is in an object of this class, or null for none (or no object).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static FieldHit* HitOf(ForgeInstruction* ip, ulong* f, ulong* target)
    {
        if (target == null) return null;
        ulong receiver = *target & ReceiverBits;
        FieldHit* hit = Hits + HitAt(ip, receiver);
        return hit->Address == ip && hit->Receiver == receiver ? hit : Learn(ip, f, target);
    }

    /// <summary>A header's kind and class: what a hit was found for.</summary>
    internal const ulong ReceiverBits = 0x3F_FFFF_FFFF;

    /// <summary>Where an instruction's hit on a receiver is, in a table of 512.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static int HitAt(ForgeInstruction* ip, ulong receiver)
        => (int)(((nuint)ip >> 3 ^ (nuint)ip >> 12 ^ (nuint)receiver ^ (nuint)receiver >> 9) & (HitCount - 1));

    // Only by the name the instruction itself has: `o[key]` reads by another each time
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static FieldHit* Learn(ForgeInstruction* ip, ulong* f, ulong* target)
    {
        if (FieldOf(ip, f, target, ForgeExceptions.NameOf((int)(nint)ip->Table)) is not { } field) return null;
        ulong receiver = *target & ReceiverBits;
        bool number = field.Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct);
        FieldHit* hit = Hits + HitAt(ip, receiver);
        *hit = new FieldHit
        {
            Address = ip, Receiver = receiver, Place = field.Place, Kind = field.Kind,
            Tag = number ? (uint)ForgeCasts.Tag(field.Type) : 0,
            Number = number && field.Type.Kind is (TypeKind.Bool or TypeKind.Byte or TypeKind.Char or TypeKind.Int
                or TypeKind.Long or TypeKind.Float or TypeKind.Double),
            Open = field.Kind == BytecodeTypeKind.Ptr && field.Type.Kind == TypeKind.Any,
        };
        return hit;
    }

    /// <summary>Forgets what was found of a script's classes, once the script is gone.</summary>
    public static void Forget(Owned owned)
    {
        foreach (TypeSymbol type in Fields.Keys.Where(owned.Owns).ToList())
        {
            Fields.Remove(type);
        }

        Array.Clear(Sites);
        new Span<FieldHit>(Hits, HitCount).Clear();
        ForgeDynamicCalls.ForgetTypes();
        ForgeStyleChanges.Forget();
        ForgeJSONPlans.Forget();
    }

    /// <summary>Releases a module's field sites before their instruction addresses can be reused.</summary>
    public static void Forget(int module)
    {
        for (int i = 0; i < Sites.Length; i++)
            if (Sites[i]?.Module == module) Sites[i] = null;
        new Span<FieldHit>(Hits, HitCount).Clear();
    }

    /// <summary>A boxed value's text, as the value's own type writes it.</summary>
    public static ulong* TextOfBox(ulong* f, ulong* box)
    {
        uint info = (uint)(*box & 0xFFFFFFFF);
        ulong word = box[1];
        if (info == (uint)ForgeCasts.CharTag) return ForgeStrings.Make(f, ForgeCasts.CharText(word));
        if ((info & ForgeCasts.BoxTag) != ForgeCasts.BoxTag)
        {
            TypeSymbol type = ForgeTypes.TypeOf((int)info);
            foreach (Symbol member in type.Members)
            {
                if (member is EnumMemberSymbol item && item.Value == (long)word)
                {
                    return ForgeStrings.Make(f, item.Name);
                }
            }

            return ForgeStrings.OfLong(f, (long)word);
        }
        return (BytecodeTypeKind)(info & 0xFF) switch
        {
            BytecodeTypeKind.I1 => ForgeStrings.Make(f, word != 0 ? "true" : "false"),
            BytecodeTypeKind.F64 => ForgeStrings.OfReal(f, BitConverter.Int64BitsToDouble((long)word)),
            BytecodeTypeKind.F32 => ForgeStrings.OfReal(f, (float)BitConverter.Int64BitsToDouble((long)word)),
            _ => ForgeStrings.OfLong(f, (long)word),
        };
    }

    // Binary: A the result, B and C the operands, D the operator (a TokenKind). Numbers as numbers (two whole ones stay
    // whole one type for both), `+` with a string joins texts, == and != any two values
    public static ForgeInstruction* Binary(ForgeInstruction* ip, ulong* f)
    {
        var left = (ulong*)f[ip->B];
        var right = (ulong*)f[ip->C];
        var op = (TokenKind)ip->D;
        bool hasLeft = Number(left, out long wholeLeft, out double realLeft, out bool leftReal);
        bool hasRight = Number(right, out long wholeRight, out double realRight, out bool rightReal);

        if (op is TokenKind.EqualEqual or TokenKind.BangEqual)
        {
            bool same = hasLeft && hasRight ? (leftReal || rightReal ? realLeft == realRight : wholeLeft == wholeRight)
                : ForgeDynamicCalls.FunctionValue(left) == ForgeDynamicCalls.FunctionValue(right) || IsText(left) && IsText(right) && Text(left).SequenceEqual(Text(right))
                || IsFlag(left, out bool flagLeft) && IsFlag(right, out bool flagRight) && flagLeft == flagRight;
            f[ip->A] = same == (op == TokenKind.EqualEqual) ? 1UL : 0UL;
            return ip + 1;
        }

        if (op == TokenKind.Plus && (IsText(left) || IsText(right)))
        {
            string joined = string.Concat(TextOf(f, left), TextOf(f, right));
            f[ip->A] = (ulong)ForgeStrings.Make(f, joined);
            return ip + 1;
        }

        if (!hasLeft) { realLeft = CoercedNumber(left); leftReal = true; }
        if (!hasRight) { realRight = CoercedNumber(right); rightReal = true; }

        bool real = leftReal || rightReal;
        if (op is TokenKind.Less or TokenKind.LessEqual or TokenKind.Greater or TokenKind.GreaterEqual)
        {
            bool texts = IsText(left) && IsText(right);
            if (!texts && (double.IsNaN(realLeft) || double.IsNaN(realRight)))
            {
                f[ip->A] = 0;
                return ip + 1;
            }
            int order = texts ? Text(left).SequenceCompareTo(Text(right))
                : real ? realLeft.CompareTo(realRight) : wholeLeft.CompareTo(wholeRight);
            bool holds = op switch
            {
                TokenKind.Less => order < 0, TokenKind.LessEqual => order <= 0, TokenKind.Greater => order > 0, _ => order >= 0,
            };
            f[ip->A] = holds ? 1UL : 0UL;
            return ip + 1;
        }

        // Whole numbers divide exactly when they can (7 / 2 is 3.5)
        if (!real && op == TokenKind.Slash && (wholeRight == 0 || wholeLeft % wholeRight != 0)) real = true;
        if (real)
        {
            double result = op switch
            {
                TokenKind.Plus => realLeft + realRight, TokenKind.Minus => realLeft - realRight, TokenKind.Star => realLeft * realRight,
                TokenKind.Slash => realLeft / realRight, _ => realLeft % realRight,
            };
            return Boxed(ip, f, (ulong)BitConverter.DoubleToInt64Bits(result), BytecodeTypeKind.F64);
        }

        if (op == TokenKind.Percent && wholeRight == 0)
        {
            return Boxed(ip, f, (ulong)BitConverter.DoubleToInt64Bits(double.NaN), BytecodeTypeKind.F64);
        }

        long whole = op switch
        {
            TokenKind.Plus => wholeLeft + wholeRight, TokenKind.Minus => wholeLeft - wholeRight, TokenKind.Star => wholeLeft * wholeRight,
            TokenKind.Slash => wholeLeft / wholeRight, _ => wholeLeft % wholeRight,
        };
        return whole is >= int.MinValue and <= int.MaxValue
            ? Boxed(ip, f, (ulong)whole, BytecodeTypeKind.I32)
            : Boxed(ip, f, (ulong)whole, BytecodeTypeKind.I64);
    }

    // Item: A the result, B the array, C the position
    public static ForgeInstruction* Item(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        var indices = (ulong*)f[ip->C];
        if (!IsList(indices)) return NotAList(ip, f);
        var arguments = new ReadOnlySpan<ulong>(indices + 2, (int)indices[1]);
        if (array != null && Sweeper.KindOf(*array) != Sweeper.KindArray
            && ForgeDynamicCalls.Access(ip, f, array, "operator[]", arguments, out ForgeInstruction* next)) return next;
        var at = arguments.Length == 1 ? (ulong*)arguments[0] : null;

        // `o["name"]`: a member by its name; an array's "0" is its first item
        if (Key(at) is { } member && !IsPosition(array, member))
        {
            return Read(ip, f, array, member);
        }

        if (!Position(ip, f, array, at, out long index, out ForgeInstruction* fault)) return fault;
        BytecodeTypeKind kind = ItemKind(array);
        byte* data = (byte*)(array + 2);
        if (kind == BytecodeTypeKind.Ptr)
        {
            f[ip->A] = array[2 + index];
            return ip + 1;
        }

        // A struct: a copy of its own, as a field's is
        if (kind == BytecodeTypeKind.Struct)
        {
            f[ip->A] = (ulong)ForgeStructs.ReadElement(f, array, index);
            return ip + 1;
        }

        ulong word = kind switch
        {
            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => ByteElement.Load(data, index),
            BytecodeTypeKind.I32 => IntElement.Load(data, index),
            BytecodeTypeKind.F32 => SingleElement.Load(data, index),
            _ => LongElement.Load(data, index),
        };
        return Boxed(ip, f, word, kind, ForgeArrays.Element(array));
    }

    // SetItem: B the array, C the position, D the value
    public static ForgeInstruction* SetItem(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        var indices = (ulong*)f[ip->C];
        if (!IsList(indices)) return NotAList(ip, f);
        var arguments = new ulong[(int)indices[1] + 1];
        for (int i = 0; i < arguments.Length - 1; i++) arguments[i] = indices[2 + i];
        arguments[^1] = f[ip->D];
        if (array != null && Sweeper.KindOf(*array) != Sweeper.KindArray
            && ForgeDynamicCalls.Access(ip, f, array, "operator[]=", arguments, out ForgeInstruction* next)) return next;
        var at = arguments.Length == 2 ? (ulong*)arguments[0] : null;
        if (Key(at) is { } member && !IsPosition(array, member))
        {
            return Write(ip, f, array, member, (ulong*)f[ip->D]);
        }

        if (!Position(ip, f, array, at, out long index, out ForgeInstruction* fault)) return fault;
        BytecodeTypeKind kind = ItemKind(array);
        var value = (ulong*)f[ip->D];
        if (kind == BytecodeTypeKind.Ptr)
        {
            // An array that says what it holds no further than references: anything, as `any[]` does
            array[2 + index] = (ulong)value;
            return ip + 1;
        }

        if (kind == BytecodeTypeKind.Struct)
        {
            if (!IsOf(value, ForgeArrays.StructOf(*array)))
            {
                return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"an array of '{ForgeArrays.Element(array)}' cannot hold {Describe(value)}");
            }

            ForgeStructs.WriteElement(f, array, index, value);
            return ip + 1;
        }

        if (FitNumber(value, kind, ForgeArrays.Element(array).Kind == TypeKind.Char) is not { } word)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"an array of {NumberType(kind)} cannot hold {Describe(value)}");
        }

        byte* data = (byte*)(array + 2);
        switch (kind)
        {
            case BytecodeTypeKind.I1 or BytecodeTypeKind.I8: ByteElement.Store(data, index, word); break;
            case BytecodeTypeKind.I32: IntElement.Store(data, index, word); break;
            case BytecodeTypeKind.F32: SingleElement.Store(data, index, word); break;
            default: LongElement.Store(data, index, word); break;
        }

        return ip + 1;
    }

    // Spread: A the new object, B an array of the objects whose fields it takes, in order, a later one of a name
    // winning (where the first had it); a part that is no object (null) gives none
    public static ForgeInstruction* Spread(ForgeInstruction* ip, ulong* f)
    {
        ForgeJSONObjects.CollectShapesIfNeeded(f);
        var parts = (ulong*)f[ip->B];
        if (parts != null && !IsList(parts)) return NotAList(ip, f);
        var fields = new List<(string Name, ASLType Type, ulong Word)>();
        for (long p = 0; parts != null && p < (long)parts[1]; p++)
        {
            var part = (ulong*)parts[2 + p];
            if (part == null || Sweeper.KindOf(*part) != Sweeper.KindObject || (*part & 0xFFFFFFFF) is 0 or >= ForgeCasts.BoxTag) continue;
            TypeSymbol type = ForgeTypes.TypeOf((int)(*part & 0xFFFFFFFF));
            RuntimeLayout layout = RuntimeLayout.Of(type);
            foreach ((FieldSymbol field, int index) in layout.Indices.OrderBy(i => i.Value))
            {
                int place = layout.Places[index];
                ulong word = layout.Inline[index] ? (ulong)ForgeCells.Inside(part, place) : ForgeCells.Read(part, place);
                if (field.IsOptional && layout.References[index] && word == 0) continue;
                (string, ASLType, ulong) entry = (field.Name, Resolved(field.Type, type), word);
                int same = fields.FindIndex(e => e.Name == field.Name);
                if (same >= 0) fields[same] = entry;
                else fields.Add(entry);
            }
            ReadOnlySpan<ulong> pairs = ForgeProperties.Pairs(part);
            for (int i = 0; i < pairs.Length && pairs[i] != 0; i += 2)
            {
                string name = ForgeStrings.Span((ulong*)pairs[i]).ToString();
                (string, ASLType, ulong) entry = (name, ForgeArrays.Primitive(TypeKind.Any), pairs[i + 1]);
                int at = fields.FindIndex(e => e.Name == name);
                if (at >= 0) fields[at] = entry;
                else fields.Add(entry);
            }
        }

        TypeSymbol made = ForgeJSONObjects.ShapeOf([.. fields.Select(e => (e.Name, e.Type))]);
        RuntimeLayout shape = RuntimeLayout.Of(made);
        ForgeTemporaries.Hold(parts);
        ulong* block = ForgeStructs.Make(f, made);
        ForgeTemporaries.Hold(block);
        foreach ((FieldSymbol field, int index) in shape.Indices)
        {
            ForgeStructs.WriteField(f, block, shape, index, fields.Find(e => e.Name == field.Name).Word);
        }

        ForgeTemporaries.Release(2);
        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // Truthy: A whether B is true: null, false, 0, NaN and "" are false
    public static ForgeInstruction* Truthy(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        bool truth = value != null && Sweeper.KindOf(*value) switch
        {
            Sweeper.KindString => ForgeStrings.Span(value).Length > 0,
            Sweeper.KindBox when Number(value, out long whole, out double real, out bool isReal) => isReal ? real != 0.0 && !double.IsNaN(real) : whole != 0,
            Sweeper.KindBox when IsFlag(value, out bool flag) => flag,
            _ => true,
        };
        f[ip->A] = truth ? 1UL : 0UL;
        return ip + 1;
    }

    /// <summary><c>Object.keys(o)</c>: an object's fields (an optional one not given left out), an array's or a
    /// string's positions as text; nothing else has any.</summary>
    public static ForgeInstruction* Keys(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        var keys = new List<string>();
        if (value != null)
        {
            ulong kind = Sweeper.KindOf(*value);
            if (kind == Sweeper.KindObject && (*value & 0xFFFFFFFF) is var id and > 0 and < ForgeCasts.BoxTag)
            {
                TypeSymbol type = ForgeTypes.TypeOf((int)id);
                RuntimeLayout layout = RuntimeLayout.Of(type);
                foreach ((FieldSymbol field, int index) in layout.Indices.OrderBy(p => p.Value))
                {
                    if (field.IsOptional && layout.References[index] && ForgeCells.Read(value, layout.Places[index]) == 0) continue;
                    keys.Add(field.Name);
                }
                ReadOnlySpan<ulong> pairs = ForgeProperties.Pairs(value);
                for (int i = 0; i < pairs.Length && pairs[i] != 0; i += 2)
                    keys.Add(ForgeStrings.Span((ulong*)pairs[i]).ToString());
            }
            else if (kind is Sweeper.KindArray or Sweeper.KindString)
            {
                long length = kind == Sweeper.KindArray ? (long)value[1] : ForgeStrings.CodePoints(value);
                for (long i = 0; i < length; i++) keys.Add(i.ToString(System.Globalization.CultureInfo.InvariantCulture));
            }
        }

        ulong* made = Sweeper.Allocate(f, 2 + keys.Count, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.String)));
        made[1] = (ulong)keys.Count;
        ForgeTemporaries.Hold(made);
        for (int i = 0; i < keys.Count; i++)
        {
            made[2 + i] = (ulong)ForgeStrings.Make(f, keys[i]);
        }

        ForgeTemporaries.Release(1);
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    /// <summary>An array of numbers (or flags, or characters, or structs) as an <c>any[]</c> of their boxes, made anew; an
    /// array of references as it is: an array held in an any given where an <c>any[]</c> is wanted.</summary>
    internal static ulong* BoxedItems(ulong* f, ulong* array)
    {
        BytecodeTypeKind kind = ItemKind(array);
        if (kind == BytecodeTypeKind.Ptr) return array;
        ASLType element = ForgeArrays.Element(array);
        int length = (int)array[1];
        ulong* made = Sweeper.Allocate(f, 2 + length, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
        made[1] = (ulong)length;
        for (int i = 0; i < length; i++) made[2 + i] = 0;
        ForgeTemporaries.Hold(made);
        try
        {
            byte* data = (byte*)(array + 2);
            for (int i = 0; i < length; i++)
            {
                if (kind == BytecodeTypeKind.Struct)
                {
                    made[2 + i] = (ulong)ForgeStructs.ReadElement(f, array, i);
                    continue;
                }

                ulong word = kind switch
                {
                    BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => ByteElement.Load(data, i),
                    BytecodeTypeKind.I32 => IntElement.Load(data, i),
                    BytecodeTypeKind.F32 => SingleElement.Load(data, i),
                    _ => LongElement.Load(data, i),
                };
                ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ForgeCasts.Tag(element)));
                box[1] = word;
                made[2 + i] = (ulong)box;
            }
        }
        finally { ForgeTemporaries.Release(1); }
        return made;
    }

    /// <summary>A member of an object by its name, as an <c>any</c> holds it (a number boxed, a struct copied): what a call
    /// of a name no method has finds instead (<c>o.go()</c>, its field holding a function); false when it has none.</summary>
    internal static bool Member(ForgeInstruction* ip, ulong* f, ulong* target, string name, out ulong value)
    {
        value = 0;
        if (target == null || FieldOf(ip, f, target, name) is not { } field)
        {
            return ForgeProperties.Get(target, name, out value);
        }

        ulong word = ForgeCells.Read(target, field.Place);
        if (field.Kind == BytecodeTypeKind.Ptr)
        {
            value = word;
        }
        else if (field.Kind == BytecodeTypeKind.Struct)
        {
            value = (ulong)StructOf(f, target, field);
        }
        else
        {
            ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ForgeCasts.Tag(field.Type)));
            box[1] = word;
            value = (ulong)box;
        }

        return true;
    }

    // A field's type in this instantiation: a generic's `T` is what it was given
    internal static ASLType Resolved(ASLType type, TypeSymbol owner)
    {
        if (type is TypeParameterType parameter && owner.InstantiatedFrom is { } generic)
        {
            int at = -1;
            for (int i = 0; i < generic.TypeParameters.Count; i++)
            {
                if (ReferenceEquals(generic.TypeParameters[i], parameter.Symbol)) at = i;
            }

            if (at >= 0 && at < owner.TypeArguments.Count) return owner.TypeArguments[at];
        }

        return type;
    }

    /// <summary>A boxed number converted to the requested kind, or null for incompatible values.</summary>
    internal static ulong? FitNumber(ulong* value, BytecodeTypeKind wanted, bool character = false)
    {
        if (value == null || Sweeper.KindOf(*value) != Sweeper.KindBox) return null;
        return FitNumber((uint)(*value & 0xFFFFFFFF), value[1], wanted, character);
    }

    private static ulong? FitNumber(uint info, ulong word, BytecodeTypeKind wanted, bool character)
    {
        if ((info & ForgeCasts.BoxTag) != ForgeCasts.BoxTag) info = (uint)ForgeCasts.Tag(BytecodeTypeKind.I32);
        var boxed = (BytecodeTypeKind)(info & 0xFF);
        bool whole = boxed is BytecodeTypeKind.I8 or BytecodeTypeKind.I32 or BytecodeTypeKind.I64;
        if (boxed is BytecodeTypeKind.F32 or BytecodeTypeKind.F64 && wanted is BytecodeTypeKind.I8 or BytecodeTypeKind.I32 or BytecodeTypeKind.I64)
        {
            long integer = IntegerConversion.FromReal(BitConverter.UInt64BitsToDouble(word));
            return character ? (ushort)integer : wanted switch
            {
                BytecodeTypeKind.I8 => (byte)integer,
                BytecodeTypeKind.I32 => unchecked((ulong)(long)(int)integer),
                _ => unchecked((ulong)integer),
            };
        }
        return wanted switch
        {
            BytecodeTypeKind.I1 => boxed == BytecodeTypeKind.I1 ? word : null,
            BytecodeTypeKind.I8 => boxed == BytecodeTypeKind.I8 ? word : null,
            BytecodeTypeKind.I32 => boxed is BytecodeTypeKind.I8 or BytecodeTypeKind.I32 ? word
                : boxed == BytecodeTypeKind.I64 && (long)word is >= int.MinValue and <= int.MaxValue ? word : null,
            BytecodeTypeKind.I64 => whole ? word : null,
            BytecodeTypeKind.F32 => boxed == BytecodeTypeKind.F32 ? word
                : boxed == BytecodeTypeKind.F64 ? (ulong)BitConverter.DoubleToInt64Bits((float)BitConverter.Int64BitsToDouble((long)word))
                : whole ? (ulong)BitConverter.DoubleToInt64Bits((float)(long)word) : null,
            BytecodeTypeKind.F64 => boxed is BytecodeTypeKind.F64 or BytecodeTypeKind.F32 ? word
                : whole ? (ulong)BitConverter.DoubleToInt64Bits((long)word) : null,
            _ => null,
        };
    }

    /// <summary>
    /// A boxed number made what a <c>T?</c> of a number or a flag holds (an optional field, <c>level?: int</c>): a box of
    /// T's own kind, the one given when it already is, or null when it is no number T takes.
    /// </summary>
    internal static ulong? FitNullable(ulong* f, ulong* value, ASLType element)
    {
        BytecodeTypeKind kind = BytecodeType.Of(element).Kind;
        if (FitNumber(value, kind, element.Kind == TypeKind.Char) is not { } word) return null;
        if ((*value & 0xFFFFFFFF) == (uint)ForgeCasts.Tag(kind)) return (ulong)value;
        ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ForgeCasts.Tag(kind)));
        box[1] = word;
        return (ulong)box;
    }

    /// <summary>Whether a <c>T?</c> holds a number or a flag in a box (a struct's is a struct block).</summary>
    internal static bool HoldsBoxedNumber(ASLType type, out ASLType element)
    {
        element = (type as NullableType)?.Element!;
        return element is not null && BytecodeType.Of(element).Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct or BytecodeTypeKind.Void);
    }

    // The arguments, positions or parts a dynamic instruction is given: an array of references (an any[]). The compiler
    // always makes one; a compiled file that gives something else is refused here, not read past its end
    internal static bool IsList(ulong* value)
        => value != null && Sweeper.KindOf(*value) == Sweeper.KindArray && (*value & Sweeper.ArrayOfReferences) != 0;

    internal static ForgeInstruction* NotAList(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", "a dynamic access was given arguments that are not a list");

    internal static BytecodeTypeKind ItemKind(ulong* array)
        => (*array & Sweeper.ArrayOfReferences) != 0 ? BytecodeTypeKind.Ptr : BytecodeType.Of(ForgeArrays.Element(array)).Kind;

    // A boxed number: whole or not (a bool is none)
    internal static bool Number(ulong* value, out long whole, out double real, out bool isReal)
    {
        whole = 0;
        real = 0;
        isReal = false;
        if (value == null || Sweeper.KindOf(*value) != Sweeper.KindBox) return false;
        uint info = (uint)(*value & 0xFFFFFFFF);
        if ((info & ForgeCasts.BoxTag) != ForgeCasts.BoxTag) info = (uint)ForgeCasts.Tag(BytecodeTypeKind.I32);
        switch ((BytecodeTypeKind)(info & 0xFF))
        {
            case BytecodeTypeKind.I8 or BytecodeTypeKind.I32 or BytecodeTypeKind.I64:
                whole = (long)value[1];
                real = whole;
                return true;
            case BytecodeTypeKind.F32 or BytecodeTypeKind.F64:
                real = BitConverter.Int64BitsToDouble((long)value[1]);
                isReal = true;
                return true;
            default:
                return false;
        }
    }

    internal static string Describe(ulong* value)
    {
        if (value == null) return "null";
        return Sweeper.KindOf(*value) switch
        {
            Sweeper.KindString => "a string",
            Sweeper.KindArray => "an array",
            Sweeper.KindDelegate => "a function",
            Sweeper.KindBox => ForgeCasts.ValueOf(value).GetType().Name.ToLowerInvariant() switch
            {
                "int32" => "an int", "int64" => "a long", "boolean" => "a bool", "single" => "a float", var other => "a " + other,
            },
            Sweeper.KindObject => $"'{ForgeTypes.TypeOf((int)(*value & 0xFFFFFFFF)).Name}'",
            _ => "a value",
        };
    }

    private static ForgeInstruction* Read(ForgeInstruction* ip, ulong* f, ulong* target, string name)
    {
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", $"'{name}' was read through a null");
        }

        ulong kind = Sweeper.KindOf(*target);
        if (kind is Sweeper.KindString or Sweeper.KindArray && name == "length")
        {
            long length = kind == Sweeper.KindString ? ForgeStrings.CodePoints(target) : (long)target[1];
            return Boxed(ip, f, (ulong)length, BytecodeTypeKind.I32);
        }

        if (FieldOf(ip, f, target, name) is not { } field)
        {
            if (ForgeProperties.Get(target, name, out ulong added))
            {
                f[ip->A] = added;
                return ip + 1;
            }
            if (ForgeDynamicCalls.Access(ip, f, target, "$get$" + name, [], out ForgeInstruction* next)) return next;
            f[ip->A] = 0;
            return ip + 1;
        }

        ulong word = ForgeCells.Read(target, field.Place);
        if (field.Kind == BytecodeTypeKind.Ptr)
        {
            f[ip->A] = word;
            return ip + 1;
        }

        // A struct inside: a copy of its own, as reading a struct gives one (what the `any` is handed cannot change it)
        if (field.Kind == BytecodeTypeKind.Struct)
        {
            f[ip->A] = (ulong)StructOf(f, target, field);
            return ip + 1;
        }

        return Boxed(ip, f, word, field.Kind, field.Type);
    }

    private static ForgeInstruction* Write(ForgeInstruction* ip, ulong* f, ulong* target, string name, ulong* value)
    {
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", $"'{name}' was written through a null");
        }

        if (FieldOf(ip, f, target, name) is not { } field)
        {
            if (ForgeDynamicCalls.Access(ip, f, target, "$set$" + name, [(ulong)value], out ForgeInstruction* next)) return next;
            if (Sweeper.KindOf(*target) == Sweeper.KindObject && !HasProperty(ForgeTypes.TypeOf((int)(uint)*target), name))
            {
                ForgeProperties.Set(f, target, name, value);
                return ip + 1;
            }
            return ForgeExceptions.Raise(ip, f, "System.MissingMemberException", $"{Describe(target)} has no member '{name}'");
        }

        // A struct inside: the struct given copied into it, when it is one of its class
        if (field.Kind == BytecodeTypeKind.Struct)
        {
            var inside = field.Inline == 0 ? (ulong*)ForgeCells.Read(target, field.Place) : ForgeCells.Inside(target, field.Place);
            if (inside == null || !IsOf(value, field.Inline == 0 ? (int)(uint)*inside : field.Inline))
            {
                return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"'{name}' is a '{field.Type}' and cannot hold {Describe(value)}");
            }

            ForgeStructs.CopyDeep(f, inside, value);
            return ip + 1;
        }

        ForgeTemporaries.Hold(target);
        ulong? fitted = Fit(f, value, field);
        ForgeTemporaries.Release(1);
        if (fitted is not { } word)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"'{name}' is a '{field.Type}' and cannot hold {Describe(value)}");
        }

        ForgeCells.Write(target, field.Place, word);
        return ip + 1;
    }

    // A struct an object holds, as a copy of its own
    private static ulong* StructOf(ulong* f, ulong* target, Found field)
    {
        if (field.Inline != 0) return ForgeStructs.Boxed(f, ForgeCells.Inside(target, field.Place), field.Inline);
        var held = (ulong*)ForgeCells.Read(target, field.Place);
        return held == null ? null : ForgeStructs.Copied(f, held);
    }

    // Whether a value is an object of exactly this class
    private static bool IsOf(ulong* value, int type)
        => value != null && Sweeper.KindOf(*value) == Sweeper.KindObject && (int)(uint)*value == type;

    private static ForgeInstruction* Boxed(ForgeInstruction* ip, ulong* f, ulong word, BytecodeTypeKind kind, ASLType? type = null)
    {
        ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)(type is null ? ForgeCasts.Tag(kind) : ForgeCasts.Tag(type))));
        box[1] = word;
        f[ip->A] = (ulong)box;
        return ip + 1;
    }

    // An object's field of this name: where it is, what it holds (a struct inside it its own kind); null for no field
    private static Found? FieldOf(ForgeInstruction* ip, ulong* f, ulong* target, string name)
    {
        if (Sweeper.KindOf(*target) != Sweeper.KindObject || (*target & 0xFFFFFFFF) is 0 or >= ForgeCasts.BoxTag)
        {
            return null;
        }

        TypeSymbol type = ForgeTypes.TypeOf((int)(uint)*target);
        int module = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
        nuint address = (nuint)ip;
        int index = (int)((address >> 3 ^ address >> 11) & (nuint)(Sites.Length - 1));
        FieldSite site = Sites[index] ??= new FieldSite();
        if (site.Address == (nint)ip && site.Module == module)
        {
            foreach (FieldEntry entry in site.Entries)
                if (ReferenceEquals(entry.Type, type) && entry.Name == name) return entry.Field;
        }
        else
        {
            site.Address = (nint)ip;
            site.Module = module;
            site.Next = 0;
            Array.Clear(site.Entries);
        }

        Found? found = FieldsOf(type).TryGetValue(name, out Found field) ? field : null;
        site.Entries[site.Next] = new FieldEntry(type, name, found);
        site.Next = (site.Next + 1) & (site.Entries.Length - 1);
        return found;
    }

    private static bool HasProperty(TypeSymbol type, string name)
    {
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
            if (at.Members.OfType<MethodSymbol>().Any(m => m.Name == name && (m.IsPropertyGet || m.IsPropertySet))) return true;
        return false;
    }

    private static Dictionary<string, Found> FieldsOf(TypeSymbol type)
    {
        if (Fields.TryGetValue(type, out Dictionary<string, Found>? known))
        {
            return known;
        }

        RuntimeLayout layout = RuntimeLayout.Of(type);
        var found = new Dictionary<string, Found>(StringComparer.Ordinal);
        foreach ((FieldSymbol field, int index) in layout.Indices)
        {
            ASLType held = Resolved(field.Type, type);
            BytecodeTypeKind kind = layout.StructFields[index] is not null ? BytecodeTypeKind.Struct
                : layout.References[index] ? BytecodeTypeKind.Ptr
                : BytecodeType.Of(held).Kind;
            found[field.Name] = new Found(layout.Places[index], kind, held,
                layout.Inline[index] ? ForgeTypes.Id(layout.StructFields[index]!) : 0);
        }

        Fields[type] = found;
        return found;
    }

    // The word a value is in a field of this type, or null when it does not fit
    private static ulong? Fit(ulong* f, ulong* value, Found field)
    {
        if (field.Kind == BytecodeTypeKind.Ptr)
        {
            if (value == null || field.Type.Kind is TypeKind.Any) return (ulong)value;
            if (HoldsBoxedNumber(field.Type, out ASLType element)) return FitNullable(f, value, element);
            ulong kind = Sweeper.KindOf(*value);
            return field.Type switch
            {
                { Kind: TypeKind.String } => kind == Sweeper.KindString ? (ulong)value : null,
                ArrayType array => kind == Sweeper.KindArray && HoldsItemsOf(value, array.Element) ? (ulong)value : null,
                AggregateType { Definition: var wanted } => kind is Sweeper.KindObject or Sweeper.KindDelegate
                    && (*value & 0xFFFFFFFF) is var id and > 0 and < ForgeCasts.BoxTag
                    && RuntimeRules.Derives(ForgeTypes.TypeOf((int)id), wanted) ? (ulong)value : null,
                _ => null,
            };
        }

        return FitNumber(value, field.Kind, field.Type?.Kind == TypeKind.Char);
    }

    /// <summary>Whether an array's items are laid out as those of an array of this: code that knows it as one can read it.</summary>
    internal static bool HoldsItemsOf(ulong* array, ASLType element)
        => Layout.StructOf(element) is not null
            ? (uint)*array == (uint)ForgeArrays.Info(element) : ItemKind(array) == BytecodeType.Of(element).Kind;

    private static bool IsPosition(ulong* target, string key)
        => target != null && Sweeper.KindOf(*target) == Sweeper.KindArray && long.TryParse(key, out _);

    // A position that is text: the member's name
    private static string? Key(ulong* at) => at != null && Sweeper.KindOf(*at) == Sweeper.KindString ? ForgeStrings.Span(at).ToString() : null;

    private static bool Position(ForgeInstruction* ip, ulong* f, ulong* array, ulong* at, out long index, out ForgeInstruction* fault)
    {
        index = 0;
        fault = null;
        if (array == null)
        {
            fault = ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "an item was read through a null");
            return false;
        }

        if (Sweeper.KindOf(*array) != Sweeper.KindArray)
        {
            fault = ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", $"{Describe(array)} cannot be indexed");
            return false;
        }

        if (Key(at) is { } text && long.TryParse(text, out long parsed))
        {
            index = parsed;
        }
        else if (!Number(at, out index, out double real, out bool isReal) || isReal && real != Math.Floor(real))
        {
            fault = ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"an array's position is a whole number, not {Describe(at)}");
            return false;
        }
        else if (isReal)
        {
            index = (long)real;
        }

        if ((ulong)index >= array[1])
        {
            fault = ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
            return false;
        }

        return true;
    }

    private static string NumberType(BytecodeTypeKind kind) => kind switch
    {
        BytecodeTypeKind.I1 => "bool", BytecodeTypeKind.I8 => "byte", BytecodeTypeKind.I32 => "int",
        BytecodeTypeKind.F32 => "float", BytecodeTypeKind.F64 => "double", _ => "long",
    };

    private static double CoercedNumber(ulong* value)
    {
        if (value == null) return 0;
        if (IsFlag(value, out bool flag)) return flag ? 1 : 0;
        if (!IsText(value)) return double.NaN;
        ReadOnlySpan<char> text = Text(value).Trim();
        if (text.Length == 0) return 0;
        if (text.Length > 2 && text[0] == '0')
        {
            int radix = text[1] switch { 'x' or 'X' => 16, 'b' or 'B' => 2, 'o' or 'O' => 8, _ => 0 };
            if (radix != 0)
            {
                double whole = 0;
                foreach (char c in text[2..])
                {
                    int digit = c is >= '0' and <= '9' ? c - '0' : c is >= 'a' and <= 'f' ? c - 'a' + 10
                        : c is >= 'A' and <= 'F' ? c - 'A' + 10 : -1;
                    if (digit < 0 || digit >= radix) return double.NaN;
                    whole = whole * radix + digit;
                }
                return whole;
            }
        }
        return double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double number) ? number : double.NaN;
    }

    private static bool IsFlag(ulong* value, out bool flag)
    {
        flag = false;
        if (value == null || Sweeper.KindOf(*value) != Sweeper.KindBox) return false;
        uint info = (uint)(*value & 0xFFFFFFFF);
        if (info != (uint)ForgeCasts.Tag(BytecodeTypeKind.I1)) return false;
        flag = value[1] != 0;
        return true;
    }

    private static bool IsText(ulong* value) => value != null && Sweeper.KindOf(*value) == Sweeper.KindString;

    private static ReadOnlySpan<char> Text(ulong* value) => IsText(value) ? ForgeStrings.Span(value) : default;

    // A value as text, for `+` with a string
    private static string TextOf(ulong* f, ulong* value)
    {
        if (value == null) return "null";
        return Sweeper.KindOf(*value) switch
        {
            Sweeper.KindString => ForgeStrings.Span(value).ToString(),
            Sweeper.KindBox => ForgeStrings.Span(TextOfBox(f, value)).ToString(),
            _ => Describe(value),
        };
    }

    // Inline: the class of a struct in the object's own words, 0 for anything else
    private readonly record struct Found(int Place, BytecodeTypeKind Kind, ASLType Type, int Inline);

    private readonly record struct FieldEntry(TypeSymbol? Type, string? Name, Found? Field);

    private struct FieldHit
    {
        public ForgeInstruction* Address;
        public ulong Receiver;
        public int Place;
        public uint Tag;
        public BytecodeTypeKind Kind;

        // A plain number or flag, and a field that holds anything
        public bool Number;
        public bool Open;
    }

    private sealed class FieldSite
    {
        public nint Address;
        public int Module;
        public int Next;
        public readonly FieldEntry[] Entries = new FieldEntry[4];
    }
}
