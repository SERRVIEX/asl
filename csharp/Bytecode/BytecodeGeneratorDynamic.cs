#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;
using ASL.Syntax;

/// <summary>Entries between boxed dynamic calls and ordinary typed frames.</summary>
public sealed partial class BytecodeGenerator
{
    private bool _dynamicIndices;
    private readonly HashSet<string> _dynamicNames = [];
    private readonly HashSet<(TypeSymbol Type, string Name)> _dynamicLookups = [];

    // What DynamicMethods has looked at so far, so each pass of the reachability walk handles only what is new: the
    // types seen (and their order), the names looked up on all of them, the functions whose instructions were read for
    // types, and whether the index names were added
    private readonly List<TypeSymbol> _dynamicTypes = [];
    private readonly HashSet<TypeSymbol> _dynamicTypeSet = [];
    private readonly List<string> _dynamicNamesDone = [];
    private readonly HashSet<string> _dynamicNamesDoneSet = [];
    // Whether reflection's invoke is used: every public method may then be called by a name only known when it runs
    private bool _invokedByName;
    private bool _staticsByName;
    private bool _classesByName;
    private int _dynamicFunctionsRead;
    private bool _dynamicIndicesDone;
    private readonly Dictionary<(MethodSymbol Method, ASLType Owner), MethodSymbol> _dynamicEntries = [];
    private readonly Dictionary<ASLType, MethodSymbol> _dynamicDelegates = [];

    private readonly Dictionary<MethodSymbol, List<(MethodSymbol Method, ASLType Owner)>> _dynamicGroups = [];

    // The names of the members a lookup on a type can reach: its own (and its definition's), its bases' and every
    // interface's in reach, kept for each type
    private readonly Dictionary<TypeSymbol, HashSet<string>> _memberNames = [];

    private MethodSymbol DynamicGroup(BoundDelegateCreation creation)
    {
        var group = new MethodSymbol(SymbolKind.Method, "$group$" + _dynamicGroups.Count)
        {
            Container = creation.Method.Container, Modifiers = creation.Method.Modifiers & ~Modifier.Extern,
            ReturnType = _types.Any,
        };
        var methods = new List<(MethodSymbol, ASLType)>();
        foreach (MethodSymbol method in creation.Candidates)
        {
            ASLType owner = creation.Receiver?.Type ?? (method.Container is TypeSymbol type ? _types.SelfType(type) : _types.Any);
            methods.Add((method, Concrete(owner)));
        }
        _dynamicGroups[group] = methods;
        _externValueBodies[group] = new BoundBlock { Statements = [new BoundReturn { Value = new BoundLiteral { Type = _types.Any, IsNull = true } }] };
        return group;
    }

    private Binder DynamicBinder(MethodSymbol method)
    {
        Compilation source = _compilation;
        while (source.Library is { } library && !source.Files.Any(f => f.File == method.File)) source = library;
        ParsedFile file = source.Files.FirstOrDefault(f => f.File == method.File);
        if (file.File is null) file = _compilation.Files[0];
        return new Binder(_compilation, file, method.Container as TypeSymbol, method);
    }

    private MethodSymbol DynamicEntry(MethodSymbol method, ASLType owner)
    {
        var key = (method, owner);
        ASLType receiver = owner;
        if (_dynamicEntries.TryGetValue(key, out MethodSymbol? known)) return known;
        if (!method.IsInstantiation && owner is AggregateType declared)
        {
            for (AggregateType? at = declared; at is not null;)
            {
                if (at.Definition == method.Container) { owner = at; break; }
                at = at.Definition.BaseType is { } parent ? _types.Substitute(parent, at.TypeArguments) as AggregateType : null;
            }
        }
        var substitution = new Dictionary<TypeParameterSymbol, ASLType>();
        if (method.IsInstantiation)
        {
            foreach (var instance in _compilation.Instantiations.Methods.Values)
            {
                if (instance.Instantiated == method)
                {
                    foreach (var pair in instance.Substitution) substitution[pair.Key] = pair.Value;
                    break;
                }
            }
        }
        else if (owner is AggregateType aggregate)
        {
            for (int i = 0; i < aggregate.Definition.TypeParameters.Count && i < aggregate.TypeArguments.Count; i++)
                substitution[aggregate.Definition.TypeParameters[i]] = aggregate.TypeArguments[i];
        }
        foreach (TypeParameterSymbol parameter in method.TypeParameters)
            substitution.TryAdd(parameter, _types.Any);
        owner = _types.SubstituteMethod(owner, substitution);
        var entry = new MethodSymbol(SymbolKind.Method, "$dynamic$" + _dynamicEntries.Count)
        {
            Container = method.Container, Modifiers = Modifier.Internal | Modifier.Static,
            ReturnType = _types.Any, File = method.File,
        };
        entry.Parameters = [new ParameterSymbol("receiver", _types.Any, 0) { Container = entry },
            new ParameterSymbol("arguments", _types.Array(_types.Any), 1) { Container = entry }];
        _dynamicEntries[key] = entry;
        _module.DynamicParameters[entry] = [.. method.Parameters.Select(p => new ParameterSymbol(p.Name, _types.SubstituteMethod(p.Type, substitution), p.Ordinal)
        {
            DefaultValue = p.DefaultValue, IsVarargs = p.IsVarargs,
        })];
        _externValueBodies[entry] = DynamicBinder(method).DynamicEntry(method, owner, _types.SubstituteMethod(receiver, substitution), entry, substitution);
        return entry;
    }

