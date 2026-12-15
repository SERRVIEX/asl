#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Image;

using ASL.Bytecode;
using ASL.Lexing;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>What linking a file made: the symbols as the runtime runs them, the bytecode, and the program's own files.</summary>
internal sealed record ASLXLinked(Compilation Compilation, BytecodeModule Module, string[] Files);

/// <summary>
/// Makes a verified file's tables into what Forge runs: imports found in the runtime's standard library by name and
/// signature, definitions made (a library generic's instantiation taken from the process when one alike is there),
/// the bytecode rebuilt, natives matched against the host, and the host's refusals applied.
/// </summary>
internal sealed class ASLXLinker
{
    private readonly ASLXFile _file;
    private readonly ASLXCompactMetadata? _metadata;
    private readonly ASLXHost? _host;
    private readonly Compilation _compilation;
    private readonly Compilation? _library;
    private readonly TypeSystem _types;
    private readonly Symbol?[] _symbols;
    private readonly ASLType?[] _typeObjects;
    private readonly byte[] _making;
    private readonly bool[] _reused;
    private readonly List<string> _problems = [];
    private readonly Dictionary<string, SourceFile> _sourceFiles = new(StringComparer.Ordinal);
    private readonly int _imports;

    private ASLXLinker(ASLXFile file, ASLXHost? host, ASLXCompactMetadata? metadata = null)
    {
        _file = file;
        _metadata = metadata;
        _host = host;
        bool noLibrary = (file.Flags & ASLXFormat.FlagNoStandardLibrary) != 0;
        _library = noLibrary ? null : StandardLibrary.Runtime;
        _compilation = _library is null ? new Compilation() : new Compilation(_library);
        _types = _compilation.Types;
        _symbols = new Symbol?[file.Imports.Count + DefinitionCount];
        _typeObjects = new ASLType?[TypeCount];
        _making = new byte[_symbols.Length];
        _reused = new bool[_symbols.Length];
        _imports = file.Imports.Count;
    }

    private int DefinitionCount => _metadata?.DefinitionCount ?? _file.Definitions.Count;
    private int TypeCount => _metadata?.TypeCount ?? _file.Types.Count;
    private ASLXDefinition Definition(int index) => _metadata?.Definition(index) ?? _file.Definitions[index];
    private ASLXTypeRef TypeRecord(int index) => _metadata?.Type(index) ?? _file.Types[index];

    internal Compilation CatalogCompilation => _compilation;

    // The metadata catalog shares this linker for its lifetime. Only fully closed batches are
    // exposed, so every runtime consumer sees complete member order, signatures and layouts.
    internal static ASLXLinker CreateCatalog(ASLXCompactMetadata metadata, IReadOnlyList<int> modules)
    {
        var linker = new ASLXLinker(metadata.File, null, metadata);
        linker.ResolveImports();
        if (linker._problems.Count > 0) throw new ASLXException(linker._problems);
        var made = new List<ModuleSymbol>();
        foreach (int index in modules)
        {
            var module = linker.SymAs<ModuleSymbol>(index, "a module");
            linker.Fill(index - linker._imports);
            if (linker._compilation.Modules.TryGetValue(module.Name, out ModuleSymbol? builtins))
                foreach (TypeSymbol type in builtins.Types) module.Declare(type);
            made.Add(module);
        }
        linker._compilation.AdoptImage(made, [], []);
        return linker;
    }

    internal void MaterializeCatalog(IReadOnlyList<int> symbols, IReadOnlyList<int> types)
    {
        foreach (int index in symbols) Sym(index);
        foreach (int index in types) TypeOf(index);
        foreach (int index in symbols) Fill(index - _imports);
        foreach (int index in symbols)
            if (_symbols[index] is TypeSymbol { Container: ModuleSymbol module } type) module.Declare(type);
    }

    internal Symbol CatalogSymbol(int index) => _symbols[index]!;

    internal bool OwnsCatalogFile(SourceFile file)
        => _sourceFiles.TryGetValue(file.Name, out SourceFile? own) && ReferenceEquals(own, file);

    /// <summary>Links a verified file.</summary>
    /// <exception cref="ASLXException">An import is missing, a native is not provided, or the host refuses what it uses.</exception>
    public static ASLXLinked Link(ASLXFile file, ASLXHost? host)
    {
        var linker = new ASLXLinker(file, host);
        if (linker._library is { } library)
        {
            lock (library)
            {
                return linker.Run();
            }
        }

        return linker.Run();
    }

