#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>Type tests (`is`, `as`, a cast) and boxes, as the interpreter has them.</summary>
/// <remarks>
/// <para>
/// A test site has a table: [how many class ids it covers][a flag per id], each flag the interpreter's
/// own answer (Interpreter.Derives) for that class, worked out when the site is lowered. A class
/// numbered later is asked about when first met. A string passes only a test for <c>String</c>, an array
/// none, a null none (though a cast lets a null through).
/// </para>
/// <para>
/// A box is a heap block of its own kind: its header carries the boxed type's id, its second word the
/// value.
/// </para>
/// </remarks>
internal static unsafe class ForgeCasts
{
    /// <summary>The mark: a box whose info has it holds a number of the kind in its low byte.</summary>
    public const uint BoxTag = 0xFF000000;

    private static readonly List<TypeSymbol?> Targets = [];

    // Each module's sites, freed with it, and the slots free to be used again
    private static readonly Dictionary<int, List<int>> SitesOf = [];
    private static readonly Stack<int> FreeSites = [];

    internal static readonly int CharTag = Tag(Bytecode.BytecodeTypeKind.I32) | 0x100;

    /// <summary>Forgets a module's sites (it is gone): their slots are used again.</summary>
    public static void Forget(int module)
    {
        if (SitesOf.Remove(module, out List<int>? sites))
        {
            foreach (int site in sites)
            {
                Targets[site] = null;
                FreeSites.Push(site);
            }
        }
    }

    /// <summary>A site's table, for this target type.</summary>
    public static long* Table(ForgeModule module, TypeSymbol target, out int site)
    {
        if (FreeSites.Count > 0)
        {
            site = FreeSites.Pop();
            Targets[site] = target;
        }
        else
        {
            site = Targets.Count;
            Targets.Add(target);
        }

        if (!SitesOf.TryGetValue(module.Id, out List<int>? sites))
        {
            SitesOf[module.Id] = sites = [];
        }

        sites.Add(site);
        int count = ForgeTypes.Count;
        var table = (long*)module.Allocate((count + 1) * sizeof(long));
        table[0] = count;
        var flags = (byte*)(table + 1);
        for (int id = 1; id < count; id++)
        {
            flags[id] = RuntimeRules.Derives(ForgeTypes.TypeOf(id), target) ? (byte)1 : (byte)0;
        }

        return table;
    }

    /// <summary>What a test against a type with no class behind it looks for: 0 for a type that has one.</summary>
    public static int PrimitiveCode(ASLType type) => type.Kind switch
    {
        TypeKind.String => 1,
        TypeKind.Bool => 3,
        TypeKind.Int => 4,
        TypeKind.Long => 5,
        TypeKind.Double => 6,
        TypeKind.Float => 7,
        TypeKind.Byte => 8,
        TypeKind.Char => 9,

        // `any[]`: an array of references, whatever they are
        _ when type is ArrayType { Element.Kind: TypeKind.Any } => 10,
        _ when type is ArrayType => 11,
        _ => 0,
    };

    public static ForgeInstruction* IsPrimitive(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = IsOfPrimitive((ulong*)f[ip->B], ip->D) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* CastArray(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        ArrayType type = ForgeModule.Of(((ForgeCallee*)f[ForgeStack.CalleeWord])->Module)!.ArrayCasts[ip->D];
        if (!FitsReference(value, type))
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"{ForgeDynamic.Describe(value)} is not a '{type}'");
        f[ip->A] = (ulong)value;
        return ip + 1;
    }

