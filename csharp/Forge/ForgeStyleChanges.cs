#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// What changed between an element's last style and its style now, worked out at once (<c>React.Commit.changes</c>): asked
/// of every element a render touches, it was most of what opening a screen cost when the library did it entry by entry.
/// </summary>
internal static unsafe class ForgeStyleChanges
{
    // A field of an object type, as a style's entry is read from it
    private sealed record Entry(string Name, int Place, BytecodeTypeKind Kind, ASLType Type);

    // What an object's class is to a style: its entries (an object written { ... }); Live, a style that changes by itself,
    // told apart from the render (Commit.lives); or Other, which the library asks itself
    private sealed record Shape(Entry[] Entries);

    private static readonly Shape Live = new([]);
    private static readonly Shape Other = new([]);
    private static readonly Shape Empty = new([]);
    private static readonly Dictionary<int, Shape> Shapes = [];

    // An entry's value: a reference, or a field's own word
    private readonly record struct Held(ulong Word, Entry? Field)
    {
        public bool IsReference => Field is null || Field.Kind == BytecodeTypeKind.Ptr;
    }

    /// <summary>Forgets what was found of a script's classes, once the script is gone.</summary>
    public static void Forget() => Shapes.Clear();

    // Changes: A the entries that changed from the style B to the style C, each its name then its value as the host reads
    // it ("" taken away), in a string[]; null when a style holds something that is no plain object
    public static ForgeInstruction* Changes(ForgeInstruction* ip, ulong* f)
    {
        List<string>? parts = Between((ulong*)f[ip->B], (ulong*)f[ip->C]);
        f[ip->A] = parts is null ? 0UL : (ulong)ForgeLibrary.NewStrings(f, parts);
        return ip + 1;
    }

    // Nothing here allocates on the script's heap: what is read stays where it is
    private static List<string>? Between(ulong* was, ulong* now)
    {
        List<(string Name, Held Value)> before = [], after = [];
        if (!Flatten(was, before, 0) || !Flatten(now, after, 0)) return null;

        List<string> parts = [];
        foreach ((string name, Held value) in after)
        {
            int at = Find(before, name);
            if (at >= 0 && Same(before[at].Value, value)) continue;
            if (Shown(value) is not { } shown) return null;
            if (at >= 0)
            {
                if (Shown(before[at].Value) is not { } last) return null;
                if (last == shown) continue;
            }

            parts.Add(name);
            parts.Add(shown);
        }

        foreach ((string name, _) in before)
        {
            if (Find(after, name) >= 0) continue;
            parts.Add(name);
            parts.Add(string.Empty);
        }

        return parts;
    }

    // Its entries in the order first met, each the last object's that gives it something; false when one of its objects
    // is nothing a style is made of
    private static bool Flatten(ulong* style, List<(string Name, Held Value)> into, int depth)
    {
        if (style == null) return true;
        if (depth > 32) return false;
        switch (Sweeper.KindOf(*style))
        {
            case Sweeper.KindArray when ForgeDynamic.ItemKind(style) == BytecodeTypeKind.Ptr:
                for (long i = 0; i < (long)style[1]; i++)
                {
                    if (!Flatten((ulong*)style[2 + i], into, depth + 1)) return false;
                }

                return true;
            case Sweeper.KindObject:
                break;
            default:
                return false;
        }

        Shape shape = ShapeOf((int)(*style & 0xFFFFFFFF));
        if (ReferenceEquals(shape, Other)) return false;
        if (ReferenceEquals(shape, Live)) return true;
        foreach (Entry entry in shape.Entries)
        {
            ulong word = ForgeCells.Read(style, entry.Place);
            if (entry.Kind != BytecodeTypeKind.Ptr || word != 0) Put(into, entry.Name, new Held(word, entry));
        }

        ReadOnlySpan<ulong> pairs = ForgeProperties.Pairs(style);
        for (int i = 0; i + 1 < pairs.Length && pairs[i] != 0; i += 2)
        {
            if (pairs[i + 1] != 0) Put(into, ForgeStrings.Span((ulong*)pairs[i]).ToString(), new Held(pairs[i + 1], null));
        }

        return true;
    }

    private static Shape ShapeOf(int id)
    {
        if (!Shapes.TryGetValue(id, out Shape? known)) Shapes[id] = known = Read(id);
        return known;
    }

    private static Shape Read(int id)
    {
        // ({}: an object of no class)
        if (id <= 0) return Empty;
        TypeSymbol type = ForgeTypes.TypeOf(id);
        if (!type.IsShape)
        {
            for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
            {
                if (at.QualifiedName == "React.LiveStyle") return Live;
            }

            return Other;
        }

        RuntimeLayout layout = RuntimeLayout.Of(type);
        List<Entry> entries = [];
        foreach ((FieldSymbol field, int index) in layout.Indices)
        {
            if (layout.StructFields[index] is not null) return Other;
            ASLType held = ForgeDynamic.Resolved(field.Type, type);
            entries.Add(new Entry(field.Name, layout.Places[index], layout.References[index] ? BytecodeTypeKind.Ptr : BytecodeType.Of(held).Kind, held));
        }

        return new Shape([.. entries]);
    }

    // The same for certain, without writing either out
    private static bool Same(Held a, Held b)
    {
        if (a.IsReference != b.IsReference) return false;
        return a.IsReference
            ? ForgeJSONObjects.Same((ulong*)a.Word, (ulong*)b.Word, 0)
            : a.Field!.Kind == b.Field!.Kind && a.Field.Type.Equals(b.Field.Type) && a.Word == b.Word;
    }

    // As Commit.shown: text as it is, anything else as JSON; null when it can't be written
    private static string? Shown(Held value)
    {
        if (value.IsReference && Sweeper.KindOf(*(ulong*)value.Word) == Sweeper.KindString) return ForgeStrings.Span((ulong*)value.Word).ToString();
        return ForgeJSONObjects.Written(value.Word, value.Field?.Kind ?? BytecodeTypeKind.Ptr, value.Field?.Type);
    }

    private static int Find(List<(string Name, Held Value)> entries, string name)
    {
        for (int i = 0; i < entries.Count; i++)
        {
            if (entries[i].Name == name) return i;
        }

        return -1;
    }

    private static void Put(List<(string Name, Held Value)> entries, string name, Held value)
    {
        int at = Find(entries, name);
        if (at >= 0) entries[at] = (name, value);
        else entries.Add((name, value));
    }
}
