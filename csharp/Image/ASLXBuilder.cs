#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Image;

using ASL.Bytecode;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>
/// Makes the tables of a file from what the compiler made: every symbol the bytecode names, numbered as imports (found
/// by name in the library) or definitions (made by the file), every type, every function.
/// </summary>
/// <remarks>
/// Numbered in the order the code first names them, so the same compile gives the same numbers. What a compile in the
/// same process left in the library's shared tables (another script's instantiations of a library generic) never
/// reaches the file: an instantiated type lists the members its generic declares and only the instantiations this
/// program's code names.
/// </remarks>
internal sealed class ASLXBuilder
{
    private readonly Compilation _compilation;
    private readonly Compilation? _library;
    private readonly BytecodeModule _module;
    private readonly bool _strip;

    private readonly Dictionary<Symbol, int> _imports = new(ReferenceEqualityComparer.Instance);
    private readonly List<Symbol> _importOrder = [];
    private readonly Dictionary<Symbol, int> _definitions = new(ReferenceEqualityComparer.Instance);
    private readonly List<Symbol> _definitionOrder = [];
    private readonly Dictionary<Symbol, bool> _isImport = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<ASLType, int> _types = new(ReferenceEqualityComparer.Instance);
    private readonly List<ASLType> _typeOrder = [];
    private readonly Queue<Symbol> _pending = [];
    private readonly Dictionary<string, int> _fileNumbers = new(StringComparer.Ordinal);
    private readonly List<string> _libraryFiles = [];
    private readonly HashSet<string> _own;
    private readonly string[] _files;
    private readonly string[] _apiFiles;

    public ASLXBuilder(Compilation compilation, BytecodeModule module, IReadOnlyList<string> files, IReadOnlyList<string> apiFiles, bool strip)
    {
        _compilation = compilation;
        _library = compilation.Library;
        _module = module;
        _strip = strip;
        _files = [.. files];
        _apiFiles = [.. apiFiles];
        _own = new HashSet<string>(files, StringComparer.Ordinal);
        for (int i = 0; i < _files.Length; i++) _fileNumbers.TryAdd(_files[i], i + 1);
        for (int i = 0; i < _apiFiles.Length; i++) _fileNumbers.TryAdd(_apiFiles[i], _files.Length + i + 1);
    }