    public static ForgeInstruction* CastPrimitive(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        if (value != null && !IsOfPrimitive(value, ip->D))
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"{ForgeDynamic.Describe(value)} is not {(ip->D == 1 ? "a string" : "an array")}");
        f[ip->A] = (ulong)value;
        return ip + 1;
    }

    // `as string`: the string, or null
    public static ForgeInstruction* AsPrimitive(ForgeInstruction* ip, ulong* f)
    {
        var block = (ulong*)f[ip->B];
        f[ip->A] = IsOfPrimitive(block, ip->D) ? (ulong)block : 0UL;
        return ip + 1;
    }

    // Is: a flag. D is the site.
    public static ForgeInstruction* Is(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Passes((ulong*)f[ip->B], ip->Table, ip->D) ? 1UL : 0UL;
        return ip + 1;
    }

    // As: the object, or null
    public static ForgeInstruction* As(ForgeInstruction* ip, ulong* f)
    {
        var block = (ulong*)f[ip->B];
        f[ip->A] = Passes(block, ip->Table, ip->D) ? (ulong)block : 0UL;
        return ip + 1;
    }

    // A cast: null passes, anything else must pass or it is a fault
    public static ForgeInstruction* Cast(ForgeInstruction* ip, ulong* f)
    {
        var block = (ulong*)f[ip->B];
        if (block != null && !Passes(block, ip->Table, ip->D))
        {
            // An object of another object type is made this one, field by field
            TypeSymbol target = Targets[ip->D]!;
            if (target.IsShape && Sweeper.KindOf(*block) == Sweeper.KindObject && (*block & 0xFFFFFFFF) is var id and > 0
                && ForgeTypes.TypeOf((int)id).IsShape)
            {
                ulong* made = ForgeJSONObjects.Reshape(f, block, target, out string? fault);
                if (made == null)
                {
                    return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", fault!);
                }

                f[ip->A] = (ulong)made;
                return ip + 1;
            }

            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException",
                $"'{ClassName(block)}' is not a '{target.Name}'");
        }

        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    /// <summary>What a number's box carries instead of a class id: the kind of number, under a mark no id
    /// reaches.</summary>
    public static int Tag(Bytecode.BytecodeTypeKind kind) => unchecked((int)(BoxTag | (uint)kind));

    /// <summary>A box's value as a host value: by the kind its tag names, else as a long.</summary>
    public static object ValueOf(ulong* box)
    {
        uint info = (uint)(*box & 0xFFFFFFFF);
        ulong word = box[1];
        if ((info & BoxTag) != BoxTag)
        {
            return (long)word;
        }

        if (info == (uint)CharTag) return CharText(word);
        return (Bytecode.BytecodeTypeKind)(info & 0xFF) switch
        {
            Bytecode.BytecodeTypeKind.I1 => word != 0,
            Bytecode.BytecodeTypeKind.I8 => (byte)word,
            Bytecode.BytecodeTypeKind.I32 => (int)(long)word,
            Bytecode.BytecodeTypeKind.F32 => (float)BitConverter.UInt64BitsToDouble(word),
            Bytecode.BytecodeTypeKind.F64 => BitConverter.UInt64BitsToDouble(word),
            _ => (long)word,
        };
    }

    // A box: C is the boxed type's id
    public static ForgeInstruction* Box(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ip->C));
        block[1] = f[ip->B];
        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // An unbox: of a box, its value, fitted to the local it lands in; of a null or anything else, a fault
    public static ForgeInstruction* Unbox<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var block = (ulong*)f[ip->B];

        // A number or a flag read out of an `any` that holds nothing (a member not there, JSON's null) is 0 or false,
        // and a `T?`'s value (C) taken when it has none is an exception
        if (block == null && ip->C != 0)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the value of a null was read (it holds none)");
        }

        if (block == null && ip->D != 0)
        {
            f[ip->A] = 0;
            return ip + 1;
        }

        if (block == null || Sweeper.KindOf(*block) != Sweeper.KindBox)
        {
            return block == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "unboxed a null")
                : ForgeExceptions.Raise(ip, f, "System.InvalidCastException", "the value was not boxed");
        }

        // A number's box gives its number as the kind wanted (D): an int read as a double is that number, not its bits
        uint info = (uint)(*block & 0xFFFFFFFF);
        if ((info & BoxTag) == BoxTag && ip->D != 0)
        {
            ulong? fitted = ForgeDynamic.FitNumber(block, (Bytecode.BytecodeTypeKind)(ip->D & 0xFF), ip->D == CharTag);
            if (fitted is null)
            {
                return ForgeExceptions.Raise(ip, f, "System.InvalidCastException",
                    $"{ForgeDynamic.Describe(block)} is not {((Bytecode.BytecodeTypeKind)ip->D) switch { Bytecode.BytecodeTypeKind.I1 => "a bool", Bytecode.BytecodeTypeKind.I8 => "a byte", Bytecode.BytecodeTypeKind.I32 => "an int", Bytecode.BytecodeTypeKind.I64 => "a long", Bytecode.BytecodeTypeKind.F32 => "a float", _ => "a double" }}");
            }

            f[ip->A] = TFit.Fit((long)fitted.Value);
            return ip + 1;
        }

        f[ip->A] = TFit.Fit((long)block[1]);
        return ip + 1;
    }

    internal static bool FitsReference(ulong* value, ASLType type)
    {
        if (value == null || type.Kind == TypeKind.Any) return true;
        ulong kind = Sweeper.KindOf(*value);
        if (type.Kind == TypeKind.String) return kind == Sweeper.KindString;
        if (type is NullableType { Element: var held } && Bytecode.Layout.StructOf(held) is not null) return FitsReference(value, held);
        if (type is NullableType nullable) return ForgeDynamic.FitNumber(value, Bytecode.BytecodeType.Of(nullable.Element).Kind) is not null;
        if (type is ArrayType array)
        {
            if (kind != Sweeper.KindArray) return false;
            Bytecode.BytecodeTypeKind wanted = Bytecode.BytecodeType.Of(array.Element).Kind;
            if (RuntimeLayout.PlainStruct(array.Element) is not null) return (uint)*value == (uint)ForgeArrays.Info(array.Element);
            if (wanted == Bytecode.BytecodeTypeKind.Struct) wanted = Bytecode.BytecodeTypeKind.Ptr;
            if (ForgeDynamic.ItemKind(value) != wanted) return false;
            if (wanted == Bytecode.BytecodeTypeKind.Ptr)
            {
                for (int i = 0; i < (int)value[1]; i++)
                    if (!FitsReference((ulong*)value[2 + i], array.Element)) return false;
            }
            return true;
        }
        if (type is AggregateType aggregate)
        {
            uint id = (uint)*value;
            if (kind is not (Sweeper.KindObject or Sweeper.KindForeign or Sweeper.KindDelegate) || id == 0 || id >= BoxTag) return false;
            TypeSymbol found = ForgeTypes.TypeOf((int)id);
            return RuntimeRules.Derives(found, aggregate.Definition)
                || found.InstantiatedFrom == aggregate.Definition && found.TypeArguments.SequenceEqual(aggregate.TypeArguments);
        }
        return false;
    }

    internal static string CharText(ulong word) => Rune.TryCreate((int)word, out Rune rune) ? rune.ToString() : "\uFFFD";

    internal static int Tag(ASLType type) => type.Kind == TypeKind.Char ? CharTag
        : type is AggregateType { Definition.AggregateKind: AggregateKind.Enum } enumeration ? ForgeTypes.Id(enumeration.Definition)
        : Tag(Bytecode.BytecodeType.Of(type).Kind);

    private static bool Passes(ulong* block, long* table, int site)
    {
        if (block == null)
        {
            return false;
        }

        ulong kind = Sweeper.KindOf(*block);
        TypeSymbol target = Targets[site]!;
        if (kind == Sweeper.KindString)
        {
            return string.Equals(target.Name, "String", StringComparison.Ordinal);
        }

        if (kind != Sweeper.KindObject && kind != Sweeper.KindBox && kind != Sweeper.KindDelegate && kind != Sweeper.KindForeign)
        {
            return false;
        }

        long id = (long)(*block & 0xFFFFFFFF);
        if (id == 0)
        {
            // A delegate made without its type
            return false;
        }

        if (((uint)id & BoxTag) == BoxTag)
        {
            // A boxed number is no class's object
            return false;
        }

        if (kind == Sweeper.KindForeign) return RuntimeRules.Derives(ForgeTypes.TypeOf((int)id), target);

        return id < table[0]
            ? ((byte*)(table + 1))[id] != 0
            : RuntimeRules.Derives(ForgeTypes.TypeOf((int)id), target);
    }

    // What the interpreter names an object's class in a message: its class's name, nothing for a string
    // or an array (they have none)
    private static string ClassName(ulong* block)
    {
        ulong kind = Sweeper.KindOf(*block);
        int id = (int)(*block & 0xFFFFFFFF);
        return (kind == Sweeper.KindObject || kind == Sweeper.KindBox) && id > 0 ? ForgeTypes.TypeOf(id).Name : string.Empty;
    }

    // Whether a value is of a type with no class: a string, a boxed number of that kind
    private static bool IsOfPrimitive(ulong* block, int code)
    {
        if (block == null)
        {
            return false;
        }

        ulong kind = Sweeper.KindOf(*block);
        if (code == 11) return kind == Sweeper.KindArray;
        if (code == 10)
        {
            return kind == Sweeper.KindArray && (*block & Sweeper.ArrayOfReferences) != 0;
        }

        if (code == 1)
        {
            return kind == Sweeper.KindString;
        }

        if (kind != Sweeper.KindBox)
        {
            return false;
        }

        uint info = (uint)(*block & 0xFFFFFFFF);
        if ((info & BoxTag) != BoxTag)
        {
            return false;
        }

        var boxed = (Bytecode.BytecodeTypeKind)(info & 0xFF);
        return code switch
        {
            3 => boxed == Bytecode.BytecodeTypeKind.I1,
            4 => boxed == Bytecode.BytecodeTypeKind.I32 && info != (uint)CharTag,
            9 => info == (uint)CharTag,
            5 => boxed == Bytecode.BytecodeTypeKind.I64,
            6 => boxed == Bytecode.BytecodeTypeKind.F64,
            7 => boxed == Bytecode.BytecodeTypeKind.F32,
            8 => boxed == Bytecode.BytecodeTypeKind.I8,
            _ => false,
        };
    }
}
