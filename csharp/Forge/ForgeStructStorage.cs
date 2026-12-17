#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using System.Runtime.InteropServices;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>A struct behind a field's word rather than in its object's own words: that word, where the struct is and its
/// header, all from the start of the object it is in.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct ForgeNestedStruct
{
    public long Field;
    public long Offset;
    public ulong Header;

    /// <summary>The words the struct has when it is a plain one, its pointer good for code that knows it as that; 0 when it is not.</summary>
    public long Plain;
}

/// <summary>An object's storage as code reads it: this, then each struct behind a field (<see cref="ForgeNestedStruct"/>).</summary>
[StructLayout(LayoutKind.Sequential)]
internal unsafe struct ForgeStructPlan
{
    /// <summary>The words it takes, the header's among them.</summary>
    public long Words;
    public long NestedCount;

    public static ForgeNestedStruct* Nested(ForgeStructPlan* plan) => (ForgeNestedStruct*)(plan + 1);
}

/// <summary>A class or struct and the structs it holds, allocated together.</summary>
/// <remarks>
/// <para>
/// A plain struct (<see cref="RuntimeLayout.IsPlain"/>) is its values and nothing else, wherever it is: in an object's
/// own words, in an array's, in the statics', in a frame. What code holds of one is a pointer to the word before its
/// first value, so a field of it is as many bytes on as it would be from an object's header; that word is whatever
/// comes before it and is never read. Only one allocated on its own (a copy put in an `any`, one given back by a
/// function) has a header there.
/// </para>
/// <para>
/// Any other struct is an object inside its owner's allocation: the field's word points at it, and it has a header of
/// its own, with a pointer to the owner before that. Which is what a generic struct needs, whose arguments its field
/// does not say until the first is put there, and a field declared a type parameter, which is one word in every class
/// made from the generic one.
/// </para>
/// </remarks>
internal sealed unsafe class ForgeStructStorage
{
    private static readonly Dictionary<TypeSymbol, ForgeStructStorage> Layouts = [];

    /// <summary>Every struct behind a field, at any depth.</summary>
    public IReadOnlyList<ForgeNestedStruct> Nested { get; }

    /// <summary>The words that hold references, those of the plain structs inside and those that point at the others.</summary>
    public IReadOnlyList<int> References { get; }

    /// <summary>The same of a plain struct whose values are each a word of a frame.</summary>
    public IReadOnlyList<int> FrameReferences { get; }

    /// <summary>Words occupied by the header, the fields and the structs behind them.</summary>
    public int Words { get; }

    private ForgeStructStorage(TypeSymbol type, HashSet<TypeSymbol> path)
    {
        if (!path.Add(type))
        {
            throw new InvalidOperationException($"struct '{type.QualifiedName}' contains itself by value");
        }

        RuntimeLayout fields = RuntimeLayout.Of(type);
        var nested = new List<ForgeNestedStruct>();
        var references = new List<int>();
        var frameReferences = new List<int>();
        int words = 1 + ForgeCells.WordsOf(fields.Bytes);
        for (int i = 0; i < fields.StructFields.Length; i++)
        {
            int at = ForgeCells.OffsetOf(fields.Places[i]) / sizeof(ulong);
            if (fields.StructFields[i] is not { } child)
            {
                if (!fields.References[i]) continue;
                references.Add(at);
                frameReferences.Add(fields.Words[i]);
                continue;
            }

            ForgeStructStorage layout = Get(child, path);
            if (fields.Inline[i])
            {
                references.AddRange(layout.References.Select(r => at + r - 1));
                frameReferences.AddRange(layout.FrameReferences.Select(r => fields.Words[i] + r - 1));
                continue;
            }

            // One owner pointer immediately before each embedded header.
            int start = words + 1;
            references.Add(at);
            nested.Add(new ForgeNestedStruct
            {
                Field = at,
                Offset = start,
                Header = Sweeper.Header(Sweeper.KindObject, (uint)ForgeTypes.Id(child)) | Sweeper.EmbeddedBit,
                Plain = RuntimeLayout.IsPlain(child) ? layout.Words : 0,
            });
            nested.AddRange(layout.Nested.Select(n => n with { Field = start + n.Field, Offset = start + n.Offset }));
            words = checked(words + 1 + layout.Words);
        }

        Words = words;
        Nested = nested;
        References = references;
        FrameReferences = frameReferences;
        path.Remove(type);
    }

    public static ForgeStructStorage Of(TypeSymbol type) => Get(type, []);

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

    /// <summary>What running code reads of it, in native memory of its own.</summary>
    public ForgeStructPlan* Plan()
    {
        var plan = (ForgeStructPlan*)NativeMemory.Alloc((nuint)(sizeof(ForgeStructPlan) + (Nested.Count * sizeof(ForgeNestedStruct))));
        *plan = new ForgeStructPlan { Words = Words, NestedCount = Nested.Count };
        for (int i = 0; i < Nested.Count; i++) ForgeStructPlan.Nested(plan)[i] = Nested[i];
        return plan;
    }
}
