#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>An array's element type, kept with its width and reference bit in the heap header.</summary>
internal static unsafe class ForgeArrays
{
    private const int TypeShift = 9;
    private static readonly TypeSystem Types = new();
    private static readonly Dictionary<ASLType, int> Ids = [];
    private static readonly List<ASLType> Elements = [null!];
    private static readonly Stack<int> Free = [];

    public static ASLType Element(ulong* array) => Elements[(int)((uint)*array >> TypeShift)];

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