    private ASLXLinked Run()
    {
        ResolveImports();
        if (_problems.Count > 0) throw new ASLXException(_problems);

        for (int i = _imports; i < _symbols.Length; i++) Sym(i);
        for (int i = 0; i < _typeObjects.Length; i++) TypeOf(i);
        for (int j = 0; j < DefinitionCount; j++)
        {
            if (!_reused[_imports + j]) Fill(j);
        }

        for (int j = 0; j < DefinitionCount; j++)
        {
            if (_reused[_imports + j]) Complete(j);
        }

        CheckNatives();
        CheckSignatures();
        BytecodeModule module = Module();
        CheckPolicy(module);
        CheckCalls(module);
        CheckAddresses(module);
        if (_problems.Count > 0) throw new ASLXException(_problems);

        // The program's modules: each starts with the library's types of its name, then its own are declared
        var modules = new List<ModuleSymbol>();
        for (int j = 0; j < DefinitionCount; j++)
        {
            if (_symbols[_imports + j] is not ModuleSymbol own) continue;
            if (_library?.Modules.TryGetValue(own.Name, out ModuleSymbol? shared) == true || (_library is null && _compilation.Modules.TryGetValue(own.Name, out shared)))
            {
                foreach (TypeSymbol type in shared!.Types) own.Declare(type);
            }

            modules.Add(own);
        }

        var ownTypes = new List<TypeSymbol>();
        for (int j = 0; j < DefinitionCount; j++)
        {
            if (_reused[_imports + j] || _symbols[_imports + j] is not TypeSymbol type) continue;
            if (type.Container is ModuleSymbol module0 && IsDefinition(module0)) module0.Declare(type);
            if (type.InstantiatedFrom is null) ownTypes.Add(type);
        }

        _compilation.AdoptImage(modules, [.. _file.StaticInitializers.Select(s => (MethodSymbol)_symbols[s]!)], ownTypes);
        foreach (int initializer in _file.GenericStaticInitializers) module.GenericStaticInitializers.Add((MethodSymbol)_symbols[initializer]!);
        Dynamic(module);
        return new ASLXLinked(_compilation, module, [.. _file.Files]);
    }

    private HashSet<Symbol>? _made;

    // Whether the program made this symbol (rather than finding it in the library or the process)
    private bool IsDefinition(Symbol symbol)
    {
        if (_made is null)
        {
            _made = new HashSet<Symbol>(ReferenceEqualityComparer.Instance);
            for (int j = 0; j < DefinitionCount; j++)
            {
                if (!_reused[_imports + j] && _symbols[_imports + j] is { } made) _made.Add(made);
            }
        }

        return _made.Contains(symbol);
    }

    // ---- imports -------------------------------------------------------------------------------------------------

    private string Path(int index)
    {
        if (index < 0 || index >= _imports) return "?";
        ASLXImport import = _file.Imports[index];
        return import.Kind switch
        {
            ASLXImport.Module => import.Name,
            ASLXImport.Type => import.ModulePath.Length == 0 ? import.Name : import.ModulePath + "." + import.Name,
            ASLXImport.Method => Path(import.Parent) + "." + import.Signature,
            ASLXImport.Parameter => Path(import.Parent) + $" parameter {import.Arity}",
            ASLXImport.TypeParameter => Path(import.Parent) + $" type parameter {import.Arity}",
            _ => Path(import.Parent) + "." + import.Name,
        };
    }

