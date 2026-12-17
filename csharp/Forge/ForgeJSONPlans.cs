#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>A field of a class, as JSON sees it.</summary>
/// <param name="Name">Its name.</param>
/// <param name="Quoted">Its name quoted, as it is written before its value.</param>
/// <param name="Place">Where in the object it is.</param>
/// <param name="Kind">What it is held as; a struct, when it is one in the object's own words.</param>
/// <param name="Type">Its type, what the class was made with filled in.</param>
/// <param name="Declared">Its type as it was declared: what a parsed value is made for.</param>
/// <param name="Optional">Whether it may be left out.</param>
internal sealed record JSONField(string Name, string Quoted, int Place, BytecodeTypeKind Kind, ASLType Type, ASLType Declared, bool Optional);

/// <summary>A class, as JSON sees it.</summary>
/// <param name="Fields">Its fields, in their order.</param>
/// <param name="Words">How many words its objects hold.</param>
/// <param name="Items">A List's field that holds its items (its word), or -1: a List is written as an array.</param>
/// <param name="Count">A List's field that says how many there are, or -1.</param>
internal sealed record JSONPlan(JSONField[] Fields, int Words, int Items, int Count);

/// <summary>
/// What JSON keeps of a class, worked out once for each instead of for every object written or read: its fields in
/// their order with their names as JSON writes them, and the object type each set of keys makes.
/// </summary>
internal static class ForgeJSONPlans
{
    // How many sets of keys are remembered before they are let go of and met anew
    private const int MostShapes = 4096;

    private static readonly Dictionary<int, JSONPlan> Plans = [];
    private static readonly Dictionary<List<(string Name, ASLType Type)>, ASLType> Shapes = new(new SameKeys());

    /// <summary>Forgets the classes' plans: a script is gone, and its classes' numbers are free for others.</summary>
    public static void Forget() => Plans.Clear();

    /// <summary>Drops the key lookup when a generated type has been reclaimed.</summary>
    public static void ForgetShapes() => Shapes.Clear();

    /// <summary>A class's plan, by its number.</summary>
    public static JSONPlan Of(int id)
    {
        if (!Plans.TryGetValue(id, out JSONPlan? plan)) Plans[id] = plan = Plan(ForgeTypes.TypeOf(id));
        return plan;
    }

    /// <summary>The object type with these keys in this order, if it was made before.</summary>
    public static ASLType? KnownShape(List<(string Name, ASLType Type)> keys) => Shapes.GetValueOrDefault(keys);

    /// <summary>Remembers the object type these keys make.</summary>
    public static void KeepShape(List<(string Name, ASLType Type)> keys, ASLType shape)
    {
        if (Shapes.Count >= MostShapes) Shapes.Clear();
        Shapes[keys] = shape;
    }

    private static JSONPlan Plan(TypeSymbol type)
    {
        RuntimeLayout layout = RuntimeLayout.Of(type);
        JSONField[] fields =
        [
            .. layout.Indices.OrderBy(p => p.Value).Select(p =>
            {
                ASLType held = ForgeDynamic.Resolved(p.Key.Type, type);
                BytecodeTypeKind kind = layout.Inline[p.Value] ? BytecodeTypeKind.Struct
                    : layout.References[p.Value] || layout.StructFields[p.Value] is not null
                    ? BytecodeTypeKind.Ptr
                    : BytecodeType.Of(held).Kind;
                return new JSONField(p.Key.Name, ForgeJSONObjects.Quoted(p.Key.Name), layout.Places[p.Value], kind, held, p.Key.Type, p.Key.IsOptional);
            }),
        ];
        bool list = (type.InstantiatedFrom ?? type).QualifiedName == "System.Collections.List";
        int At(string name) => list && Array.Find(fields, field => field.Name == name) is { } found ? ForgeCells.OffsetOf(found.Place) / sizeof(ulong) : -1;
        return new JSONPlan(fields, ForgeCells.WordsOf(layout.Bytes), At("items"), At("_count"));
    }

    internal sealed class SameKeys : IEqualityComparer<List<(string Name, ASLType Type)>>
    {
        public bool Equals(List<(string Name, ASLType Type)>? a, List<(string Name, ASLType Type)>? b)
        {
            if (a is null || b is null || a.Count != b.Count) return ReferenceEquals(a, b);
            for (int i = 0; i < a.Count; i++)
            {
                if (!ReferenceEquals(a[i].Type, b[i].Type) || a[i].Name != b[i].Name) return false;
            }

            return true;
        }

        public int GetHashCode(List<(string Name, ASLType Type)> keys)
        {
            var hash = default(HashCode);
            foreach ((string name, _) in keys) hash.Add(name);
            return hash.ToHashCode();
        }
    }
}