    private MethodSymbol DynamicDelegate(ASLType type)
    {
        if (_dynamicDelegates.TryGetValue(type, out MethodSymbol? known)) return known;
        var aggregate = (AggregateType)type;
        MethodSymbol invoke = aggregate.Definition.Members.OfType<MethodSymbol>().First(m => m.Name == "invoke");
        var entry = new MethodSymbol(SymbolKind.Method, "$invoke$" + _dynamicDelegates.Count)
        {
            Container = _compilation.BuiltInTypes[Builtins.RootName], Modifiers = Modifier.Internal,
            ReturnType = _types.Substitute(invoke.ReturnType, aggregate.TypeArguments),
        };
        entry.Parameters = [.. invoke.Parameters.Select(p => new ParameterSymbol(p.Name, _types.Substitute(p.Type, aggregate.TypeArguments), p.Ordinal)
        {
            Container = entry, DefaultValue = p.DefaultValue, IsVarargs = p.IsVarargs,
        })];
        _dynamicDelegates[type] = entry;
        _module.DynamicDelegates.Add(entry);
        _externValueBodies[entry] = DynamicBinder(entry).DynamicDelegate(entry);
        return entry;
    }

    private HashSet<string> MemberNames(TypeSymbol type)
    {
        if (_memberNames.TryGetValue(type, out HashSet<string>? names)) return names;
        names = new HashSet<string>(StringComparer.Ordinal);
        var pending = new Stack<TypeSymbol>();
        var seen = new HashSet<TypeSymbol>();
        pending.Push(type);
        while (pending.Count > 0)
        {
            TypeSymbol at = pending.Pop();
            if (!seen.Add(at)) continue;
            foreach (Symbol member in at.Members) names.Add(member.Name);
            if (at.InstantiatedFrom is { } from) pending.Push(from);
            if (at.BaseType is AggregateType baseType) pending.Push(baseType.Definition);
            if (at.BaseSymbol is { } baseSymbol) pending.Push(baseSymbol);
            foreach (ASLType implemented in at.Interfaces) if (implemented is AggregateType face) pending.Push(face.Definition);
        }
        _memberNames[type] = names;
        return names;
    }

    // System.Types.invoke, the call reflection's MethodInfo.invoke makes
    // What a program reaches by name through reflection
    [Flags]
    private enum ByName
    {
        None = 0,
        // Its public instance methods, called on an object (MethodInfo.invoke)
        Methods = 1,
        // Its public statics: methods invoked, fields and properties read and written
        Statics = 2,
        // Its classes, made (Types.createInstance) or listed (Types.getClasses)
        Classes = 4,
    }

    // What a call of the program's reaches by name (not reflection's own calls inside System: compiled from source,
    // those would make every method of the library reachable)
    private static ByName ReachedByName(MethodSymbol called, BytecodeFunction caller)
    {
        if (IsReflection(caller.Symbol?.Container) || !IsReflection(called.Container))
        {
            return ByName.None;
        }

        return (called.Container!.Name, called.Name) switch
        {
            ("MethodInfo", "invoke") => ByName.Methods | ByName.Statics,
            ("Types", "invoke") => ByName.Methods,
            ("Types", "invokeStatic" or "staticValue" or "setStaticValue") => ByName.Statics,
            ("FieldInfo" or "PropertyInfo", "getValue" or "setValue") => ByName.Statics,
            ("Types", "createInstance" or "getClasses" or "getImplementations" or "created" or "classesMade") => ByName.Classes,
            _ => ByName.None,
        };
    }

