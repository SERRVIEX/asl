#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>A class or struct and its nested value fields, allocated together.</summary>
/// <remarks>
/// Field words and struct pointers keep their existing ABI. Each nested struct has its ordinary header
/// and fields inside the owner's allocation, preceded by a pointer to that allocation. This is contiguous
/// storage without changing ref/out, host marshalling or portable bytecode. Numeric fields still occupy
/// eight-byte words; the pointer slots and embedded headers are retained.
/// </remarks>
internal sealed unsafe class ForgeStructStorage
{
    private static readonly Dictionary<TypeSymbol, ForgeStructStorage> Layouts = [];

    private readonly (int Field, long Offset, ForgeStructStorage Layout)[] _nested;
    private readonly int _type;

    /// <summary>Words occupied by the header, fields and embedded nested structs.</summary>
    public long Words { get; }

    private ForgeStructStorage(TypeSymbol type, HashSet<TypeSymbol> path)
    {
        if (!path.Add(type))
        {
            throw new InvalidOperationException($"struct '{type.QualifiedName}' contains itself by value");
        }

        _type = ForgeTypes.Id(type);
        RuntimeLayout fields = RuntimeLayout.Of(type);
        var nested = new List<(int, long, ForgeStructStorage)>();
        long words = 1 + fields.Shapes.Length;
        for (int i = 0; i < fields.StructFields.Length; i++)
        {
            if (fields.StructFields[i] is not { } child) continue;
            ForgeStructStorage layout = Get(child, path);
            // One owner pointer immediately before each embedded header.
            nested.Add((1 + i, words + 1, layout));
            words = checked(words + 1 + layout.Words);
        }

        Words = words;
        _nested = [.. nested];
        path.Remove(type);
    }

    public static ForgeStructStorage Of(TypeSymbol type)
        => Layouts.TryGetValue(type, out ForgeStructStorage? layout) ? layout : Get(type, []);

    private static ForgeStructStorage Get(TypeSymbol type, HashSet<TypeSymbol> path)
    {
        if (Layouts.TryGetValue(type, out ForgeStructStorage? layout)) return layout;
        layout = new ForgeStructStorage(type, path);
        Layouts[type] = layout;
        return layout;
    }

    public static void Forget(Owned owned)
    {
        foreach (TypeSymbol type in Layouts.Keys.Where(owned.Owns).ToList()) Layouts.Remove(type);
    }

    /// <summary>Initializes a zeroed allocation; it performs no script allocations or collection.</summary>
    public void Initialize(ulong* block, ulong* owner, bool embedded)
    {
        if (embedded)
        {
            block[-1] = (ulong)owner;
            block[0] = Sweeper.Header(Sweeper.KindObject, (uint)_type) | Sweeper.EmbeddedBit;
        }

        foreach ((int field, long offset, ForgeStructStorage layout) in _nested)
        {
            ulong* child = block + offset;
            block[field] = (ulong)child;
            layout.Initialize(child, owner, embedded: true);
        }
    }
}