    /// <summary>The tables.</summary>
    public ASLXFile Build(byte[] sourceHash)
    {
        // Everything the code names, in its order
        foreach (BytecodeFunction function in _module.Functions)
        {
            Sym(function.Symbol);
            Bc(function.ReturnType);
            foreach (BytecodeType parameter in function.ParameterTypes) Bc(parameter);
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    Bc(ip.Type);
                    Bc(ip.SecondType);
                    if (ip.DeclaredType is { } declared) Type(declared);
                    Sym(ip.Symbol);
                    foreach (BytecodeOperand operand in ip.Operands)
                    {
                        if (operand.Kind == OperandKind.Symbol) Sym(operand.Symbol);
                    }
                }
            }
        }

        Drain();

        // The program's own modules and every type they declare, whether or not code names it (a host makes one by name)
        foreach (ModuleSymbol module in _compilation.Modules.Values.OrderBy(m => m.Name, StringComparer.Ordinal))
        {
            if (IsImport(module)) continue;
            foreach (TypeSymbol type in module.Types)
            {
                if (type.File is { } typeFile && _own.Contains(typeFile.Name)) Sym(type);
            }
        }

        Drain();

        var functionSymbols = new HashSet<MethodSymbol>(_module.Functions.Where(f => f.Symbol != null).Select(f => f.Symbol!), ReferenceEqualityComparer.Instance);
        List<MethodSymbol> statics = [.. _compilation.StaticInitializers.Where(functionSymbols.Contains)];
        foreach (MethodSymbol method in statics) Sym(method);
        foreach (MethodSymbol method in _module.GenericStaticInitializers) Sym(method);

        // The dynamic tables, in an order of their own (their dictionaries' is not one): by name
        foreach (TypeSymbol type in _module.ConstructedBases.OrderBy(Canonical, StringComparer.Ordinal)) Sym(type);
        foreach (MethodSymbol method in _module.DynamicDelegates.OrderBy(Canonical, StringComparer.Ordinal)) Sym(method);
        foreach (var entry in _module.DynamicParameters.OrderBy(e => Canonical(e.Key), StringComparer.Ordinal))
        {
            Sym(entry.Key);
            foreach (ParameterSymbol parameter in entry.Value) Sym(parameter);
        }

        foreach (var entry in _module.DynamicFunctions.OrderBy(e => Canonical(e.Key), StringComparer.Ordinal))
        {
            Sym(entry.Key);
            foreach (MethodSymbol method in entry.Value) Sym(method);
        }

        foreach (var entry in _module.DynamicMethods.OrderBy(e => Canonical(e.Key.Type) + "|" + e.Key.Name, StringComparer.Ordinal))
        {
            Sym(entry.Key.Type);
            foreach (MethodSymbol method in entry.Value) Sym(method);
        }

        foreach (var entry in _module.DynamicArrayMethods.OrderBy(e => e.Key, StringComparer.Ordinal))
        {
            foreach (MethodSymbol method in entry.Value) Sym(method);
        }

        foreach (var entry in _module.DynamicTypeMethods.OrderBy(e => e.Key, StringComparer.Ordinal))
        {
            foreach (MethodSymbol method in entry.Value) Sym(method);
        }

        Drain();

        var file = new ASLXFile
        {
            Flags = (ushort)((_strip ? ASLXFormat.FlagStripped : ASLXFormat.FlagDebug) | (_library is null ? ASLXFormat.FlagNoStandardLibrary : 0)),
            SourceHash = sourceHash,
            ModuleName = _module.Name,
            Files = _files,
            APIFiles = _apiFiles,
        };

        foreach (ASLType type in _typeOrder) file.Types.Add(TypeRef(type));
        foreach (Symbol symbol in _importOrder) file.Imports.Add(Import(symbol));
        foreach (Symbol symbol in _definitionOrder) file.Definitions.Add(Definition(symbol));

        // The natives: every extern method of the symbol space, in its order
        for (int i = 0; i < _importOrder.Count + _definitionOrder.Count; i++)
        {
            Symbol symbol = i < _importOrder.Count ? _importOrder[i] : _definitionOrder[i - _importOrder.Count];
            if (symbol is MethodSymbol method && (method.Modifiers & Modifier.Extern) != 0)
            {
                file.Natives.Add(new ASLXNative { Symbol = i, Name = method.QualifiedName, Signature = NativeSignature(method) });
            }
        }

        var functionIndex = new Dictionary<BytecodeFunction, int>(ReferenceEqualityComparer.Instance);
        foreach (BytecodeFunction function in _module.Functions)
        {
            functionIndex[function] = file.Functions.Count;
            file.Functions.Add(Function(function));
        }

        if (!_strip)
        {
            file.Debug = [.. _module.Functions.Select(Debug)];
        }

        foreach (BytecodeFunction function in _module.Functions)
        {
            if (function.Symbol is not { } symbol || symbol.File is not { } source || !_own.Contains(source.Name)) continue;
            if (symbol.IsScriptBody)
            {
                file.Exports.Add(new ASLXExport { Function = functionIndex[function], Kind = ASLXExport.ScriptBody, Name = function.Name });
            }
            else if (!symbol.IsInstantiation && ((symbol.Modifiers & Modifier.Public) != 0 || (symbol.Container is TypeSymbol holder && Compilation.IsLooseHolder(holder))))
            {
                file.Exports.Add(new ASLXExport { Function = functionIndex[function], Kind = ASLXExport.Public, Name = function.Name });
            }
        }

        file.StaticInitializers = [.. statics.Select(Index)];
        file.GenericStaticInitializers = [.. _module.GenericStaticInitializers.Select(Index)];

        file.ConstructedBases = Sorted(_module.ConstructedBases.Select(Index));
        file.DynamicDelegates = Sorted(_module.DynamicDelegates.Select(Index));
        file.DynamicParameters = [.. _module.DynamicParameters.Select(e => (Index(e.Key), e.Value.Select(Index).ToArray())).OrderBy(e => e.Item1)];
        file.DynamicFunctions = [.. _module.DynamicFunctions.Select(e => (Index(e.Key), e.Value.Select(Index).ToArray())).OrderBy(e => e.Item1)];
        file.DynamicMethods = [.. _module.DynamicMethods.Select(e => (Index(e.Key.Type), e.Key.Name, e.Value.Select(Index).ToArray()))
            .OrderBy(e => e.Item1).ThenBy(e => e.Name, StringComparer.Ordinal)];
        file.DynamicArrayMethods = [.. _module.DynamicArrayMethods.Select(e => (e.Key, e.Value.Select(Index).ToArray())).OrderBy(e => e.Key, StringComparer.Ordinal)];
        file.DynamicTypeMethods = [.. _module.DynamicTypeMethods.Select(e => (e.Key, e.Value.Select(Index).ToArray())).OrderBy(e => e.Key, StringComparer.Ordinal)];
        file.StaticSites = _module.StaticSiteCount;
        file.LibraryFiles = [.. _libraryFiles];
        file.Budget = ASLXVerifier.BudgetOf(file);
        return file;
    }

    private static int[] Sorted(IEnumerable<int> values)
    {
        int[] sorted = [.. values];
        Array.Sort(sorted);
        return sorted;
    }

    private static string Canonical(Symbol symbol)
        => symbol.QualifiedName + "|" + symbol.Kind + (symbol is MethodSymbol method ? "|" + method.Signature + (method.IsPropertySet || method.IsIndexerSet ? "=" : "") : "");

    /// <summary>A method's signature as a native's: <c>Game.Players.setGlow(int, int): void</c>.</summary>
    internal static string NativeSignature(MethodSymbol method)
        => $"{method.QualifiedName}({string.Join(", ", method.Parameters.Select(p => p.Type))}): {method.ReturnType}";

    private int Index(Symbol symbol)
        => _imports.TryGetValue(symbol, out int import) ? import
            : _definitions.TryGetValue(symbol, out int definition) ? _importOrder.Count + definition
            : throw new InvalidOperationException($"{symbol} was never numbered");

    private int TypeIndex(ASLType type) => _types[type];

    private int OptionalType(ASLType? type) => type is null ? -1 : TypeIndex(type);

    private void Drain()
    {
        while (_pending.Count > 0)
        {
            References(_pending.Dequeue());
        }
    }

    // A symbol the file names: an import (its parents first, so a parent's number is always lower) or a definition,
    // whose own references are followed later
    private void Sym(Symbol? symbol)
    {
        if (symbol is null || _imports.ContainsKey(symbol) || _definitions.ContainsKey(symbol)) return;
        if (symbol is LocalSymbol) throw new InvalidOperationException($"the bytecode names a local, {symbol.Name}, which a file cannot hold");
        if (IsImport(symbol))
        {
            Sym(ImportParent(symbol));
            if (_imports.ContainsKey(symbol)) return;
            _imports[symbol] = _importOrder.Count;
            _importOrder.Add(symbol);
            return;
        }

        _definitions[symbol] = _definitionOrder.Count;
        _definitionOrder.Add(symbol);
        _pending.Enqueue(symbol);
    }

    private void Bc(BytecodeType type)
    {
        if (type.Aggregate is { } aggregate) Sym(aggregate);
    }

    private void Type(ASLType? type)
    {
        if (type is null || _types.ContainsKey(type)) return;
        switch (type)
        {
            case AggregateType aggregate:
                Sym(aggregate.Definition);
                foreach (ASLType argument in aggregate.TypeArguments) Type(argument);
                break;
            case TypeParameterType parameter:
                Sym(parameter.Symbol);
                break;
            case ArrayType { Items: { } items }:
                foreach (ASLType item in items) Type(item);
                break;
            case ArrayType array:
                Type(array.Element);
                break;
            case NullableType nullable:
                Type(nullable.Element);
                break;
            case LiteralType literal:
                Type(literal.Base);
                break;
            case UnionType union:
                foreach (ASLType member in union.Members) Type(member);
                break;
            case RecordType record:
                Type(record.Key);
                Type(record.Value);
                break;
        }

        if (_types.ContainsKey(type)) return;
        _types[type] = _typeOrder.Count;
        _typeOrder.Add(type);
    }

    // What a definition names besides itself, in the order its record is written
    private void References(Symbol symbol)
    {
        Sym(symbol.Container);
        switch (symbol)
        {
            case TypeSymbol type:
                Sym(type.InstantiatedFrom);
                foreach (ASLType argument in type.TypeArguments) Type(argument);
                foreach (TypeParameterSymbol parameter in type.TypeParameters) Sym(parameter);
                Type(type.ConstructedSelf);
                Type(type.BaseType);
                foreach (ASLType face in type.Interfaces) Type(face);
                Type(type.BackingType);
                foreach (Symbol member in type.Members)
                {
                    if (type.InstantiatedFrom is not null && IsArtifact(member)) continue;
                    Sym(member);
                }

                break;
            case TypeParameterSymbol parameter:
                Type(parameter.BaseConstraint);
                foreach (ASLType face in parameter.InterfaceConstraints) Type(face);
                break;
            case FieldSymbol field:
                Type(field.Type);
                break;
            case ParameterSymbol parameter:
                Type(parameter.Type);
                Type(parameter.GroupProps);
                break;
            case MethodSymbol method:
                Sym(method.InstantiatedFrom);
                foreach (ASLType argument in method.TypeArguments) Type(argument);
                foreach (TypeParameterSymbol parameter in method.TypeParameters) Sym(parameter);
                foreach (ParameterSymbol parameter in method.Parameters) Sym(parameter);
                Type(method.ReturnType);
                break;
        }
    }

    // An instantiation made for some set of arguments, which a closed type gains as programs use it: listed only when
    // this program's code named it
    private static bool IsArtifact(Symbol member)
        => member is MethodSymbol { IsInstantiation: true } || (member is FieldSymbol field && field.Name.Contains('<', StringComparison.Ordinal));

    // Whether the library declares this very symbol under its name (with no library: whether it is a built-in's)
    private bool IsImport(Symbol symbol)
    {
        if (_isImport.TryGetValue(symbol, out bool known)) return known;
        _isImport[symbol] = false;
        bool import = symbol switch
        {
            ModuleSymbol module => _library != null && _library.Modules.TryGetValue(module.Name, out ModuleSymbol? shared) && ReferenceEquals(shared, module),
            TypeSymbol type => type.InstantiatedFrom is null && type.Container switch
            {
                ModuleSymbol module => (_library != null ? IsImport(module) : type.IsBuiltIn) && ReferenceEquals(module.Find(type.Name, type.OwnArity), type),
                TypeSymbol owner => IsImport(owner) && NestedType(owner, type.Name, type.OwnArity) is { } found && ReferenceEquals(found, type),
                _ => false,
            },
            FieldSymbol field => !IsArtifact(field) && field.Container is TypeSymbol owner && IsImport(owner)
                && ReferenceEquals(owner.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == field.Name), field),
            EnumMemberSymbol member => member.Container is TypeSymbol owner && IsImport(owner)
                && ReferenceEquals(owner.Members.OfType<EnumMemberSymbol>().FirstOrDefault(f => f.Name == member.Name), member),
            MethodSymbol method => !method.IsInstantiation && method.Container is TypeSymbol owner && IsImport(owner)
                && MethodMatches(owner, method).Contains(method),
            ParameterSymbol parameter => parameter.Container is MethodSymbol method && IsImport(method)
                && parameter.Ordinal < method.Parameters.Count && ReferenceEquals(method.Parameters[parameter.Ordinal], parameter),
            TypeParameterSymbol parameter => parameter.Container switch
            {
                TypeSymbol owner => IsImport(owner) && parameter.Ordinal < owner.TypeParameters.Count && ReferenceEquals(owner.TypeParameters[parameter.Ordinal], parameter),
                MethodSymbol owner => IsImport(owner) && parameter.Ordinal < owner.TypeParameters.Count && ReferenceEquals(owner.TypeParameters[parameter.Ordinal], parameter),
                _ => false,
            },
            _ => false,
        };
        _isImport[symbol] = import;
        return import;
    }

    internal static TypeSymbol? NestedType(TypeSymbol owner, string name, int arity)
        => owner.Members.OfType<TypeSymbol>().FirstOrDefault(t => t.Name == name && t.OwnArity == arity);

    /// <summary>The methods of a type an import of this one could mean: alike in kind, name, signature and setter-ness.</summary>
    internal static List<MethodSymbol> MethodMatches(TypeSymbol owner, MethodSymbol method)
        => MethodMatches(owner, method.Kind, method.Name, method.Signature, Setter(method));

    internal static List<MethodSymbol> MethodMatches(TypeSymbol owner, SymbolKind kind, string name, string signature, byte setter)
        => [.. owner.Members.OfType<MethodSymbol>().Where(m => !m.IsInstantiation && m.Kind == kind && m.Name == name
            && Setter(m) == setter && m.Signature == signature)];

    internal static byte Setter(MethodSymbol method) => (byte)((method.IsPropertySet ? 1 : 0) | (method.IsIndexerSet ? 2 : 0));

    private static Symbol? ImportParent(Symbol symbol) => symbol switch
    {
        ModuleSymbol => null,
        TypeSymbol { Container: ModuleSymbol } => null,
        _ => symbol.Container,
    };

    private ASLXImport Import(Symbol symbol) => symbol switch
    {
        ModuleSymbol module => new ASLXImport { Kind = ASLXImport.Module, Name = module.Name },
        TypeSymbol { Container: ModuleSymbol module } type => new ASLXImport { Kind = ASLXImport.Type, ModulePath = module.Name, Name = type.Name, Arity = type.OwnArity },
        TypeSymbol type => new ASLXImport { Kind = ASLXImport.NestedType, Parent = Index(type.Container!), Name = type.Name, Arity = type.OwnArity },
        FieldSymbol field => new ASLXImport { Kind = ASLXImport.Field, Parent = Index(field.Container!), Name = field.Name },
        EnumMemberSymbol member => new ASLXImport { Kind = ASLXImport.EnumMember, Parent = Index(member.Container!), Name = member.Name },
        MethodSymbol method => new ASLXImport
        {
            Kind = ASLXImport.Method,
            Parent = Index(method.Container!),
            SymbolKind = (byte)method.Kind,
            Name = method.Name,
            Signature = method.Signature,
            Flags = Setter(method),
            Nth = MethodMatches((TypeSymbol)method.Container!, method).IndexOf(method),
        },
        ParameterSymbol parameter => new ASLXImport { Kind = ASLXImport.Parameter, Parent = Index(parameter.Container!), Arity = parameter.Ordinal },
        TypeParameterSymbol parameter => new ASLXImport { Kind = ASLXImport.TypeParameter, Parent = Index(parameter.Container!), Arity = parameter.Ordinal },
        _ => throw new InvalidOperationException($"{symbol} cannot be imported"),
    };

    private int FileNumber(SourceFile? file)
    {
        if (file is null) return 0;
        if (_fileNumbers.TryGetValue(file.Name, out int number)) return number;
        if (_strip) return 0;
        _libraryFiles.Add(file.Name);
        number = _files.Length + _apiFiles.Length + _libraryFiles.Count;
        _fileNumbers[file.Name] = number;
        return number;
    }

    private ASLXDefinition Definition(Symbol symbol)
    {
        var d = new ASLXDefinition
        {
            Name = symbol.Name,
            Container = symbol.Container is { } container ? Index(container) : -1,
            Modifiers = (int)symbol.Modifiers,
            File = FileNumber(symbol.File),
        };
        switch (symbol)
        {
            case ModuleSymbol:
                d.Kind = ASLXDefinition.ModuleKind;
                break;
            case TypeSymbol type:
                d.Kind = ASLXDefinition.TypeKind;
                d.AggregateKind = (byte)type.AggregateKind;
                d.OwnArity = type.OwnArity;
                d.InheritedTypeParameters = type.InheritedTypeParameters;
                d.TypeFlags = (byte)((type.IsShape ? 1 : 0) | (type.IsFlags ? 2 : 0));
                d.InstantiatedFrom = type.InstantiatedFrom is { } from ? Index(from) : -1;
                d.TypeArguments = [.. type.TypeArguments.Select(TypeIndex)];
                d.TypeParameters = [.. type.TypeParameters.Select(Index)];
                d.ConstructedSelf = OptionalType(type.ConstructedSelf);
                d.BaseType = OptionalType(type.BaseType);
                d.Interfaces = [.. type.Interfaces.Select(TypeIndex)];
                d.BackingType = OptionalType(type.BackingType);
                d.Members = [.. type.Members.Where(m => type.InstantiatedFrom is null || !IsArtifact(m) || _definitions.ContainsKey(m) || _imports.ContainsKey(m)).Select(Index)];
                d.Attributes = [.. type.Attributes.Select(AttributeName).Where(n => n.Length > 0)];
                break;
            case TypeParameterSymbol parameter:
                d.Kind = ASLXDefinition.TypeParameterKind;
                d.Ordinal = parameter.Ordinal;
                d.BaseConstraint = OptionalType(parameter.BaseConstraint);
                d.InterfaceConstraints = [.. parameter.InterfaceConstraints.Select(TypeIndex)];
                break;
            case FieldSymbol field:
                d.Kind = ASLXDefinition.FieldKind;
                d.Type = TypeIndex(field.Type);
                d.FieldFlags = (byte)((field.IsOptional ? 1 : 0) | (IsArtifact(field) ? 2 : 0));
                d.SlotIndex = field.SlotIndex;
                break;
            case EnumMemberSymbol member:
                d.Kind = ASLXDefinition.EnumMemberKind;
                d.Value = member.Value;
                break;
            case ParameterSymbol parameter:
                d.Kind = ASLXDefinition.ParameterKind;
                d.Type = TypeIndex(parameter.Type);
                d.Ordinal = parameter.Ordinal;
                d.Mode = (byte)parameter.Mode;
                d.ParameterFlags = (byte)((parameter.IsVarargs ? 1 : 0) | (parameter.IsNamed ? 2 : 0) | (parameter.IsPropsRest ? 4 : 0));
                d.Group = parameter.Group;
                d.GroupLabel = parameter.GroupLabel;
                d.LocalName = parameter.LocalName;
                d.GroupProps = OptionalType(parameter.GroupProps);
                (d.DefaultKind, d.DefaultLiteral, d.DefaultText) = Default(parameter.DefaultValue);
                break;
            case MethodSymbol method:
                d.Kind = ASLXDefinition.MethodKind;
                d.SymbolKind = (byte)method.Kind;
                d.Intrinsic = (int)method.Intrinsic;
                d.MethodFlags = (ushort)((method.IsScriptBody ? 1 : 0) | (method.IsInstantiation ? 2 : 0) | (method.IsIndexer ? 4 : 0)
                    | (method.IsIndexerSet ? 8 : 0) | (method.IsCompoundOperator ? 16 : 0) | (method.IsImplicitConversion ? 32 : 0)
                    | (method.IsPropertyGet ? 64 : 0) | (method.IsPropertySet ? 128 : 0));
                d.InstantiatedFrom = method.InstantiatedFrom is { } generic ? Index(generic) : -1;
                d.TypeArguments = [.. method.TypeArguments.Select(TypeIndex)];
                d.Operator = (int)method.Operator;
                d.TypeParameters = [.. method.TypeParameters.Select(Index)];
                d.Parameters = [.. method.Parameters.Select(Index)];
                d.ReturnType = TypeIndex(method.ReturnType);
                d.MethodIndex = method.MethodIndex;
                break;
            default:
                throw new InvalidOperationException($"{symbol} cannot be defined in a file");
        }

        return d;
    }

    private static string AttributeName(AttributeSyntax attribute)
        => attribute.Type is NamedTypeSyntax { Segments.Count: > 0 } named ? named.Segments[^1].Name : string.Empty;

    // A parameter's default as the host can give it: a literal (or a negated one), or only that there is one
    private static (byte Kind, byte Literal, string Text) Default(Expression? value)
    {
        static byte LiteralOf(Lexing.TokenKind kind) => kind switch
        {
            Lexing.TokenKind.IntLiteral => 1,
            Lexing.TokenKind.FloatLiteral => 2,
            Lexing.TokenKind.DoubleLiteral => 3,
            Lexing.TokenKind.StringLiteral => 4,
            Lexing.TokenKind.CharLiteral => 5,
            Lexing.TokenKind.True => 6,
            Lexing.TokenKind.False => 7,
            Lexing.TokenKind.Null => 8,
            _ => 0,
        };

        return value switch
        {
            null => (0, 0, string.Empty),
            LiteralExpression literal when LiteralOf(literal.Literal) is var kind and > 0 => (1, kind, literal.Text),
            UnaryExpression { Operator: Lexing.TokenKind.Minus, Operand: LiteralExpression literal } when LiteralOf(literal.Literal) is var kind and > 0
                => (2, kind, literal.Text),
            _ => (3, 0, string.Empty),
        };
    }

    private ASLXTypeRef TypeRef(ASLType type)
    {
        switch (type)
        {
            case AggregateType aggregate:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Aggregate, Symbol = Index(aggregate.Definition), Types = [.. aggregate.TypeArguments.Select(TypeIndex)] };
            case TypeParameterType parameter:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Parameter, Symbol = Index(parameter.Symbol) };
            case ArrayType { Items: { } items }:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Tuple, Types = [.. items.Select(TypeIndex)] };
            case ArrayType array:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Array, Element = TypeIndex(array.Element), Rank = array.Rank };
            case NullableType nullable:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Nullable, Element = TypeIndex(nullable.Element) };
            case LiteralType literal:
                var made = new ASLXTypeRef { Tag = ASLXTypeRef.Literal, Element = TypeIndex(literal.Base), Text = literal.Text };
                switch (literal.Value)
                {
                    case string text: made.LiteralKind = 0; made.LiteralString = text; break;
                    case long integer: made.LiteralKind = 1; made.LiteralInteger = integer; break;
                    case int integer: made.LiteralKind = 1; made.LiteralInteger = integer; break;
                    case double real: made.LiteralKind = 2; made.LiteralReal = real; break;
                    case bool flag: made.LiteralKind = 3; made.LiteralBool = flag; break;
                    default: throw new InvalidOperationException($"a literal type of {literal.Value?.GetType().Name}");
                }

                return made;
            case UnionType union:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Union, Types = [.. union.Members.Select(TypeIndex)] };
            case RecordType record:
                return new ASLXTypeRef { Tag = ASLXTypeRef.Record, Element = TypeIndex(record.Key), Second = TypeIndex(record.Value) };
            case PrimitiveType when ReferenceEquals(type, _compilation.Types.Object):
                return new ASLXTypeRef { Tag = ASLXTypeRef.Object };
            case PrimitiveType primitive:
                return new ASLXTypeRef { Tag = (byte)primitive.Kind };
            default:
                throw new InvalidOperationException($"the type {type} cannot be written");
        }
    }

    private ASLXBytecodeType BcRef(BytecodeType type)
        => new() { Kind = (byte)type.Kind, Aggregate = type.Aggregate is { } aggregate ? Index(aggregate) : -1 };

    private ASLXFunction Function(BytecodeFunction function)
    {
        var made = new ASLXFunction
        {
            Symbol = function.Symbol is { } symbol ? Index(symbol) : -1,
            Name = function.Name,
            ReturnType = BcRef(function.ReturnType),
            ParameterTypes = [.. function.ParameterTypes.Select(BcRef)],
            RegisterCount = function.RegisterCount,
            Blocks = new ASLXInstruction[function.Blocks.Count][],
        };
        for (int b = 0; b < function.Blocks.Count; b++)
        {
            List<BytecodeInstruction> instructions = function.Blocks[b].Instructions;
            var block = new ASLXInstruction[instructions.Count];
            for (int i = 0; i < instructions.Count; i++) block[i] = Instruction(instructions[i]);
            made.Blocks[b] = block;
        }

        return made;
    }

    private ASLXInstruction Instruction(BytecodeInstruction ip)
    {
        var made = new ASLXInstruction { Op = (byte)ip.Op, Type = BcRef(ip.Type) };
        byte flags = 0;
        if (ip.HasResult)
        {
            flags |= ASLXInstruction.HasResult;
            made.Result = ip.Result;
            if (ip.ResultIsSlot)
            {
                flags |= ASLXInstruction.ResultIsSlot;
                made.ResultSlotWidth = ip.ResultSlotWidth;
                if (ip.ResultSlotIsFloat) flags |= ASLXInstruction.ResultSlotIsFloat;
            }
        }

        if (ip.Dispatches) flags |= ASLXInstruction.Dispatches;
        if (ip.Unwind is { } unwind)
        {
            flags |= ASLXInstruction.HasUnwind;
            made.Unwind = unwind.Index;
        }

        if (ip.DeclaredType is { } declared)
        {
            flags |= ASLXInstruction.HasDeclaredType;
            made.DeclaredType = TypeIndex(declared);
        }

        if (ip.Symbol is { } symbol)
        {
            flags |= ASLXInstruction.HasSymbol;
            made.Symbol = Index(symbol);
        }

        made.Operands = [.. ip.Operands.Select(Operand)];

        byte extras = 0;
        if (ip.IntConstant != 0) { extras |= ASLXInstruction.ExtraInteger; made.Integer = ip.IntConstant; }
        if (BitConverter.DoubleToInt64Bits(ip.FloatConstant) != 0) { extras |= ASLXInstruction.ExtraReal; made.Real = ip.FloatConstant; }
        if (ip.TextConstant.Length > 0) { extras |= ASLXInstruction.ExtraText; made.Text = ip.TextConstant; }

        // The member an `any` is asked for, by name
        if (ip.SiteTarget is string member)
        {
            extras |= ASLXInstruction.ExtraMember;
            made.Member = member;
        }

        if (ip.SecondType.Kind != BytecodeTypeKind.Void || ip.SecondType.Aggregate is not null)
        {
            extras |= ASLXInstruction.ExtraSecondType;
            made.SecondType = BcRef(ip.SecondType);
        }

        if (ip.CaseValues.Count > 0 || ip.CaseTargets.Count > 0)
        {
            extras |= ASLXInstruction.ExtraCases;
            made.CaseValues = [.. ip.CaseValues];
            made.CaseBlocks = [.. ip.CaseTargets.Select(t => t.Index)];
        }

        if (extras != 0)
        {
            flags |= ASLXInstruction.HasExtras;
            made.Extras = extras;
        }

        made.Flags = flags;
        return made;
    }

    private ASLXOperand Operand(BytecodeOperand operand) => operand.Kind switch
    {
        OperandKind.None => new ASLXOperand { Kind = ASLXOperand.None },
        OperandKind.Register => new ASLXOperand { Kind = ASLXOperand.Register, Index = operand.Index },
        OperandKind.Parameter => new ASLXOperand { Kind = ASLXOperand.Parameter, Index = operand.Index },
        OperandKind.Block => new ASLXOperand { Kind = ASLXOperand.Block, Index = operand.Block!.Index },
        OperandKind.Symbol => new ASLXOperand { Kind = ASLXOperand.Symbol, Index = Index(operand.Symbol!) },
        OperandKind.Slot => new ASLXOperand { Kind = ASLXOperand.Slot, Index = operand.Index, Width = (byte)operand.Width, IsFloat = operand.IsFloat },
        OperandKind.Immediate => new ASLXOperand { Kind = ASLXOperand.Integer, Constant = operand.Constant },
        OperandKind.ImmediateReal => new ASLXOperand { Kind = ASLXOperand.Real, Constant = operand.Constant },
        _ => throw new InvalidOperationException("an operand naming nothing"),
    };

    private ASLXFunctionDebug Debug(BytecodeFunction function)
    {
        SourceFile? source = function.Symbol?.File;
        var debug = new ASLXFunctionDebug
        {
            File = FileNumber(source),
            ParameterNames = [.. function.ParameterNames],
            BlockNames = [.. function.Blocks.Select(b => b.Name)],
        };
        if (source is null || source.Text.Length == 0) return debug;
        var instructions = new List<int>();
        var lines = new List<int>();
        var columns = new List<int>();
        int at = 0, lastLine = -1, lastColumn = -1;
        foreach (BytecodeBlock block in function.Blocks)
        {
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (!ip.Span.IsEmpty)
                {
                    LineColumn position = source.PositionOf(ip.Span.Start);
                    if (position.Line != lastLine || position.Column != lastColumn)
                    {
                        instructions.Add(at);
                        lines.Add(position.Line);
                        columns.Add(position.Column);
                        lastLine = position.Line;
                        lastColumn = position.Column;
                    }
                }

                at++;
            }
        }

        debug.Instructions = [.. instructions];
        debug.Lines = [.. lines];
        debug.Columns = [.. columns];
        return debug;
    }
}