    // One of System's reflection classes
    private static bool IsReflection(Symbol? symbol)
        => symbol is TypeSymbol { Name: "Types" or "FieldInfo" or "PropertyInfo" or "MethodInfo", Container: ModuleSymbol { Name: Builtins.SystemModule } };

    // Every class's `$create`: what reflection makes the program's classes with
    private IEnumerable<MethodSymbol> CreatorsByName()
        => _compilation.Bodies.Keys.Where(method => method.Name == Binder.CreateFunction && method.IsStatic);

    // Every public static method and property accessor of the program's types: what reflection may call by name
    private IEnumerable<MethodSymbol> StaticsByName()
        => _compilation.Bodies.Keys.Where(method => method is { Kind: SymbolKind.Method, IsStatic: true }
            && method.TypeParameters.Count == 0 && method.Container is TypeSymbol { TypeParameters.Count: 0 }
            && (method.Modifiers & Modifier.Public) != 0 && !method.Name.StartsWith('$'));

    // Every public method of the program's types, callable by its name as a call on an any is
    private void InvokableByName()
    {
        if (_invokedByName) return;
        _invokedByName = true;
        foreach (MethodSymbol method in _compilation.Bodies.Keys)
        {
            if (method is { Kind: SymbolKind.Method, IsStatic: false, IsPropertyGet: false, IsPropertySet: false }
                && (method.Modifiers & Modifier.Public) != 0 && !method.Name.StartsWith('$'))
            {
                _dynamicNames.Add(method.Name);
            }
        }
    }

