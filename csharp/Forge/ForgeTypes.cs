#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using System.Runtime.InteropServices;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>What the collector knows about a class: which words of its objects hold references.</summary>
[StructLayout(LayoutKind.Sequential)]
internal unsafe struct ForgeTypeInfo
{
    public int ReferenceCount;
    public int* ReferenceWords;

    /// <summary>How many fields its objects have (a struct copy copies that many words).</summary>
    public int Fields;
}

/// <summary>
/// Every class Forge makes objects of, numbered once for the process: an object's header
/// carries its number, which is what dispatch tables are indexed by and what the collector reads to
/// find the object's references.
/// </summary>
internal static unsafe class ForgeTypes
{
    private static readonly Dictionary<TypeSymbol, int> Ids = [];
    private static readonly List<TypeSymbol> Types = [null!];

    // Ids a gone script's classes had, numbered again before any new one
    private static readonly Stack<int> Free = [];
    private static ForgeTypeInfo* _infos = (ForgeTypeInfo*)NativeMemory.AllocZeroed((nuint)(64 * sizeof(ForgeTypeInfo)));
    private static int _capacity = 64;

    /// <summary>How many ids there are (0 is no type).</summary>
    public static int Count => Types.Count;

    /// <summary>The table the collector reads, indexed by id.</summary>
    public static ForgeTypeInfo* Infos => _infos;

    /// <summary>A class by its id.</summary>
    public static TypeSymbol TypeOf(int id) => Types[id];

    /// <summary>The class a generic is made with these arguments (<c>Box&lt;int&gt;</c>), when it is known; null when not.</summary>
    public static TypeSymbol? Instantiation(TypeSymbol generic, IReadOnlyList<ASLType> arguments)
    {
        static bool Same(TypeSymbol? type, TypeSymbol generic, IReadOnlyList<ASLType> arguments)
            => type is not null && ReferenceEquals(type.InstantiatedFrom, generic)
                && type.TypeArguments.SequenceEqual(arguments, ReferenceEqualityComparer.Instance);

        if (Types.Find(t => Same(t, generic, arguments)) is { } numbered)
        {
            return numbered;
        }

        // Direct bytecode consumers may use compiler symbols, while images use the runtime catalog.
        // Match identities in either existing catalog without initializing the other one.
        return Find(StandardLibrary.RuntimeIfLoaded) ?? Find(StandardLibrary.CompilerIfLoaded);

        TypeSymbol? Find(Compilation? library)
        {
            if (library is null) return null;
            lock (library)
                return library.Instantiations.Types.Values.FirstOrDefault(t => Same(t, generic, arguments));
        }
    }

    /// <summary>Forgets the classes of a script that is gone: their ids are free to number new ones.</summary>
    /// <remarks>Nothing of the script is left on the heap by then, and no other script ever made one of
    /// its classes, so no object and no dispatch table still reads these ids.</remarks>
    public static void Forget(Owned owned)
    {
        ForgeStructStorage.Forget(owned);
        ForgeArrays.Forget(owned);
        foreach (TypeSymbol type in Ids.Keys.Where(owned.Owns).ToList())
        {
            int id = Ids[type];
            Ids.Remove(type);
            Types[id] = null!;
            NativeMemory.Free(_infos[id].ReferenceWords);
            _infos[id] = default;
            Free.Push(id);
        }
    }

    /// <summary>A class's id, numbering it (and recording its references) the first time.</summary>
    public static int Id(TypeSymbol type)
        => Ids.TryGetValue(type, out int id) ? id : Number(type);

    // The first time a class is asked for: kept apart from Id, whose every call would otherwise pay for
    // the closure this one's lambdas need
    private static int Number(TypeSymbol type)
    {
        int id;
        if (Free.Count > 0)
        {
            id = Free.Pop();
            Types[id] = type;
        }
        else
        {
            id = Types.Count;
            Types.Add(type);
        }

        Ids[type] = id;
        if (id >= _capacity)
        {
            int capacity = _capacity * 2;
            var grown = (ForgeTypeInfo*)NativeMemory.AllocZeroed((nuint)(capacity * sizeof(ForgeTypeInfo)));
            Buffer.MemoryCopy(_infos, grown, (long)capacity * sizeof(ForgeTypeInfo), (long)_capacity * sizeof(ForgeTypeInfo));
            NativeMemory.Free(_infos);
            _infos = grown;
            _capacity = capacity;
        }

        // An object is its header then a word per field, in the layout's order; a struct field holds
        // its own object, which the collector follows like any reference
        RuntimeLayout layout = RuntimeLayout.Of(type);
        bool[] references = [.. layout.References.Select((r, i) => r || layout.StructFields[i] is not null)];
        int count = references.Count(r => r);
        var words = (int*)NativeMemory.Alloc((nuint)Math.Max(count, 1) * sizeof(int));
        int at = 0;
        for (int i = 0; i < references.Length; i++)
        {
            if (references[i])
            {
                words[at++] = 1 + i;
            }
        }

        _infos[id].Fields = references.Length;
        _infos[id].ReferenceCount = count;
        _infos[id].ReferenceWords = words;
        return id;
    }
}
