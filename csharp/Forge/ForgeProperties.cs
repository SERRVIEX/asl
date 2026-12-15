#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Semantics;

/// <summary>Fields added through any: string keys and boxed values, traced only while their object is live.</summary>
internal static unsafe class ForgeProperties
{
    private static readonly Dictionary<nint, nint> Objects = [];
    private static readonly Dictionary<nint, nint> Immortals = [];
    private static readonly Dictionary<nint, List<nint>> Embedded = [];

    public static IEnumerable<nint> Roots => Immortals.Values;

    public static ulong* Storage(ulong* target)
        => target != null && (*target & Sweeper.PropertiesBit) != 0 ? (ulong*)Objects[(nint)target] : null;

    public static ReadOnlySpan<ulong> Pairs(ulong* target)
    {
        ulong* storage = Storage(target);
        return storage == null ? [] : new ReadOnlySpan<ulong>(storage + 2, (int)storage[1]);
    }

    public static bool Get(ulong* target, string name, out ulong value)
    {
        ReadOnlySpan<ulong> pairs = Pairs(target);
        for (int i = 0; i < pairs.Length && pairs[i] != 0; i += 2)
        {
            if (ForgeStrings.Span((ulong*)pairs[i]).SequenceEqual(name))
            {
                value = pairs[i + 1];
                return true;
            }
        }
        value = 0;
        return false;
    }

    public static void Set(ulong* f, ulong* target, string name, ulong* value)
    {
        ForgeTemporaries.Hold(target);
        ForgeTemporaries.Hold(value);
        try
        {
            ulong* storage = Storage(target);
            int length = storage == null ? 0 : (int)storage[1];
            int at = 0;
            while (at < length && storage[2 + at] != 0)
            {
                if (ForgeStrings.Span((ulong*)storage[2 + at]).SequenceEqual(name))
                {
                    storage[3 + at] = (ulong)value;
                    return;
                }
                at += 2;
            }

            if (at == length)
            {
                int grown = Math.Max(8, length * 2);
                ulong* made = Sweeper.Allocate(f, 2 + grown, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
                made[1] = (ulong)grown;
                for (int i = 0; i < length; i++) made[2 + i] = storage[2 + i];
                Objects[(nint)target] = (nint)made;
                if (length == 0 && (*target & Sweeper.EmbeddedBit) != 0)
                {
                    var owner = (ulong*)target[-1];
                    if (!Embedded.TryGetValue((nint)owner, out List<nint>? values))
                    {
                        Embedded[(nint)owner] = values = [];
                    }

                    values.Add((nint)target);
                    *owner |= Sweeper.EmbeddedPropertiesBit;
                }

                if ((*target & Sweeper.ImmortalBit) != 0) Immortals[(nint)target] = (nint)made;
                *target |= Sweeper.PropertiesBit;
                storage = made;
            }

            storage[2 + at] = (ulong)ForgeStrings.Make(f, name);
            storage[3 + at] = (ulong)value;
        }
        finally { ForgeTemporaries.Release(2); }
    }

    public static void Forget(ulong* target)
    {
        Objects.Remove((nint)target);
        Immortals.Remove((nint)target);
        if (Embedded.Remove((nint)target, out List<nint>? values))
        {
            foreach (nint value in values) Objects.Remove(value);
        }
    }
}