    private IEnumerable<MethodSymbol> DynamicMethods()
    {
        if (_dynamicNames.Count == 0 && !_dynamicIndices) yield break;

        // The types a name may be looked up on: every one with a body or declared, the built-ins, the instantiations
        // this program made or reused (not every one the shared library holds), and those the instructions name. Each pass adds only the new ones (the functions' instructions read once).
        int known = _dynamicTypes.Count;
        void See(TypeSymbol type)
        {
            if (_dynamicTypeSet.Add(type)) _dynamicTypes.Add(type);
        }
        foreach (MethodSymbol method in _compilation.Bodies.Keys) if (method.Container is TypeSymbol owner) See(owner);
        foreach (ModuleSymbol module in _compilation.Modules.Values) foreach (TypeSymbol type in module.Types) See(type);
        foreach (TypeSymbol type in _compilation.BuiltInTypes.Values) See(type);
        for (int i = 0; i < _instantiatedHere.Count; i++) See(_instantiatedHere[i]);
        for (; _dynamicFunctionsRead < _module.Functions.Count; _dynamicFunctionsRead++)
            foreach (BytecodeBlock block in _module.Functions[_dynamicFunctionsRead].Blocks)
                foreach (BytecodeInstruction instruction in block.Instructions)
                    if (instruction.DeclaredType is AggregateType aggregate) See(aggregate.Definition);

        // The names not yet looked up on the types already seen; every name on a type seen now; the index names on
        // every type once indexing appears
        var newNames = new List<string>();
        foreach (string name in _dynamicNames) if (_dynamicNamesDoneSet.Add(name)) newNames.Add(name);
        bool indicesNow = _dynamicIndices && !_dynamicIndicesDone;
        _dynamicIndicesDone |= _dynamicIndices;
        _dynamicNamesDone.AddRange(newNames);

        for (int at = 0; at < _dynamicTypes.Count; at++)
        {
            TypeSymbol type = _dynamicTypes[at];
            bool fresh = at >= known;
            if (!fresh && newNames.Count == 0 && !indicesNow) continue;
            if (type.TypeParameters.Count > 0 && type.InstantiatedFrom is null) continue;
            ASLType owner = type.Name == Builtins.StringName && type.IsBuiltIn ? _types.String
                : type.Name == Builtins.RootName && type.IsBuiltIn ? _types.Any
                : type.ConstructedSelf ?? _types.Aggregate(type, []);

            // Only the names a lookup on this type can find: a member of that name on it, its bases or its interfaces
            // (the root's own are left out of every other type below). The rest would find nothing.
            HashSet<string> members = MemberNames(type);
            var names = new List<string>();
            if (fresh)
            {
                foreach (string member in members)
                {
                    if (_dynamicNamesDoneSet.Contains(member)) names.Add(member);
                    if (_dynamicNamesDoneSet.Contains("$get$" + member)) names.Add("$get$" + member);
                    if (_dynamicNamesDoneSet.Contains("$set$" + member)) names.Add("$set$" + member);
                }
            }
            else
            {
                foreach (string name in newNames)
                {
                    if (members.Contains(name.StartsWith("$get$", StringComparison.Ordinal) || name.StartsWith("$set$", StringComparison.Ordinal) ? name[5..] : name)) names.Add(name);
                }
            }
            if (_dynamicIndices && (fresh || indicesNow))
            {
                names.AddRange(["operator[]", "operator[]="]);
                names.AddRange((type.InstantiatedFrom ?? type).Members.OfType<MethodSymbol>()
                    .Where(m => m.IsPropertyGet || m.IsPropertySet).Select(m => (m.IsPropertyGet ? "$get$" : "$set$") + m.Name));
            }
            foreach (string name in names)
            {
                if (!_dynamicLookups.Add((type, name))) continue;
                var binder = DynamicBinder(new MethodSymbol(SymbolKind.Method, name) { Container = type, File = type.File });
                foreach (MethodSymbol method in binder.LookupMembers(owner, name.StartsWith("$get$", StringComparison.Ordinal) || name.StartsWith("$set$", StringComparison.Ordinal) ? name[5..] : name).OfType<MethodSymbol>())
                {
                    if (method.IsStatic || method.IsInstantiation || (method.Kind != SymbolKind.Method && !method.IsIndexer)
                        || method.Parameters.Any(p => p.Mode != ParameterMode.Value)
                        || (method.Modifiers & Modifier.Abstract) != 0 && type.AggregateKind != AggregateKind.Delegate) continue;
                    if (name.StartsWith("$get$", StringComparison.Ordinal) ? !method.IsPropertyGet
                        : name.StartsWith("$set$", StringComparison.Ordinal) ? !method.IsPropertySet
                        : method.IsPropertyGet || method.IsPropertySet) continue;
                    if (method.Container is TypeSymbol { IsBuiltIn: true, Name: Builtins.RootName } && type.Name != Builtins.RootName) continue;
                    MethodSymbol entry = DynamicEntry(method, owner);
                    if (!_module.DynamicMethods.TryGetValue((type, name), out List<MethodSymbol>? entries))
                        _module.DynamicMethods[(type, name)] = entries = [];
                    if (!entries.Contains(entry)) entries.Add(entry);
                    yield return entry;
                }
            }
        }

        // An array held in an any is asked for what a typed one is (`data.items.map(f)` is System.Arrays's map), a Type
        // for what reflection gives one (`x.getType().getFields()` is System.Types's getFields)
        foreach (MethodSymbol entry in LibraryEntries("Arrays", "$array$", first => first is ArrayType, _module.DynamicArrayMethods))
        {
            yield return entry;
        }

        foreach (MethodSymbol entry in LibraryEntries("Types", "$type$",
            first => first is AggregateType { Definition: { IsBuiltIn: true, Name: Builtins.TypeHandleName } }, _module.DynamicTypeMethods))
        {
            yield return entry;
        }
    }

    // The entries of a System class's public statics that take the value they are asked of first (`items.map(f)` is
    // Arrays.map(items, f)), by the names called on an any
    private IEnumerable<MethodSymbol> LibraryEntries(string holder, string prefix, Func<ASLType, bool> takesFirst,
        Dictionary<string, List<MethodSymbol>> into)
    {
        TypeSymbol? library = _compilation.Modules.GetValueOrDefault(Builtins.SystemModule)?.Types
            .FirstOrDefault(t => string.Equals(t.Name, holder, StringComparison.Ordinal));
        if (library is null) yield break;
        foreach (string name in _dynamicNames.ToArray())
        {
            if (!_dynamicLookups.Add((library, prefix + name))) continue;
            foreach (MethodSymbol method in library.Lookup(name).OfType<MethodSymbol>())
            {
                if (!method.IsStatic || (method.Modifiers & Modifier.Public) == 0 || method.Parameters.Count == 0
                    || !takesFirst(method.Parameters[0].Type) || method.Parameters.Any(p => p.Mode != ParameterMode.Value)) continue;
                MethodSymbol entry = DynamicEntry(method, _types.Aggregate(library, []));
                if (!into.TryGetValue(name, out List<MethodSymbol>? entries))
                    into[name] = entries = [];
                if (!entries.Contains(entry)) entries.Add(entry);
                yield return entry;
            }
        }
    }
}
