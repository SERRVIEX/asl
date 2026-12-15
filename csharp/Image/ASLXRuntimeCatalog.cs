#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.ExceptionServices;

namespace ASL.Image;

using ASL.Semantics;

/// <summary>Verified library metadata, expanded into stable runtime symbols only as types are needed.</summary>
internal sealed class ASLXRuntimeCatalog
{
    private readonly ASLXCompactMetadata _metadata;
    private readonly ASLXLinker _linker;
    private readonly Dictionary<(string Module, string Name, int Arity), int> _types = [];
    private readonly bool[] _ready;
    private readonly bool[] _readyTypes;
    private readonly int _imports;
    private ExceptionDispatchInfo? _failure;

    internal Compilation Compilation => _linker.CatalogCompilation;
    internal int DefinitionCount => _metadata.DefinitionCount;
    internal int MaterializedDefinitionCount { get; private set; }

    internal ASLXRuntimeCatalog(ASLXCompactMetadata metadata)
    {
        _metadata = metadata;
        if ((metadata.File.Flags & ASLXFormat.FlagNoStandardLibrary) == 0 || metadata.File.Functions.Count != 0)
            throw new InvalidOperationException("the runtime's standard-library catalog must contain only self-contained metadata");
        _imports = metadata.File.Imports.Count;
        _ready = new bool[metadata.DefinitionCount];
        _readyTypes = new bool[metadata.TypeCount];
        var modules = new Dictionary<int, string>();
        for (int j = 0; j < metadata.DefinitionCount; j++)
        {
            var header = metadata.DefinitionHeader(j);
            if (header.Kind == ASLXDefinition.ModuleKind) modules.Add(_imports + j, header.Name);
        }
        _linker = ASLXLinker.CreateCatalog(metadata, [.. modules.Keys]);
        foreach (int index in modules.Keys) _ready[index - _imports] = true;
        MaterializedDefinitionCount = modules.Count;

        var exceptions = new List<int>();
        for (int j = 0; j < metadata.DefinitionCount; j++)
        {
            var header = metadata.DefinitionHeader(j);
            if (header.Kind != ASLXDefinition.TypeKind || !modules.TryGetValue(header.Container, out string? module)) continue;
            int index = _imports + j;
            _types.TryAdd((module, header.Name, header.OwnArity), index);
            // ModuleSymbol.Find prefers a non-generic type, otherwise the first declaration.
            if (header.OwnArity == 0 || !_types.ContainsKey((module, header.Name, -1)))
                _types[(module, header.Name, -1)] = index;
            // Faults may be raised without a bytecode reference to their constructors. Their
            // canonical classes must exist before Forge builds exception/cast tables.
            if (module == "System" && metadata.File.FileName(header.File) == "Exception.asl") exceptions.Add(index);
        }
        Compilation.RuntimeTypeLookup = Find;
        Materialize(exceptions);
    }

    internal TypeSymbol? Find(string module, string name, int arity)
    {
        lock (Compilation)
        {
            _failure?.Throw();
            if (!_types.TryGetValue((module, name, arity), out int index)
                && !_types.TryGetValue((module, name, -1), out index)) return null;
            if (!_ready[index - _imports]) Materialize([index]);
            return (TypeSymbol)_linker.CatalogSymbol(index);
        }
    }

    internal bool Owns(SourceFile file)
    {
        lock (Compilation) return _linker.OwnsCatalogFile(file);
    }

    // Close every signature/layout dependency before making any of this batch available. Keeping
    // complete types preserves member declaration order, overload ordinals, nested types and slots.
    private void Materialize(IEnumerable<int> roots)
    {
        var symbols = new HashSet<int>();
        var types = new HashSet<int>();
        var pendingSymbols = new Queue<int>();
        var pendingTypes = new Queue<int>();
        foreach (int root in roots) Symbol(root);
        while (pendingSymbols.Count != 0 || pendingTypes.Count != 0)
        {
            while (pendingSymbols.TryDequeue(out int index))
            {
                ASLXDefinition d = _metadata.Definition(index - _imports);
                Symbol(d.Container); Symbol(d.InstantiatedFrom);
                foreach (int value in d.TypeParameters) Symbol(value);
                foreach (int value in d.Members) Symbol(value);
                foreach (int value in d.Parameters) Symbol(value);
                foreach (int value in d.TypeArguments) Type(value);
                foreach (int value in d.Interfaces) Type(value);
                foreach (int value in d.InterfaceConstraints) Type(value);
                Type(d.ConstructedSelf); Type(d.BaseType); Type(d.BackingType);
                Type(d.BaseConstraint); Type(d.Type); Type(d.GroupProps); Type(d.ReturnType);
            }
            while (pendingTypes.TryDequeue(out int index))
            {
                ASLXTypeRef type = _metadata.Type(index);
                Symbol(type.Symbol);
                Type(type.Element); Type(type.Second);
                foreach (int value in type.Types) Type(value);
            }
        }
        if (symbols.Count == 0) return;
        // Use the serialized order, as the full linker does. Rich decoded records are temporary;
        // only the compact backing and symbols actually needed by the process remain live.
        int[] ordered = [.. symbols.Order()];
        try
        {
            _linker.MaterializeCatalog(ordered, [.. types.Order()]);
        }
        catch (Exception error)
        {
            // The private linker may have filled part of a batch. Never retry those mutable
            // symbols: a later request must retain the original failure rather than see a partial type.
            _failure = ExceptionDispatchInfo.Capture(error);
            throw;
        }
        foreach (int index in ordered) _ready[index - _imports] = true;
        foreach (int index in types) _readyTypes[index] = true;
        MaterializedDefinitionCount += ordered.Length;

        void Symbol(int index)
        {
            if (index >= _imports && !_ready[index - _imports] && symbols.Add(index)) pendingSymbols.Enqueue(index);
        }
        void Type(int index)
        {
            if (index >= 0 && !_readyTypes[index] && types.Add(index)) pendingTypes.Enqueue(index);
        }
    }
}
