#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>An array's element type, kept with its width and reference bit in the heap header.</summary>
internal static unsafe class ForgeArrays
{
    private const int TypeShift = 10;
    private static readonly TypeSystem Types = new();
    private static readonly Dictionary<ASLType, int> Ids = [];
    private static readonly List<ASLType> Elements = [null!];
    private static readonly Stack<int> Free = [];

    // By id: the class each element's plain struct is, 0 for anything else. What the collector reads
    private static int* _structs = (int*)NativeMemory.AllocZeroed(64 * sizeof(int));
    private static int _room = 64;

    public static ASLType Element(ulong* array) => Elements[(int)((uint)*array >> TypeShift)];

    /// <summary>The struct an array's elements are, in the array one after another (<see cref="Sweeper.ArrayOfStructs"/>).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int StructOf(ulong header) => _structs[(uint)header >> TypeShift];

    /// <summary>The words an array of these takes after its header and length.</summary>
    public static long WordsFor(ulong info, long length)
        => (length * StrideOf(info) + 7) / 8;

    /// <summary>The bytes from one element of an array to the next.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long StrideOf(ulong info)
        => (info & Sweeper.ArrayOfStructs) != 0 ? ForgeTypes.Infos[StructOf(info)].Bytes : (long)(info & 0xFF);

    /// <summary>The element of an array of plain structs, as code holds a struct: the word before its first value.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Place(ulong* array, long index) => (ulong*)((byte*)(array + 1) + index * StrideOf(*array));

    // A raw array used as storage can trace references without declaring an element class.
    internal static ASLType? DeclaredElement(ulong header)
    {
        int id = (int)((uint)header >> TypeShift);
        return id < Elements.Count ? Elements[id] : null;
    }

    public static ASLType Primitive(TypeKind kind) => Types.PrimitiveOf(kind);

    public static ulong Info(TypeKind kind) => Info(Types.PrimitiveOf(kind));

    public static ulong Info(TypeSymbol aggregate) => Info(Types.Aggregate(aggregate));

    public static ulong Info(ASLType element)
    {
        element = Canonical(element);
        if (!Ids.TryGetValue(element, out int id))
        {
            if (Free.Count > 0)
            {
                id = Free.Pop();
                Elements[id] = element;
            }
            else
            {
                id = Elements.Count;
                Elements.Add(element);
            }
            Ids[element] = id;
            if (id >= _room)
            {
                int room = _room * 2;
                while (room <= id) room *= 2;
                _structs = (int*)NativeMemory.Realloc(_structs, (nuint)room * sizeof(int));
                _room = room;
            }

            _structs[id] = RuntimeLayout.PlainStruct(element) is { } held ? ForgeTypes.Id(held) : 0;
        }

        if (_structs[id] != 0)
        {
            return ((ulong)id << TypeShift) | Sweeper.ArrayOfStructs;
        }

        BytecodeType storage = BytecodeType.Of(element);
        return ((ulong)id << TypeShift) | (uint)storage.Width | (storage.IsTraced ? Sweeper.ArrayOfReferences : 0UL);
    }

    public static void Forget(Owned owned)
    {
        foreach (ASLType element in Ids.Keys.Where(owned.Mentions).ToList())
        {
            int id = Ids[element];
            Ids.Remove(element);
            Elements[id] = null!;
            Free.Push(id);
        }
        Types.Forget(owned);
    }

    internal static ASLType Canonical(ASLType type) => type switch
    {
        PrimitiveType when type.ToString() == "object" => Types.Object,
        PrimitiveType => Types.PrimitiveOf(type.Kind),
        LiteralType literal => Types.Literal(Canonical(literal.Base), literal.Value, literal.Text),
        ArrayType array => Types.Array(Canonical(array.Element), array.Rank),
        NullableType nullable => Types.Nullable(Canonical(nullable.Element)),
        UnionType union => Types.Union(union.Members.Select(Canonical)),
        AggregateType aggregate => Types.Aggregate(aggregate.Definition, aggregate.TypeArguments.Select(Canonical).ToArray()),
        _ => type,
    };
}