    private void ResolveImports()
    {
        for (int i = 0; i < _imports; i++)
        {
            ASLXImport import = _file.Imports[i];
            Symbol? parent = import.Parent >= 0 ? _symbols[import.Parent] : null;
            Symbol? found = import.Kind switch
            {
                ASLXImport.Module => _library?.Modules.GetValueOrDefault(import.Name),
                ASLXImport.Type => TypeIn(import.ModulePath, import.Name, import.Arity),
                ASLXImport.NestedType => parent is TypeSymbol owner ? ASLXBuilder.NestedType(owner, import.Name, import.Arity) : null,
                ASLXImport.Field => parent is TypeSymbol owner ? owner.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == import.Name) : null,
                ASLXImport.EnumMember => parent is TypeSymbol owner ? owner.Members.OfType<EnumMemberSymbol>().FirstOrDefault(f => f.Name == import.Name) : null,
                ASLXImport.Method => parent is TypeSymbol owner
                    && ASLXBuilder.MethodMatches(owner, (SymbolKind)import.SymbolKind, import.Name, import.Signature, import.Flags) is { } matches
                    && import.Nth < matches.Count ? matches[import.Nth] : null,
                ASLXImport.Parameter => parent is MethodSymbol method && import.Arity < method.Parameters.Count ? method.Parameters[import.Arity] : null,
                ASLXImport.TypeParameter => parent switch
                {
                    TypeSymbol owner when import.Arity < owner.TypeParameters.Count => owner.TypeParameters[import.Arity],
                    MethodSymbol owner when import.Arity < owner.TypeParameters.Count => owner.TypeParameters[import.Arity],
                    _ => null,
                },
                _ => null,
            };

            if (found is null)
            {
                if (parent is not null || import.Parent < 0) _problems.Add($"needs {Path(i)} — not in this runtime's library");
                continue;
            }

            _symbols[i] = found;
            _making[i] = 2;
        }
    }

    private TypeSymbol? TypeIn(string moduleName, string name, int arity)
    {
        TypeSymbol? type = _compilation.FindTypeIn(moduleName, name, arity);
        if (type is null || type.Name != name || type.OwnArity != arity) return null;
        return _library is null && !type.IsBuiltIn ? null : type;
    }

    // ---- definitions ---------------------------------------------------------------------------------------------

    private Symbol Sym(int index)
    {
        if (_symbols[index] is { } made) return made;
        if (index < _imports) throw new ASLXException($"needs {Path(index)} — not in this runtime's library");
        if (_making[index] == 1) throw new ASLXException($"definition {index} ({Definition(index - _imports).Name}) is made of itself");
        _making[index] = 1;
        ASLXDefinition d = Definition(index - _imports);
        Symbol symbol = d.Kind switch
        {
            ASLXDefinition.ModuleKind => new ModuleSymbol(d.Name),
            ASLXDefinition.TypeKind => TypeDefinition(index, d),
            ASLXDefinition.TypeParameterKind => new TypeParameterSymbol(d.Name, d.Ordinal),
            ASLXDefinition.FieldKind => FieldDefinition(index, d),
            ASLXDefinition.EnumMemberKind => new EnumMemberSymbol(d.Name, d.Value),
            ASLXDefinition.ParameterKind => new ParameterSymbol(d.Name, _types.Error, d.Ordinal),
            ASLXDefinition.MethodKind => MethodDefinition(index, d),
            _ => throw new ASLXException($"definition {index} has kind {d.Kind}"),
        };
        _symbols[index] = symbol;
        _making[index] = 2;
        return symbol;
    }

    private T SymAs<T>(int index, string what)
        where T : Symbol
        => Sym(index) as T ?? throw new ASLXException($"symbol {index} is not {what}");

    // A closed generic of the library's, made for arguments of the library's only, is the process's: taken when one
    // alike is there (the same generic, the very same arguments), made and kept for the next program when not
    private Symbol TypeDefinition(int index, ASLXDefinition d)
    {
        if (d.InstantiatedFrom >= 0 && _library is not null && d.InstantiatedFrom < _imports)
        {
            TypeSymbol generic = SymAs<TypeSymbol>(d.InstantiatedFrom, "a type");
            ASLType[] arguments = [.. d.TypeArguments.Select(TypeOf)];
            string key = generic.QualifiedName + "|" + d.Name;
            if (_compilation.Instantiations.Types.TryGetValue(key, out TypeSymbol? existing)
                && ReferenceEquals(existing.InstantiatedFrom, generic)
                && existing.TypeArguments.SequenceEqual(arguments, ReferenceEqualityComparer.Instance))
            {
                _reused[index] = true;
                return existing;
            }

            var made = new TypeSymbol(d.Name, (AggregateKind)d.AggregateKind);
            _compilation.Instantiations.Types[key] = made;
            return made;
        }

        var type = new TypeSymbol(d.Name, (AggregateKind)d.AggregateKind);
        if (d.InstantiatedFrom >= 0)
        {
            string key = SymAs<TypeSymbol>(d.InstantiatedFrom, "a type").QualifiedName + "|" + d.Name;
            _compilation.Instantiations.Types[key] = type;
        }

        return type;
    }

    private Symbol FieldDefinition(int index, ASLXDefinition d)
    {
        if ((d.FieldFlags & 2) != 0 && d.Container >= 0)
        {
            TypeSymbol owner = SymAs<TypeSymbol>(d.Container, "a type");
            int bracket = d.Name.IndexOf('<', StringComparison.Ordinal);
            string key = owner.QualifiedName + "." + (bracket < 0 ? d.Name : d.Name[..bracket]) + "|" + d.Name;
            ASLType type = TypeOf(d.Type);
            if (_library is not null && d.Container < _imports
                && _compilation.Instantiations.Statics.TryGetValue(key, out FieldSymbol? existing)
                && ReferenceEquals(existing.Container, owner) && ReferenceEquals(existing.Type, type))
            {
                _reused[index] = true;
                return existing;
            }

            var made = new FieldSymbol(d.Name, type);
            _compilation.Instantiations.Statics[key] = made;
            return made;
        }

        return new FieldSymbol(d.Name, _types.Error);
    }

    private Symbol MethodDefinition(int index, ASLXDefinition d)
    {
        bool instantiation = (d.MethodFlags & 2) != 0;
        if (instantiation && d.InstantiatedFrom >= 0)
        {
            MethodSymbol generic = SymAs<MethodSymbol>(d.InstantiatedFrom, "a method");
            string key = $"{generic.QualifiedName}|{d.Name}|{generic.Parameters.Count}|{generic.Signature}"
                + ((d.MethodFlags & (8 | 128)) != 0 ? "=" : string.Empty);
            ASLType[] arguments = [.. d.TypeArguments.Select(TypeOf)];
            if (_library is not null && d.InstantiatedFrom < _imports
                && _compilation.Instantiations.Methods.TryGetValue(key, out var existing)
                && ReferenceEquals(existing.Generic, generic)
                && existing.Instantiated.TypeArguments.SequenceEqual(arguments, ReferenceEqualityComparer.Instance))
            {
                _reused[index] = true;
                return existing.Instantiated;
            }

            var made = new MethodSymbol((SymbolKind)d.SymbolKind, d.Name) { Intrinsic = (Intrinsic)d.Intrinsic };
            _compilation.Instantiations.Methods[key] = (made, generic, []);
            return made;
        }

        return new MethodSymbol((SymbolKind)d.SymbolKind, d.Name) { Intrinsic = (Intrinsic)d.Intrinsic };
    }

    private SourceFile? FileOf(int number)
    {
        if (_file.FileName(number) is not { } name) return null;
        if (!_sourceFiles.TryGetValue(name, out SourceFile? file))
        {
            file = new SourceFile(name, string.Empty);
            _sourceFiles[name] = file;
        }

        return file;
    }

    private ASLType? OptionalType(int index) => index < 0 ? null : TypeOf(index);

    private ASLType TypeOf(int index)
    {
        if (_typeObjects[index] is { } made) return made;
        ASLXTypeRef t = TypeRecord(index);
        ASLType type = t.Tag switch
        {
            ASLXTypeRef.Object => _types.Object,
            < ASLXTypeRef.Object => _types.PrimitiveOf((TypeKind)t.Tag),
            ASLXTypeRef.Aggregate => _types.Aggregate(SymAs<TypeSymbol>(t.Symbol, "a type"), [.. t.Types.Select(TypeOf)]),
            ASLXTypeRef.Parameter => _types.Parameter(SymAs<TypeParameterSymbol>(t.Symbol, "a type parameter")),
            ASLXTypeRef.Array => _types.Array(TypeOf(t.Element), t.Rank),
            ASLXTypeRef.Tuple => _types.Tuple([.. t.Types.Select(TypeOf)]),
            ASLXTypeRef.Nullable => _types.Nullable(TypeOf(t.Element)),
            ASLXTypeRef.Literal => _types.Literal(TypeOf(t.Element), t.LiteralKind switch
            {
                0 => t.LiteralString,
                1 => t.LiteralInteger,
                2 => t.LiteralReal,
                _ => (object)t.LiteralBool,
            }, t.Text),
            ASLXTypeRef.Union => _types.Union([.. t.Types.Select(TypeOf)]),
            ASLXTypeRef.Record => _types.Record(TypeOf(t.Element), TypeOf(t.Second)),
            _ => throw new ASLXException($"type {index} has tag {t.Tag}"),
        };
        _typeObjects[index] = type;
        return type;
    }

    private void Fill(int j)
    {
        ASLXDefinition d = Definition(j);
        Symbol symbol = _symbols[_imports + j]!;
        symbol.Container = d.Container >= 0 ? Sym(d.Container) : null;
        symbol.Modifiers = (Modifier)d.Modifiers;
        symbol.File = FileOf(d.File);
        switch (symbol)
        {
            case TypeSymbol type:
                type.InheritedTypeParameters = d.InheritedTypeParameters;
                type.OwnArity = d.OwnArity;
                type.IsShape = (d.TypeFlags & 1) != 0;
                type.IsFlags = (d.TypeFlags & 2) != 0;
                type.InstantiatedFrom = d.InstantiatedFrom >= 0 ? SymAs<TypeSymbol>(d.InstantiatedFrom, "a type") : null;
                type.TypeArguments = [.. d.TypeArguments.Select(TypeOf)];
                type.TypeParameters = [.. d.TypeParameters.Select(p => SymAs<TypeParameterSymbol>(p, "a type parameter"))];
                type.ConstructedSelf = OptionalType(d.ConstructedSelf) as AggregateType;
                type.BaseType = OptionalType(d.BaseType);
                type.Interfaces = [.. d.Interfaces.Select(TypeOf)];
                type.BackingType = OptionalType(d.BackingType);
                foreach (int member in d.Members) type.Members.Add(Sym(member));
                type.Attributes = [.. d.Attributes.Select(Attribute)];
                break;
            case TypeParameterSymbol parameter:
                parameter.BaseConstraint = OptionalType(d.BaseConstraint);
                parameter.InterfaceConstraints = [.. d.InterfaceConstraints.Select(TypeOf)];
                break;
            case FieldSymbol field:
                field.Type = TypeOf(d.Type);
                field.IsOptional = (d.FieldFlags & 1) != 0;
                field.SlotIndex = (int)Math.Clamp(d.SlotIndex, -1, int.MaxValue);

                // A closed generic's storage sits among its generic's members, where the statics are laid out
                if ((d.FieldFlags & 2) != 0 && field.Container is TypeSymbol owner && !owner.Members.Contains(field))
                {
                    owner.Members.Add(field);
                }

                break;
            case ParameterSymbol parameter:
                parameter.Type = TypeOf(d.Type);
                parameter.Mode = (ParameterMode)d.Mode;
                parameter.IsVarargs = (d.ParameterFlags & 1) != 0;
                parameter.IsNamed = (d.ParameterFlags & 2) != 0;
                parameter.IsPropsRest = (d.ParameterFlags & 4) != 0;
                parameter.Group = d.Group;
                parameter.GroupLabel = d.GroupLabel;
                parameter.LocalName = d.LocalName;
                parameter.GroupProps = OptionalType(d.GroupProps);
                parameter.DefaultValue = Default(d);
                break;
            case MethodSymbol method:
                method.IsScriptBody = (d.MethodFlags & 1) != 0;
                method.IsInstantiation = (d.MethodFlags & 2) != 0;
                method.IsIndexer = (d.MethodFlags & 4) != 0;
                method.IsIndexerSet = (d.MethodFlags & 8) != 0;
                method.IsCompoundOperator = (d.MethodFlags & 16) != 0;
                method.IsImplicitConversion = (d.MethodFlags & 32) != 0;
                method.IsPropertyGet = (d.MethodFlags & 64) != 0;
                method.IsPropertySet = (d.MethodFlags & 128) != 0;
                method.InstantiatedFrom = d.InstantiatedFrom >= 0 ? SymAs<MethodSymbol>(d.InstantiatedFrom, "a method") : null;
                method.TypeArguments = [.. d.TypeArguments.Select(TypeOf)];
                method.Operator = (TokenKind)d.Operator;
                method.TypeParameters = [.. d.TypeParameters.Select(p => SymAs<TypeParameterSymbol>(p, "a type parameter"))];
                method.Parameters = [.. d.Parameters.Select(p => SymAs<ParameterSymbol>(p, "a parameter"))];
                method.ReturnType = TypeOf(d.ReturnType);
                method.MethodIndex = (int)Math.Clamp(d.MethodIndex, -1, int.MaxValue);
                break;
        }
    }

    // A closed type the process had already: it gains the instantiations this program's code names
    private void Complete(int j)
    {
        if (_symbols[_imports + j] is not TypeSymbol type) return;
        foreach (int member in Definition(j).Members)
        {
            Symbol made = Sym(member);
            if (made is MethodSymbol { IsInstantiation: true } && !type.Members.Contains(made)) type.ShareMember(made);
        }
    }

    private static AttributeSyntax Attribute(string name)
        => new() { Type = new NamedTypeSyntax { Segments = [new NameSegment(name, default, [])] } };

    private static Expression? Default(ASLXDefinition d)
    {
        TokenKind Literal() => d.DefaultLiteral switch
        {
            1 => TokenKind.IntLiteral,
            2 => TokenKind.FloatLiteral,
            3 => TokenKind.DoubleLiteral,
            4 => TokenKind.StringLiteral,
            5 => TokenKind.CharLiteral,
            6 => TokenKind.True,
            7 => TokenKind.False,
            _ => TokenKind.Null,
        };

        return d.DefaultKind switch
        {
            1 => new LiteralExpression { Literal = Literal(), Text = d.DefaultText },
            2 => new UnaryExpression { Operator = TokenKind.Minus, Operand = new LiteralExpression { Literal = Literal(), Text = d.DefaultText } },
            3 => new NameExpression { Name = "default" },
            _ => null,
        };
    }

    // ---- natives, signatures, policy -----------------------------------------------------------------------------

    private void CheckNatives()
    {
        var expected = new List<(int Symbol, string Name, string Signature)>();
        for (int i = 0; i < _symbols.Length; i++)
        {
            if (_symbols[i] is MethodSymbol method && (method.Modifiers & Modifier.Extern) != 0)
            {
                expected.Add((i, method.QualifiedName, ASLXBuilder.NativeSignature(method)));
            }
        }

        bool same = expected.Count == _file.Natives.Count;
        for (int i = 0; same && i < expected.Count; i++)
        {
            ASLXNative native = _file.Natives[i];
            same = native.Symbol == expected[i].Symbol && native.Name == expected[i].Name && native.Signature == expected[i].Signature;
        }

        if (!same)
        {
            _problems.Add("the natives list is not what the file's symbols declare");
            return;
        }

        // A host native is one the program's declarations make (the host's API); the library's are the runtime's own
        if (_host?.Natives is not { } provided) return;
        var signatures = new HashSet<string>(provided.Select(n => n.Signature), StringComparer.Ordinal);
        foreach ((int index, string name, string signature) in expected)
        {
            if (index < _imports || signatures.Contains(signature)) continue;
            string[] offered = [.. provided.Where(n => n.Name == name).Select(n => n.Signature)];
            _problems.Add(offered.Length == 0
                ? $"needs {signature} — not provided by {_host.Name}"
                : $"needs {signature} — {_host.Name} provides {string.Join(", ", offered)}");
        }
    }

    // An import's signature, now that it is found, is the one the file was compiled against
    private void CheckSignatures()
    {
        for (int i = 0; i < _imports; i++)
        {
            if (_file.Imports[i].Kind == ASLXImport.Method && _symbols[i] is MethodSymbol method && method.Signature != _file.Imports[i].Signature)
            {
                _problems.Add($"needs {Path(i)} — this runtime's library has {method.Signature}");
            }
        }
    }

    private void CheckPolicy(BytecodeModule module)
    {
        if (_host is null || _host.Refused.Count == 0) return;
        var reported = new HashSet<string>(StringComparer.Ordinal);
        void Refuse(Symbol? symbol)
        {
            if (symbol is null) return;
            while (symbol is MethodSymbol { InstantiatedFrom: { } from }) symbol = from;
            while (symbol is TypeSymbol { InstantiatedFrom: { } from }) symbol = from;
            if (_host.Why(symbol.QualifiedName) is { } why && reported.Add(symbol.QualifiedName))
            {
                string what = symbol is MethodSymbol method ? ASLXBuilder.NativeSignature(method) : symbol.QualifiedName;
                _problems.Add($"uses {what} — refused by {_host.Name}: {why}");
            }
        }

        void RefuseType(ASLType? type)
        {
            if (type is AggregateType aggregate) Refuse(aggregate.Definition);
        }

        // Everything the program's own code names (a library function it may use may itself call what the host refuses
        // a program: a promise wakes the event loop; the library's own use is not the program's)
        var own = new HashSet<string>(_file.Files, StringComparer.Ordinal);
        foreach (BytecodeFunction function in module.Functions)
        {
            if (function.Symbol?.File is not { } file || !own.Contains(file.Name)) continue;
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    Refuse(ip.Symbol);
                    Refuse(ip.Type.Aggregate);
                    RefuseType(ip.DeclaredType);
                    foreach (BytecodeOperand operand in ip.Operands)
                    {
                        if (operand.Kind == OperandKind.Symbol) Refuse(operand.Symbol);
                    }
                }
            }
        }
    }

    // ---- code ----------------------------------------------------------------------------------------------------

    private static BytecodeType Bc(ASLXBytecodeType type, Func<int, TypeSymbol> types)
        => new((BytecodeTypeKind)type.Kind, type.Aggregate >= 0 ? types(type.Aggregate) : null);

    private BytecodeModule Module()
    {
        var module = new BytecodeModule(_file.ModuleName);
        TypeSymbol TypeSym(int index) => SymAs<TypeSymbol>(index, "a type");
        for (int f = 0; f < _file.Functions.Count; f++)
        {
            ASLXFunction source = _file.Functions[f];
            ASLXFunctionDebug? debug = _file.Debug?[f];
            BytecodeFunction function = module.AddFunction(source.Symbol >= 0 ? SymAs<MethodSymbol>(source.Symbol, "a method") : null, source.Name);
            function.ReturnType = Bc(source.ReturnType, TypeSym);
            for (int p = 0; p < source.ParameterTypes.Length; p++)
            {
                function.ParameterTypes.Add(Bc(source.ParameterTypes[p], TypeSym));
                function.ParameterNames.Add(debug != null && p < debug.ParameterNames.Length ? debug.ParameterNames[p] : $"p{p}");
            }

            function.SetRegisterCount(source.RegisterCount);
            for (int b = 0; b < source.Blocks.Length; b++)
            {
                function.AddBlock(debug != null && b < debug.BlockNames.Length ? debug.BlockNames[b] : $"bb{b}");
            }

            for (int b = 0; b < source.Blocks.Length; b++)
            {
                BytecodeBlock block = function.Blocks[b];
                foreach (ASLXInstruction ip in source.Blocks[b])
                {
                    var made = new BytecodeInstruction
                    {
                        Op = (Op)ip.Op,
                        Type = Bc(ip.Type, TypeSym),
                        Dispatches = (ip.Flags & ASLXInstruction.Dispatches) != 0,
                        DeclaredType = ip.DeclaredType >= 0 ? TypeOf(ip.DeclaredType) : null,
                        Symbol = ip.Symbol >= 0 ? Sym(ip.Symbol) : null,
                        Unwind = ip.Unwind >= 0 ? function.Blocks[ip.Unwind] : null,
                        IntConstant = ip.Integer,
                        FloatConstant = ip.Real,
                        TextConstant = ip.Text,
                        SiteTarget = (ip.Extras & ASLXInstruction.ExtraMember) != 0 ? ip.Member : null,
                        SecondType = (ip.Extras & ASLXInstruction.ExtraSecondType) != 0 ? Bc(ip.SecondType, TypeSym) : default,
                    };
                    if ((ip.Flags & ASLXInstruction.HasResult) != 0)
                    {
                        made.Result = ip.Result;
                        made.ResultIsSlot = (ip.Flags & ASLXInstruction.ResultIsSlot) != 0;
                        made.ResultSlotWidth = ip.ResultSlotWidth;
                        made.ResultSlotIsFloat = (ip.Flags & ASLXInstruction.ResultSlotIsFloat) != 0;
                    }

                    foreach (ASLXOperand operand in ip.Operands)
                    {
                        made.Operands.Add(operand.Kind switch
                        {
                            ASLXOperand.None => default,
                            ASLXOperand.Register => BytecodeOperand.Register(operand.Index),
                            ASLXOperand.Parameter => BytecodeOperand.Parameter(operand.Index),
                            ASLXOperand.Block => BytecodeOperand.ForBlock(function.Blocks[operand.Index]),
                            ASLXOperand.Symbol => BytecodeOperand.ForSymbol(Sym(operand.Index)),
                            ASLXOperand.Slot => BytecodeOperand.Slot(operand.Index, operand.Width, operand.IsFloat),
                            ASLXOperand.Integer => BytecodeOperand.Immediate(operand.Constant),
                            _ => BytecodeOperand.ImmediateReal(BitConverter.Int64BitsToDouble(operand.Constant)),
                        });
                    }

                    for (int c = 0; c < ip.CaseValues.Length; c++)
                    {
                        made.CaseValues.Add(ip.CaseValues[c]);
                        made.CaseTargets.Add(function.Blocks[ip.CaseBlocks[c]]);
                    }

                    block.Instructions.Add(made);
                }

                block.Freeze();
            }
        }

        for (int i = 0; i < _file.StaticSites; i++) module.ClaimStaticSite();
        return module;
    }

    // A call passes what its method takes: as many values, each of a kind the parameter holds
    private void CheckCalls(BytecodeModule module)
    {
        var bodies = new Dictionary<MethodSymbol, BytecodeFunction>(ReferenceEqualityComparer.Instance);
        foreach (BytecodeFunction function in module.Functions)
        {
            if (function.Symbol is { } symbol) bodies.TryAdd(symbol, function);
        }

        foreach (BytecodeFunction function in module.Functions)
        {
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    if (ip.Op is not (Op.Call or Op.CallVirt or Op.CallIface or Op.Invoke)) continue;
                    if (ip.Symbol is not MethodSymbol callee)
                    {
                        _problems.Add($"{function.Name}: a call names no method");
                        return;
                    }

                    int values = ip.Operands.Count(o => o.Kind != OperandKind.Block);
                    int takes = callee.Parameters.Count + (callee.IsStatic ? 0 : 1);
                    if (values != takes && !callee.Parameters.Any(p => p.IsVarargs) && callee.Intrinsic == Intrinsic.None
                        && bodies.TryGetValue(callee, out BytecodeFunction? target) && target.ParameterTypes.Count != values)
                    {
                        _problems.Add($"{function.Name}: a call to {callee.QualifiedName} passes {values} values, it takes {target.ParameterTypes.Count}");
                        return;
                    }
                }
            }
        }
    }

    // The parameters a function takes by address, as the runtime reads them: a struct method's receiver, each ref or
    // out parameter
    private static HashSet<int> AddressParameters(MethodSymbol? method)
    {
        var addresses = new HashSet<int>();
        if (method is null) return addresses;
        bool receiver = method.Container is TypeSymbol && !method.IsStatic;
        if (receiver && method.Container is TypeSymbol { AggregateKind: AggregateKind.Struct }) addresses.Add(0);
        for (int i = 0; i < method.Parameters.Count; i++)
        {
            if (method.Parameters[i].Mode != ParameterMode.Value) addresses.Add((receiver ? 1 : 0) + i);
        }

        return addresses;
    }

    // An address is only ever one: what a function reads or writes through is a local's, a field's, an element's or a
    // static's address, or a parameter it takes by address; and what it passes for a parameter taken by address is one
    // of those. A number never becomes a place to read or write.
    private void CheckAddresses(BytecodeModule module)
    {
        var bodies = new HashSet<MethodSymbol>(module.Functions.Where(f => f.Symbol is not null).Select(f => f.Symbol!), ReferenceEqualityComparer.Instance);
        foreach (BytecodeFunction function in module.Functions)
        {
            HashSet<int> own = AddressParameters(function.Symbol);
            var made = new HashSet<int>();
            var structs = new HashSet<int>();
            var references = new HashSet<int>();
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    if (ip.HasResult && !ip.ResultIsSlot && ip.Op is Op.Alloca or Op.FieldAddr or Op.ArrayAddr or Op.StaticAddr) made.Add(ip.Result);
                    else if (ip.HasResult && !ip.ResultIsSlot && ip.Type.Kind == BytecodeTypeKind.Struct && !Ops.IsComparison(ip.Op)) structs.Add(ip.Result);
                    else if (ip.HasResult && !ip.ResultIsSlot && (ip.Type.Kind == BytecodeTypeKind.Ptr || ip.Op == Op.StringOf) && !Ops.IsComparison(ip.Op)) references.Add(ip.Result);
                }
            }

            // A struct's value is where it is kept: a struct method is given it as its receiver; a local's slot is
            // passed as its address
            bool IsAddress(BytecodeOperand operand) => operand.Kind switch
            {
                OperandKind.Slot => true,
                OperandKind.Register => made.Contains(operand.Index) || structs.Contains(operand.Index),
                OperandKind.Parameter => own.Contains(operand.Index) || function.ParameterTypes[operand.Index].Kind == BytecodeTypeKind.Struct,
                _ => false,
            };

            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    int through = ip.Op switch
                    {
                        Op.Load or Op.StructStore => 0,
                        Op.Store => 1,
                        _ => -1,
                    };
                    if (through >= 0 && through < ip.Operands.Count && ip.Operands[through].Kind == OperandKind.Parameter && !IsAddress(ip.Operands[through]))
                    {
                        _problems.Add($"{function.Name}: reads or writes through parameter {ip.Operands[through].Index}, which it does not take by address");
                        return;
                    }

                    // A function of the file's own (a native reads its values itself); a struct method's receiver may also
                    // be a box, a reference
                    if (ip.Op is not (Op.Call or Op.CallVirt or Op.CallIface or Op.Invoke) || ip.Symbol is not MethodSymbol callee
                        || !bodies.Contains(callee)) continue;
                    HashSet<int> theirs = AddressParameters(callee);
                    if (theirs.Count == 0) continue;
                    bool receiver = callee.Container is TypeSymbol { AggregateKind: AggregateKind.Struct } && !callee.IsStatic;
                    int value = 0;
                    foreach (BytecodeOperand operand in ip.Operands)
                    {
                        if (operand.Kind == OperandKind.Block) continue;
                        bool boxed = receiver && value == 0 && (operand.Kind == OperandKind.Register ? references.Contains(operand.Index)
                            : operand.Kind == OperandKind.Parameter && function.ParameterTypes[operand.Index].Kind == BytecodeTypeKind.Ptr && !own.Contains(operand.Index));
                        if (theirs.Contains(value) && !IsAddress(operand) && !boxed)
                        {
                            _problems.Add($"{function.Name}: passes {callee.QualifiedName} a value that is no address for parameter {value}, which it takes by address");
                            return;
                        }

                        value++;
                    }
                }
            }
        }
    }

    private void Dynamic(BytecodeModule module)
    {
        foreach (int type in _file.ConstructedBases) module.ConstructedBases.Add((TypeSymbol)_symbols[type]!);
        foreach (int method in _file.DynamicDelegates) module.DynamicDelegates.Add((MethodSymbol)_symbols[method]!);
        foreach ((int method, int[] parameters) in _file.DynamicParameters)
        {
            module.DynamicParameters[(MethodSymbol)_symbols[method]!] = [.. parameters.Select(p => (ParameterSymbol)_symbols[p]!)];
        }

        foreach ((int method, int[] overloads) in _file.DynamicFunctions)
        {
            module.DynamicFunctions[(MethodSymbol)_symbols[method]!] = [.. overloads.Select(p => (MethodSymbol)_symbols[p]!)];
        }

        foreach ((int type, string name, int[] overloads) in _file.DynamicMethods)
        {
            module.DynamicMethods[((TypeSymbol)_symbols[type]!, name)] = [.. overloads.Select(p => (MethodSymbol)_symbols[p]!)];
        }

        foreach ((string name, int[] overloads) in _file.DynamicArrayMethods)
        {
            module.DynamicArrayMethods[name] = [.. overloads.Select(p => (MethodSymbol)_symbols[p]!)];
        }

        foreach ((string name, int[] overloads) in _file.DynamicTypeMethods)
        {
            module.DynamicTypeMethods[name] = [.. overloads.Select(p => (MethodSymbol)_symbols[p]!)];
        }
    }
}
