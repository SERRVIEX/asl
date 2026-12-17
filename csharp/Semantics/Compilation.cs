#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Parsing;
using ASL.Syntax;

/// <summary>One source file and what parsing it produced.</summary>
/// <param name="File">The file.</param>
/// <param name="Unit">Its syntax.</param>
public readonly record struct ParsedFile(SourceFile File, CompilationUnitSyntax Unit);

/// <summary>Every file being compiled together, and the symbols they declare.</summary>
/// <remarks>
/// <para>
/// Declarations are collected in passes, and the order is forced by what each needs. Every type must
/// exist before any base type is resolved, or a class extending one declared later in the file
/// would fail. Every base type must be resolved before members are created, or a field of an
/// inherited type would not find it. And every member must exist before any body is bound, or a
/// method calling one declared below it would not see it.
/// </para>
/// <para>
/// That is the whole reason this is not one recursive walk: a language where declaration order does
/// not matter cannot be compiled in one.
/// </para>
/// </remarks>
public sealed partial class Compilation
{
    /// <summary>The name of the function that makes a type's attributes; a member's is this, <c>$</c> and its name.</summary>
    public const string AttributesFunction = "$attributes";

    private readonly List<ParsedFile> _files = [];
    private readonly Dictionary<string, ModuleSymbol> _modules = new(StringComparer.Ordinal);
    private readonly Dictionary<TypeSymbol, ParsedFile> _typeFiles = [];

    // Every generic type named with arguments, checked against its constraints once every declaration is in
    private readonly List<(TypeSymbol Type, IReadOnlyList<ASLType> Arguments, Span Span, SourceFile? File)> _constrained = [];
    private readonly Dictionary<MethodSymbol, BoundBlock> _bodies = [];
    private readonly HashSet<TypeSymbol> _headersResolved = [];
    private readonly Dictionary<TypeSymbol, MethodSymbol> _fieldInitializers = [];
    private readonly Dictionary<TypeSymbol, MethodSymbol> _staticInitializers = [];
    private readonly Dictionary<MethodSymbol, BoundAnonymousMethod> _closures = [];
    private readonly Dictionary<MethodSymbol, IteratorInfo> _iterators = [];
    private readonly Dictionary<MethodSymbol, AsyncInfo> _asyncs = [];

    private readonly IReadOnlyDictionary<string, TypeSymbol> _builtins;

    // What this compilation builds on: the standard library, compiled once and shared by every script
    private readonly Compilation? _library;

    // Fields with no type written: being inferred (false) or done (true)
    private readonly Dictionary<FieldSymbol, bool> _inferred = [];

    private Instantiations? _instantiations;

    // Made from a compiled file (Image/ASLXLinker): its static initialisers in the order the file gives them
    private IReadOnlyList<MethodSymbol>? _imageStaticInitializers;

    private readonly Dictionary<TypeSymbol, ASLType?> _aliases = [];

    /// <summary>The types, interned.</summary>
    public TypeSystem Types { get; }

    /// <summary>The library this compilation builds on, or null.</summary>
    public Compilation? Library => _library;

    /// <summary>The generic instantiations made so far: the library's, when there is one, so every
    /// script over it shares them.</summary>
    public Instantiations Instantiations => _library?.Instantiations ?? (_instantiations ??= new Instantiations());

    /// <summary>The types the language declares for itself, by name.</summary>
    public IReadOnlyDictionary<string, TypeSymbol> BuiltInTypes => _builtins;

    /// <summary>Everything reported so far.</summary>
    public DiagnosticBag Diagnostics { get; } = new();

    /// <summary>The modules declared, by name.</summary>
    public IReadOnlyDictionary<string, ModuleSymbol> Modules => _modules;

    /// <summary>The files being compiled.</summary>
    public IReadOnlyList<ParsedFile> Files => _files;

    /// <summary>Whether the files added are judged by the language's lint (<see cref="Linter"/>); the standard library is not.</summary>
    public bool Lint { get; set; } = true;

    /// <summary>The classes this compilation declared (nested and generated ones too), known once
    /// <see cref="Release()"/> has run; empty before.</summary>
    public Owned OwnTypes { get; private set; } = new([]);

    /// <summary>Every static initialiser, each after the ones whose statics it reads.</summary>
    /// <remarks>
    /// <para>
    /// Statics belong to whoever is running the program, so whoever that is has to fill them in.
    /// Skipping it leaves every static reading as its zero — and a `const int Side = 16` that reads
    /// as nothing makes the loops using it do nothing at all, silently.
    /// </para>
    /// <para>
    /// Running them in the order they were declared does the same thing for the same reason: an
    /// initialiser built out of another module's consts, run before that module's, reads them as their
    /// zero. So they come out in dependency order instead — see CompilationStaticOrder.cs. The library's
    /// come first regardless, having nothing of a script's to read.
    /// </para>
    /// </remarks>
    public IEnumerable<MethodSymbol> StaticInitializers
        => _imageStaticInitializers ?? (_library is null ? InDependencyOrder() : _library.StaticInitializers.Concat(InDependencyOrder()));

    /// <summary>Whether this compilation was made from a compiled file rather than from source.</summary>
    public bool IsFromImage => _imageStaticInitializers is not null;

    /// <summary>Every bound body, by the method that owns it: the library's too, over one.</summary>
    public IReadOnlyDictionary<MethodSymbol, BoundBlock> Bodies
    {
        get
        {
            if (_library is null)
            {
                return _bodies;
            }

            var all = new Dictionary<MethodSymbol, BoundBlock>(_library.Bodies);
            foreach ((MethodSymbol method, BoundBlock body) in _bodies)
            {
                all[method] = body;
            }

            return all;
        }
    }

    /// <summary>The object literals' own types, one for each set of fields (<c>{ d: int, asd: string }</c>).</summary>
    internal Dictionary<string, TypeSymbol> ObjectTypes { get; } = new(StringComparer.Ordinal);

    /// <summary>Those of them not yet a member of the type that first used one (made while an overload was only tried).</summary>
    internal HashSet<TypeSymbol> UnplacedObjectTypes { get; } = [];

    // Set only on an image-only library catalog. Source compilations retain their ordinary lookup.
    internal Func<string, string, int, TypeSymbol?>? RuntimeTypeLookup { get; set; }

    /// <summary>System.Attribute: what every attribute extends (null without the standard library).</summary>
    internal TypeSymbol? AttributeType
        => Modules.GetValueOrDefault(Builtins.SystemModule)?.Types.FirstOrDefault(t => t.Name == "Attribute");

    /// <summary>Creates a compilation with the language's own types already declared.</summary>
    public Compilation()
    {
        Types = new TypeSystem();
        _builtins = Builtins.Declare(Types, ModuleFor);
    }

    /// <summary>Creates a compilation of a script's own files over a library compiled already.</summary>
    /// <param name="library">The library: its modules, types and bodies are this compilation's too.</param>
    /// <remarks>
    /// Only the script's files are parsed, declared and bound here; every name the library declares is
    /// found in its modules, which this one starts with. What is the library's stays the library's: a
    /// body, an initialiser, a closure is looked up here first and there after. That is what lets every
    /// script share one copy of the library instead of carrying its own.
    /// </remarks>
    public Compilation(Compilation library)
    {
        ArgumentNullException.ThrowIfNull(library);
        _library = library;
        Types = library.Types;
        _builtins = library._builtins;
        foreach ((string name, ModuleSymbol module) in library._modules)
        {
            _modules[name] = module;
        }
    }

    /// <summary>Parses a file and adds it.</summary>
    /// <param name="file">The file.</param>
    public void AddSource(SourceFile file)
        => _files.Add(new ParsedFile(file, Parser.Parse(file, Diagnostics, Lint && !StandardLibrary.Owns(file))));

    /// <summary>Parses files and adds them, in the order given: several at once on every core (a file's parse needs
    /// nothing from another's), their diagnostics as one parse after another would have reported them.</summary>
    /// <param name="files">The files.</param>
    public void AddSources(IReadOnlyList<SourceFile> files)
    {
        if (files.Count < 4)
        {
            foreach (SourceFile file in files) AddSource(file);
            return;
        }

        var parsed = new ParsedFile[files.Count];
        var bags = new DiagnosticBag[files.Count];
        System.Threading.Tasks.Parallel.For(0, files.Count, i =>
        {
            bags[i] = Diagnostics.Fork();
            parsed[i] = new ParsedFile(files[i], Parser.Parse(files[i], bags[i], Lint && !StandardLibrary.Owns(files[i])));
        });
        for (int i = 0; i < files.Count; i++)
        {
            Diagnostics.Absorb(bags[i]);
            _files.Add(parsed[i]);
        }
    }

    /// <summary>Parses text as a file and adds it.</summary>
    /// <param name="name">What to call it.</param>
    /// <param name="text">Its contents.</param>
    public void AddSource(string name, string text) => AddSource(new SourceFile(name, text));

    /// <summary>Runs every declaration pass.</summary>
    /// <returns>Whether anything was reported as an error.</returns>
    public bool Declare()
    {
        foreach (ParsedFile file in _files)
        {
            DeclareTypes(file);
        }

        // Every type's parameters before any base list, because a base may name a generic declared
        // in another file — and `implements IMap<TKey, TValue>` cannot be resolved until IMap knows
        // how many arguments it takes.
        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles)
        {
            ResolveTypeParameters(type, file);
        }

        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles)
        {
            ResolveBaseTypes(type, file);
        }

        // The shapes first, each then the object type of its fields: a literal or a written `{ ... }` with the same fields
        // is that shape
        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.Where(t => t.Key.IsShape))
        {
            DeclareMembers(type, file);
            ObjectTypes.TryAdd(ObjectTypeKey(type.Members.OfType<FieldSymbol>().Select(f => (f.Name, f.IsOptional, f.Type))), type);
        }

        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.Where(t => !t.Key.IsShape))
        {
            DeclareMembers(type, file);
        }

        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.Where(t => t.Key.AggregateKind == AggregateKind.Struct))
        {
            CheckStructFields(type, file);
        }

        foreach (ParsedFile file in _files)
        {
            CheckImports(file);
        }

        return !Diagnostics.HasErrors;
    }

    /// <summary>Binds every method body, once every name is known.</summary>
    /// <returns>Whether anything was reported as an error.</returns>
    /// <remarks>
    /// Separate from <see cref="Declare"/> because a body may name anything the whole compilation
    /// declares, in any file and in any order — so not one of them can be looked at until all of the
    /// declarations are in. It is also what makes bodies the phase that could run in parallel: each
    /// one reads the symbol table and writes only its own tree.
    /// </remarks>
    public bool BindBodies()
    {
        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.ToList())
        {
            if (!type.IsBuiltIn)
            {
                CheckOverrides(type, file);
                CheckClass(type, file);
            }
        }

        CheckConstraints();

        // Fields with no type written first (`const Styles = StyleSheet.Create(...)`): their initializers bound once, in
        // the order written, so every body after sees their types
        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.ToList())
        {
            if (type.IsBuiltIn) continue;
            foreach (FieldSymbol field in type.Members.OfType<FieldSymbol>().Where(f => f.IsInferred).ToList())
            {
                InferNow(field);
            }
        }

        foreach ((TypeSymbol type, ParsedFile file) in _typeFiles.ToList())
        {
            if (type.IsBuiltIn)
            {
                continue;
            }

            // A copy, because binding a closure adds a generated type to the member list.
            foreach (MethodSymbol method in type.Members.OfType<MethodSymbol>().ToList())
            {
                if (method.Body is null)
                {
                    continue;
                }

                var binder = new Binder(this, file, type, method);
                _bodies[method] = binder.BindBody(method.Body);
            }

            BindInitializers(type, file, statics: false);
            BindInitializers(type, file, statics: true);
            BindAttributeFunctions(type, file);
            BindCreationFunction(type, file);
        }

        // The types the bodies named (`new Repo<string>()`)
        CheckConstraints();
        return !Diagnostics.HasErrors;
    }

    /// <summary>Records the body of one anonymous method's generated invoke.</summary>
    /// <param name="invoke">The generated method.</param>
    /// <param name="closure">What it came from.</param>
    /// <remarks>
    /// Registered rather than reached, because the generator has to know which captures map to which
    /// fields before it walks the body — a captured local is a field of the receiver there, not a
    /// slot in a frame that has gone.
    /// </remarks>
    public void AddClosure(MethodSymbol invoke, BoundAnonymousMethod closure)
    {
        ArgumentNullException.ThrowIfNull(closure);

        _closures[invoke] = closure;
        if (closure.Body is not null)
        {
            _bodies[invoke] = closure.Body;
        }
    }

    /// <summary>Records the state machine one iterator method becomes.</summary>
    /// <param name="method">The method that yielded.</param>
    /// <param name="info">Its machine.</param>
    public void AddIterator(MethodSymbol method, IteratorInfo info) => _iterators[method] = info;

    /// <summary>The state machine one method becomes, when it is an iterator.</summary>
    /// <param name="method">The method.</param>
    /// <returns>Its machine, or null when it does not yield.</returns>
    public IteratorInfo? IteratorFor(MethodSymbol method)
        => _iterators.GetValueOrDefault(method) ?? _library?.IteratorFor(method);

    /// <summary>Records the state machine one async function becomes.</summary>
    /// <param name="method">The async function.</param>
    /// <param name="info">Its machine.</param>
    public void AddAsync(MethodSymbol method, AsyncInfo info) => _asyncs[method] = info;

    /// <summary>The state machine one method becomes, when it is async.</summary>
    /// <param name="method">The method.</param>
    /// <returns>Its machine, or null when it is not async.</returns>
    public AsyncInfo? AsyncFor(MethodSymbol method)
        => _asyncs.GetValueOrDefault(method) ?? _library?.AsyncFor(method);

    /// <summary>Lets go of what only compiling needs, once the script's bytecode is made: the syntax
    /// trees, the bound bodies, and the symbols' ties to the syntax they came from.</summary>
    /// <remarks>
    /// The symbols stay — names, types, members, layouts are what a running script and its host ask
    /// about — and so does each file's text, which an error's line is read from. Everything else was
    /// most of what a compiled script held on to, for every file of the standard library.
    /// </remarks>
    public void Release()
    {
        // Made from a compiled file: nothing of source to let go of, and its classes are known already
        if (IsFromImage)
        {
            return;
        }

        // Kept: what to forget from the shared tables once the script is gone
        var own = new List<TypeSymbol>();
        foreach (TypeSymbol type in _typeFiles.Keys)
        {
            Collect(type, own);
        }

        OwnTypes = new Owned(own);
        foreach (TypeSymbol type in _typeFiles.Keys)
        {
            Release(type);
        }

        _bodies.Clear();
        _bodies.TrimExcess();
        ReleaseSyntaxState();
        _closures.Clear();
        _closures.TrimExcess();
        _iterators.Clear();
        _iterators.TrimExcess();
        _asyncs.Clear();
        _asyncs.TrimExcess();
    }

    /// <summary>Lets go of the syntax a library no longer needs, keeping its bound bodies: what a script
    /// built on it generates its bytecode from.</summary>
    public void ReleaseSyntax()
    {
        // Its aliases resolved first: a script naming one (`GestureResponderEvent`) means the type it names
        foreach (TypeSymbol type in _typeFiles.Keys.ToList())
        {
            if (type.Declaration is { AliasOf: { } aliased, TypeParameters.Count: 0 }) AliasTarget(type, aliased);
        }

        foreach (TypeSymbol type in _typeFiles.Keys)
        {
            Release(type);
        }

        ReleaseSyntaxState();
    }

    /// <summary>The anonymous method one generated invoke came from.</summary>
    /// <param name="invoke">The generated method.</param>
    /// <returns>The closure, or null when the method is an ordinary one.</returns>
    public BoundAnonymousMethod? ClosureFor(MethodSymbol invoke)
        => _closures.GetValueOrDefault(invoke) ?? _library?.ClosureFor(invoke);

    /// <summary>The method that runs a type's field initialisers.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The generated method, or null when it declares no initialised field.</returns>
    /// <remarks>
    /// A generated method rather than something the generator open-codes, because it has to run for
    /// every base in the chain and running it is an ordinary call — which is also what makes the
    /// order right: base first, then derived, then the constructor, so a constructor sees the
    /// declared values and can overwrite them.
    /// </remarks>
    public MethodSymbol? FieldInitializerFor(TypeSymbol type)
        => _fieldInitializers.GetValueOrDefault(type) ?? _library?.FieldInitializerFor(type);

    /// <summary>The method that runs a type's static field initialisers.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The generated method, or null.</returns>
    public MethodSymbol? StaticInitializerFor(TypeSymbol type)
        => _staticInitializers.GetValueOrDefault(type) ?? _library?.StaticInitializerFor(type);

    /// <summary>What a library's alias names, once its syntax is gone (null: not one of its aliases).</summary>
    public ASLType? KnownAlias(TypeSymbol alias)
        => _aliases.GetValueOrDefault(alias) ?? _library?.KnownAlias(alias);

    /// <summary>
    /// The type an alias names (<c>type Direction = "row" | "column";</c>), resolved where it was written, once. A type
    /// that names itself is reported and is the error type.
    /// </summary>
    public ASLType AliasTarget(TypeSymbol alias, TypeSyntax aliased)
    {
        if (_aliases.TryGetValue(alias, out ASLType? known))
        {
            if (known is not null) return known;
            Diagnostics.Error(DiagId.UnresolvedName, alias.Span, $"'{alias.Name}' names itself", alias.File);
            return Types.Error;
        }

        _aliases[alias] = null;
        ASLType target = _typeFiles.TryGetValue(alias, out ParsedFile file)
            ? new TypeScope(this, file, alias.Container as TypeSymbol).ResolveType(aliased)
            : Types.Error;
        _aliases[alias] = target;
        return target;
    }

    /// <summary>The bound tree of one method, once <see cref="BindBodies"/> has run.</summary>
    /// <param name="method">The method.</param>
    /// <returns>Its body, or null when it has none.</returns>
    public BoundBlock? BodyOf(MethodSymbol method) => _bodies.GetValueOrDefault(method) ?? _library?.BodyOf(method);

    /// <summary>Finds a module a file may name.</summary>
    /// <param name="name">The module's simple name.</param>
    /// <param name="file">The file naming it.</param>
    /// <returns>The module, or null.</returns>
    /// <remarks>
    /// A simple name reaches a module only when the file's own module or one of its imports leads
    /// there, or when a module of exactly that name exists. Otherwise <c>System.Text</c> written in a
    /// file that imported nothing would resolve, and the import list would be decorative.
    /// </remarks>
    public ModuleSymbol? FindModuleNamed(string name, ParsedFile file)
    {
        if (_modules.TryGetValue(name, out ModuleSymbol? direct))
        {
            return direct;
        }

        // A prefix of the file's own module or of something it imported: `module System.Text` makes
        // `System` name the module the file is nested in.
        foreach (string candidate in Reachable(file))
        {
            int dot = candidate.IndexOf('.', StringComparison.Ordinal);
            string head = dot < 0 ? candidate : candidate[..dot];
            if (string.Equals(head, name, StringComparison.Ordinal)
                && _modules.TryGetValue(head, out ModuleSymbol? found))
            {
                return found;
            }
        }

        return null;
    }

    /// <summary>The static members a file's imports made reachable without qualification.</summary>
    /// <param name="file">The file.</param>
    /// <param name="name">The member's name.</param>
    /// <returns>The members, or empty.</returns>
    /// <remarks>
    /// <c>import { Limit, Version } from Lib.Box;</c> names two members of a type, not two types, and
    /// this is what makes both readable bare. Only a static member: an instance one has no receiver
    /// here, so importing it could never produce something to read.
    /// </remarks>
    public IReadOnlyList<Symbol> ImportedMembers(ParsedFile file, string name)
    {
        var found = new List<Symbol>();

        // What the module declared outside any class, in this file or another of it: called by its bare
        // name (the binder checks who may)
        if (_modules.TryGetValue(string.Join('.', file.Unit.ModuleName), out ModuleSymbol? own))
        {
            // This file's own first, so its helpers win over a sibling's of the same name
            if (own.Find(LooseTypeName(file)) is { } mine)
            {
                found.AddRange(mine.Members.Where(m => m.IsStatic && m is not MethodSymbol { IsScriptBody: true }
                    && string.Equals(m.Name, name, StringComparison.Ordinal)));
            }

            if (found.Count == 0)
            {
                foreach (TypeSymbol holder in own.Types.Where(IsLooseHolder))
                {
                    found.AddRange(holder.Members.Where(m =>
                        m.IsStatic && m is not MethodSymbol { IsScriptBody: true } && string.Equals(m.Name, name, StringComparison.Ordinal)));
                }
            }
        }

        foreach (ImportSyntax import in file.Unit.Imports)
        {
            if (import.Names.Count == 0
                || !import.Names.Any(n => string.Equals(n, name, StringComparison.Ordinal)))
            {
                continue;
            }

            // `import { View } from React.Native` names a module's own function
            if (_modules.TryGetValue(string.Join('.', import.Parts), out ModuleSymbol? from))
            {
                foreach (TypeSymbol holder in from.Types.Where(IsLooseHolder))
                {
                    found.AddRange(holder.Members.Where(m =>
                        m.IsStatic && (m.Modifiers & (Modifier.Public | Modifier.Internal)) != 0
                        && string.Equals(m.Name, name, StringComparison.Ordinal)));
                }
            }

            // `import { Limit } from Lib.Box` names Box's member; the module is everything but the
            // last segment.
            string module = string.Join('.', import.Parts.Take(import.Parts.Count - 1));
            string type = import.Parts[^1];

            if (_modules.TryGetValue(module, out ModuleSymbol? owner)
                && owner.Find(type) is { } definition)
            {
                found.AddRange(definition.Members.Where(m =>
                    m.IsStatic && string.Equals(m.Name, name, StringComparison.Ordinal)));
            }
        }

        return found;
    }

    /// <summary>Finds a type by its qualified or simple name.</summary>
    /// <param name="name">The name to look for.</param>
    /// <param name="arity">How many type arguments it was written with, or -1 for any: <c>Func&lt;int&gt;</c>
    /// and <c>Func&lt;int, int&gt;</c> are two types of one name.</param>
    /// <returns>The type, or null.</returns>
    public TypeSymbol? FindType(string name, int arity = -1)
    {
        foreach (ModuleSymbol module in _modules.Values)
        {
            if (FindTypeIn(module.Name, name, arity) is { } type)
            {
                return type;
            }
        }

        int lastDot = name.LastIndexOf('.');
        if (lastDot < 0)
        {
            return null;
        }

        return FindTypeIn(name[..lastDot], name[(lastDot + 1)..], arity);
    }

    /// <summary>Whether a type is one of these holders rather than something somebody wrote.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it holds a file's loose members.</returns>
    public static bool IsLooseHolder(TypeSymbol type)
        => type is not null && type.Name.StartsWith("$file$", StringComparison.Ordinal);

    /// <summary>Takes what a compiled file defines: its modules (each replacing the library's of its name), the
    /// order its static initialisers run in, and the classes it declared (what is forgotten once it is gone).</summary>
    internal void AdoptImage(IEnumerable<ModuleSymbol> modules, IReadOnlyList<MethodSymbol> staticInitializers, IEnumerable<TypeSymbol> own)
    {
        foreach (ModuleSymbol module in modules)
        {
            _modules[module.Name] = module;
        }

        _imageStaticInitializers = staticInitializers;
        OwnTypes = new Owned(own);
    }

    internal TypeSymbol? FindTypeIn(string module, string name, int arity)
    {
        if (!_modules.TryGetValue(module, out ModuleSymbol? owner)) return null;
        Compilation? catalog = this;
        while (catalog is not null && catalog.RuntimeTypeLookup is null) catalog = catalog._library;
        if (catalog?.RuntimeTypeLookup is not { } lookup) return owner.Find(name, arity);
        lock (catalog)
        {
            // Find falls back to another arity. Expand the requested library overload before
            // accepting that fallback, including the non-generic preference for an omitted arity.
            TypeSymbol? inherited = lookup(module, name, arity);
            TypeSymbol? found = owner.Find(name, arity);
            int preferred = arity < 0 ? 0 : arity;
            if (found?.OwnArity == preferred) return found;
            if (inherited?.OwnArity == preferred) return inherited;
            return found ?? inherited;
        }
    }

    /// <summary>A field with no type written given its type now, if it has not been: what lets one module's
    /// <c>const Styles = { color: TextDim }</c> name another file's <c>const TextDim = "#9a9a9a";</c> in any order.</summary>
    /// <returns>False when it is being worked out now: it was read in its own initializer.</returns>
    internal bool InferNow(FieldSymbol field)
    {
        if (_inferred.TryGetValue(field, out bool done))
        {
            return done;
        }

        if (!field.IsInferred || field.Container is not TypeSymbol type || !_typeFiles.TryGetValue(type, out ParsedFile file))
        {
            return true;
        }

        // Read while its initializer is bound, it is the error type: no use of it goes on as a value of no type
        _inferred[field] = false;
        field.Type = Types.Error;
        new Binder(this, file, type, null).InferField(field);
        _inferred[field] = true;
        return true;
    }

    /// <summary>The object type with these fields (one for each set of fields, in any order), made the first time it is
    /// needed; a new one belongs to nothing till a binder places it.</summary>
    internal TypeSymbol ObjectType(IReadOnlyList<(string Name, bool Optional, ASLType Type)> fields, TypeSymbol? container, SourceFile? file)
    {
        string key = ObjectTypeKey(fields);
        if (ObjectTypes.TryGetValue(key, out TypeSymbol? shape))
        {
            return shape;
        }

        string name = fields.Count == 0 ? "{}" : "{ " + string.Join(", ", fields.Select(f => f.Name + (f.Optional ? "?" : "") + ": " + f.Type)) + " }";
        shape = new TypeSymbol(name, AggregateKind.Class) { Container = container, Modifiers = Modifier.Public, IsShape = true, File = file };
        foreach ((string field, bool optional, ASLType type) in fields)
        {
            // An optional one may be not there: a value type made nullable, as a declared shape's is (DeclareFields)
            ASLType held = optional && !type.IsError ? Types.Nullable(type) : type;
            shape.Members.Add(new FieldSymbol(field, held) { Container = shape, Modifiers = Modifier.Public, IsOptional = optional, File = file });
        }

        ObjectTypes[key] = shape;
        UnplacedObjectTypes.Add(shape);
        return shape;
    }

    /// <summary>
    /// Every <c>override</c> replaces something: a method of the same name and parameter count that a base
    /// class has as <c>virtual</c>, <c>abstract</c> or <c>override</c>.
    /// </summary>
    /// <remarks>
    /// Without this an <c>override</c> of a plain method compiled, and a call through the base ran the base's
    /// body: the override was never reached, and nothing said so.
    /// </remarks>
    /// <summary>A generic type named with arguments (<c>Repo&lt;Mob&gt;</c>): checked against its constraints later.</summary>
    internal void NoteConstrained(TypeSymbol type, IReadOnlyList<ASLType> arguments, Span span, SourceFile? file)
    {
        if (type.TypeParameters.Count > 0)
        {
            _constrained.Add((type, arguments, span, file));
        }
    }

    // The library keeps its bound bodies for later generic instantiations, not the syntax that
    // produced them. Closure bodies and inferred field values otherwise keep a second tree alive.
    private void ReleaseSyntaxState()
    {
        foreach (BoundAnonymousMethod closure in _closures.Values)
        {
            if (closure.Body is not null) closure.Syntax = null;
        }

        _files.Clear();
        _files.TrimExcess();
        _typeFiles.Clear();
        _typeFiles.TrimExcess();
        _headersResolved.Clear();
        _headersResolved.TrimExcess();
        _membersDeclared.Clear();
        _membersDeclared.TrimExcess();
        _including.Clear();
        _including.TrimExcess();
        _inferred.Clear();
        _inferred.TrimExcess();
        _constrained.Clear();
        _constrained.TrimExcess();
    }

    private static string ObjectTypeKey(IEnumerable<(string Name, bool Optional, ASLType Type)> fields)
        => string.Join(",", fields.OrderBy(f => f.Name, StringComparer.Ordinal).Select(f => f.Name + (f.Optional ? "?" : "") + ":" + f.Type));

    // Every import a file writes, whether or not anything uses it: from a module or a type there is, each
    // name one it has (a type, or a function or field of its own; a class's statics), none private to another module,
    // and no name from two places
    private void CheckImports(ParsedFile file)
    {
        string own = string.Join('.', file.Unit.ModuleName);
        var named = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (ImportSyntax import in file.Unit.Imports)
        {
            if (import.Parts.Count == 0)
            {
                continue;
            }

            string path = string.Join('.', import.Parts);
            _modules.TryGetValue(path, out ModuleSymbol? module);
            ModuleSymbol? outer = null;
            TypeSymbol? holder = module is null && import.Parts.Count > 1
                && _modules.TryGetValue(string.Join('.', import.Parts.Take(import.Parts.Count - 1)), out outer)
                ? outer.Find(import.Parts[^1])
                : null;
            if (module is null && holder is null)
            {
                Diagnostics.Error(DiagId.UnknownModule, import.Span, $"'{path}' is not a module, nor a type in one", file.File);
                continue;
            }

            foreach (string name in import.Names)
            {
                // From a class: its statics, and the types of the module it is in (`import { Ref, useRef } from
                // React.Hooks` takes Ref from React, as a name resolves)
                IReadOnlyList<Symbol> found = module is not null
                    ? [.. (module.Find(name) is { } type ? [type] : Array.Empty<Symbol>()),
                        .. module.Types.Where(IsLooseHolder).SelectMany(h => h.Members.Where(m => m.IsStatic && string.Equals(m.Name, name, StringComparison.Ordinal)))]
                    : [.. holder!.Members.Where(m => m.IsStatic && string.Equals(m.Name, name, StringComparison.Ordinal)),
                        .. (outer?.Find(name) is { } sibling ? [sibling] : Array.Empty<Symbol>())];
                if (found.Count == 0)
                {
                    Diagnostics.Error(DiagId.UnknownName, import.NamesSpan, $"'{name}' is not in {path}", file.File);
                    continue;
                }

                // A module's own function or field with no modifier is the module's files' alone
                if (module is not null && !string.Equals(own, path, StringComparison.Ordinal)
                    && found.All(s => s is not TypeSymbol && (s.Modifiers & (Modifier.Public | Modifier.Internal)) == 0))
                {
                    Diagnostics.Error(DiagId.Inaccessible, import.NamesSpan, $"'{name}' is private to {path}: only its own files see it", file.File);
                    continue;
                }

                if (named.TryGetValue(name, out string? first) && !string.Equals(first, path, StringComparison.Ordinal))
                {
                    Diagnostics.Error(DiagId.DuplicateDeclaration, import.NamesSpan, $"'{name}' is imported from both {first} and {path}", file.File);
                    continue;
                }

                named[name] = path;
            }
        }
    }

    private static void Collect(TypeSymbol type, List<TypeSymbol> into)
    {
        into.Add(type);
        foreach (TypeSymbol nested in type.Members.OfType<TypeSymbol>())
        {
            if (!ReferenceEquals(nested, type) && nested.InstantiatedFrom is null)
            {
                Collect(nested, into);
            }
        }
    }

    private static void Release(TypeSymbol type)
    {
        type.Declaration = null;
        type.Syntax = null;
        foreach (Symbol member in type.Members)
        {
            switch (member)
            {
                case MethodSymbol method:
                    method.Body = null;
                    break;
                case FieldSymbol field:
                    field.Initializer = null;
                    field.InferredInitializer = null;
                    break;
                case TypeSymbol nested when !ReferenceEquals(nested, type):
                    Release(nested);
                    break;
            }
        }
    }

    private void BindInitializers(TypeSymbol type, ParsedFile file, bool statics)
    {
        var binder = new Binder(this, file, type, null);
        BoundBlock body = binder.BindFieldInitializers(statics);
        if (body.Statements.Count == 0)
        {
            return;
        }

        var method = new MethodSymbol(SymbolKind.Method, statics ? "$staticinit" : "$init")
        {
            Container = type,
            Span = type.Span,
            File = file.File,
            Modifiers = Modifier.Internal | (statics ? Modifier.Static : Modifier.None),
            ReturnType = Types.Void,
        };

        type.Members.Add(method);
        _bodies[method] = body;
        (statics ? _staticInitializers : _fieldInitializers)[type] = method;
    }

    // What each declaration's attributes make, as a function reflection calls: `$attributes` for the type, `$attributes$hp`
    // for its member `hp` (a property's two accessors, and overloads, one function: the first written)
    private void BindAttributeFunctions(TypeSymbol type, ParsedFile file)
    {
        // Each declaration's attributes, and the function they are read through: the type's, a member's, a method's
        // parameter's (`$attributes$heal$0`); none for an enum member's, which are checked and read by nothing
        var declarations = new List<(string? Name, IReadOnlyList<AttributeSyntax> Attributes)>();
        if (type.Attributes.Count > 0)
        {
            declarations.Add((AttributesFunction, type.Attributes));
        }

        foreach (Symbol member in type.Members.ToList())
        {
            if (member is FieldSymbol or MethodSymbol && member.Attributes.Count > 0)
            {
                declarations.Add((AttributesFunction + "$" + member.Name, member.Attributes));
            }

            if (member is EnumMemberSymbol && member.Attributes.Count > 0)
            {
                declarations.Add((null, member.Attributes));
            }

            if (member is MethodSymbol method)
            {
                foreach (ParameterSymbol parameter in method.Parameters.Where(p => p.Attributes.Count > 0))
                {
                    declarations.Add(($"{AttributesFunction}${method.Name}${parameter.Ordinal}", parameter.Attributes));
                }
            }
        }

        // An overload's are checked as the first's are, and read through the first's function
        var made = new HashSet<string>(StringComparer.Ordinal);
        foreach ((string? name, IReadOnlyList<AttributeSyntax> attributes) in declarations)
        {
            MethodSymbol function = AttributeFunction(type, file, name ?? AttributesFunction, attributes);
            if (new Binder(this, file, type, function).BindAttributes(attributes) is { } body && name is not null && made.Add(name))
            {
                type.Members.Add(function);
                _bodies[function] = body;
            }
        }
    }

    /// <summary>Checks the attributes written on a parameter of a function made in a body (<c>(@Tag x) =&gt; ...</c>),
    /// which nothing reads.</summary>
    /// <param name="type">The type the body is in.</param>
    /// <param name="file">The file.</param>
    /// <param name="attributes">The attributes, as written.</param>
    internal void CheckAttributes(TypeSymbol? type, ParsedFile file, IReadOnlyList<AttributeSyntax> attributes)
    {
        if (attributes.Count > 0)
        {
            new Binder(this, file, type, AttributeFunction(type, file, AttributesFunction, attributes)).BindAttributes(attributes);
        }
    }

    // The static function a declaration's attributes are made in: `return [new Tag(...), ...];`
    private MethodSymbol AttributeFunction(TypeSymbol? type, ParsedFile file, string name, IReadOnlyList<AttributeSyntax> attributes) => new(SymbolKind.Method, name)
    {
        Container = type,
        Span = attributes[0].Span,
        File = file.File,
        Modifiers = Modifier.Internal | Modifier.Static,
        ReturnType = Types.Array(AttributeType is { } attribute ? Types.Aggregate(attribute, []) : Types.Any),
    };

    // A program's class as reflection makes it (Types.createInstance): its `$create(arguments)`, generated only when
    // the program asks for one. Not the library's own classes, nor one that cannot be made: abstract, static, generic.
    private void BindCreationFunction(TypeSymbol type, ParsedFile file)
    {
        if (Library is null || type.AggregateKind != AggregateKind.Class || type.TypeParameters.Count > 0
            || (type.Modifiers & (Modifier.Abstract | Modifier.Static)) != 0 || type.Name.Contains('$') || type.Name.Contains('<'))
        {
            return;
        }

        var function = new MethodSymbol(SymbolKind.Method, Binder.CreateFunction)
        {
            Container = type,
            Span = type.Span,
            File = file.File,
            Modifiers = Modifier.Internal | Modifier.Static,
            ReturnType = Types.Any,
        };
        function.Parameters = [new ParameterSymbol(Binder.CreateArguments, Types.Array(Types.Any), 0) { Container = function }];

        // What it could not make is left out quietly: it is no code of the program's
        int reported = Diagnostics.Count;
        if (new Binder(this, file, type, function).BindCreation(type) is { } body && Diagnostics.Count == reported)
        {
            type.Members.Add(function);
            _bodies[function] = body;
        }

        Diagnostics.TruncateTo(reported);
    }

    /// <summary>
    /// Every type argument meets what its parameter asks: <c>Repo&lt;string&gt;</c> of a
    /// <c>class Repo&lt;T extends Entity&gt;</c> is an error where it is written.
    /// </summary>
    private void CheckConstraints()
    {
        var conversions = new Conversions(Types);
        foreach ((TypeSymbol type, IReadOnlyList<ASLType> arguments, Span span, SourceFile? file) in _constrained)
        {
            for (int i = 0; i < type.TypeParameters.Count && i < arguments.Count; i++)
            {
                TypeParameterSymbol parameter = type.TypeParameters[i];
                ASLType argument = arguments[i];

                // An argument that is itself a type parameter answers to its own constraints, checked where it is given
                if (argument.IsError || argument.Kind == TypeKind.TypeParameter)
                {
                    continue;
                }

                var wanted = new List<ASLType>();
                if (parameter.BaseConstraint is { } baseType) wanted.Add(baseType);
                wanted.AddRange(parameter.InterfaceConstraints);
                foreach (ASLType constraint in wanted)
                {
                    ASLType needed = Types.Substitute(constraint, arguments);
                    if (!needed.IsError && !conversions.HasImplicit(argument, needed))
                    {
                        Diagnostics.Error(
                            DiagId.ConstraintNotMet,
                            span,
                            $"'{argument}' is not a '{needed}', which '{type.Name}' asks of '{parameter.Name}'",
                            file);
                    }
                }
            }
        }

        _constrained.Clear();
    }

    /// <summary>
    /// What a class promises: a struct extends nothing, nothing extends a <c>final</c> class, and a class that is not
    /// <c>abstract</c> has a body for every abstract method it inherits and every member its interfaces declare.
    /// </summary>
    // A member's access as it is written ("public" when none is)
    private static string Access(Symbol member)
        => (member.Modifiers & Modifier.Private) != 0 ? "private"
            : (member.Modifiers & Modifier.Protected) != 0 ? "protected"
            : (member.Modifiers & Modifier.Internal) != 0 ? "internal"
            : "public";

    private void CheckClass(TypeSymbol type, ParsedFile file)
    {
        // What it extends is a class; what it implements, interfaces
        if (type.AggregateKind == AggregateKind.Class && type.BaseSymbol is { IsBuiltIn: false, AggregateKind: not AggregateKind.Class } notClass)
        {
            Diagnostics.Error(DiagId.BaseNotClass, type.Span, $"'{type.Name}' extends '{notClass.Name}', which is not a class", file.File)
                .Add(new Note(default, notClass.AggregateKind == AggregateKind.Interface
                    ? $"an interface is implemented: 'implements {notClass.Name}'"
                    : "a class extends a class"));
        }

        if (type.AggregateKind is AggregateKind.Class or AggregateKind.Struct)
        {
            foreach (ASLType face in type.Interfaces)
            {
                if (face is AggregateType { Definition: { AggregateKind: not AggregateKind.Interface } other })
                {
                    Diagnostics.Error(DiagId.NotAnInterface, type.Span, $"'{type.Name}' implements '{other.Name}', which is not an interface", file.File)
                        .Add(new Note(default, other.AggregateKind == AggregateKind.Class ? $"a class is extended: 'extends {other.Name}'" : "only an interface is implemented"));
                }
            }
        }

        foreach (MethodSymbol method in type.Members.OfType<MethodSymbol>())
        {
            if (type.AggregateKind == AggregateKind.Interface && method.IsStatic)
            {
                Diagnostics.Error(DiagId.StaticOnInterface, method.Span, $"'{method.Name}' is static, and an interface's members are its objects'", file.File)
                    .Add(new Note(default, "put it on a class, or leave 'static' out"));
            }

            if (type.AggregateKind == AggregateKind.Interface && method.Body is not null)
            {
                Diagnostics.Error(DiagId.BodyInInterface, method.Span, $"'{method.Name}' has a body, and an interface only names what its classes write", file.File)
                    .Add(new Note(default, $"end it with ';' ('function {method.Name}(...);') and write the body in each class that implements '{type.Name}', or make '{type.Name}' an abstract class"));
            }

            if ((method.Modifiers & Modifier.Private) != 0 && (method.Modifiers & (Modifier.Virtual | Modifier.Abstract)) != 0)
            {
                Diagnostics.Error(DiagId.PrivateVirtual, method.Span, $"'{method.Name}' is private, so nothing outside '{type.Name}' could replace it", file.File)
                    .Add(new Note(default, "make it protected (or public), or leave 'virtual' and 'abstract' out"));
            }

            // A method of a class or struct is written with its body, unless it is abstract or the host's
            if (type.AggregateKind is AggregateKind.Class or AggregateKind.Struct && method.Kind == SymbolKind.Method
                && !method.IsPropertyGet && !method.IsPropertySet && method.Body is null && method.Intrinsic == Intrinsic.None
                && (method.Modifiers & (Modifier.Abstract | Modifier.Extern)) == 0 && !method.Name.StartsWith('$') && !type.IsShape)
            {
                Diagnostics.Error(DiagId.MissingBody, method.Span, $"'{method.Name}' has no body", file.File)
                    .Add(new Note(default, "give it one, or make it 'abstract' (in an abstract class) or 'extern' (the host's)"));
            }
        }

        if (type.AggregateKind == AggregateKind.Struct && type.BaseSymbol is { IsBuiltIn: false } structBase)
        {
            Diagnostics.Error(DiagId.StructHasBase, type.Span, $"a struct cannot extend anything, and '{type.Name}' extends '{structBase.Name}'", file.File)
                .Add(new Note(default, "a struct is a value of its own; make it a class to extend one, or implement an interface"));
        }

        if (type.BaseSymbol is { IsBuiltIn: false } parent && (parent.Modifiers & Modifier.Final) != 0)
        {
            Diagnostics.Error(DiagId.ExtendsFinal, type.Span, $"'{type.Name}' extends '{parent.Name}', which is final", file.File)
                .Add(new Note(default, $"a final class is not extended; take 'final' off '{parent.Name}', or hold one instead of extending it"));
        }

        if (type.AggregateKind != AggregateKind.Class || (type.Modifiers & Modifier.Abstract) != 0)
        {
            return;
        }

        var chain = new List<TypeSymbol>();
        for (TypeSymbol? at = type; at is not null && !at.IsBuiltIn; at = at.BaseSymbol)
        {
            chain.Add(at);
        }

        // Somewhere in the class or above it, a body for this name and parameter count
        bool HasBody(MethodSymbol wanted) => chain.Any(level => level.Members.OfType<MethodSymbol>().Any(m =>
            m.Name == wanted.Name && m.Parameters.Count == wanted.Parameters.Count
            && (m.Modifiers & (Modifier.Abstract | Modifier.Extern)) != (Modifier.Abstract)
            && (m.Modifiers & Modifier.Abstract) == 0));

        // Its own abstract methods: a class that can be made cannot leave one without a body
        foreach (MethodSymbol method in type.Members.OfType<MethodSymbol>().Where(m => (m.Modifiers & Modifier.Abstract) != 0))
        {
            Diagnostics.Error(DiagId.AbstractInConcrete, method.Span, $"'{method.Name}' is abstract, and '{type.Name}' is not", file.File)
                .Add(new Note(default, $"make '{type.Name}' abstract, or give '{method.Name}' a body"));
        }

        foreach (TypeSymbol level in chain.Skip(1))
        {
            foreach (MethodSymbol method in level.Members.OfType<MethodSymbol>().Where(m => (m.Modifiers & Modifier.Abstract) != 0))
            {
                if (!HasBody(method))
                {
                    Diagnostics.Error(DiagId.AbstractInConcrete, type.Span, $"'{type.Name}' does not write '{level.Name}.{method.Name}', which is abstract", file.File)
                        .Add(new Note(default, $"add 'public override function {method.Name}(...)' to '{type.Name}', or make '{type.Name}' abstract"));
                }
            }
        }

        // Every interface it or a base names, and the interfaces those extend
        var interfaces = new List<TypeSymbol>();
        var pending = new Stack<ASLType>(chain.SelectMany(level => level.Interfaces));
        while (pending.Count > 0)
        {
            if (pending.Pop() is AggregateType { Definition: { AggregateKind: AggregateKind.Interface } face } && !interfaces.Contains(face))
            {
                interfaces.Add(face);
                foreach (ASLType inherited in face.Interfaces)
                {
                    pending.Push(inherited);
                }
            }
        }

        foreach (TypeSymbol face in interfaces)
        {
            foreach (MethodSymbol member in face.Members.OfType<MethodSymbol>().Where(m => !m.IsStatic))
            {
                if (!HasBody(member))
                {
                    string what = member.IsPropertyGet || member.IsPropertySet ? $"the property '{member.Name}'" : $"'{member.Name}'";
                    Diagnostics.Error(DiagId.NotImplemented, type.Span, $"'{type.Name}' implements '{face.Name}' and does not write {what}", file.File)
                        .Add(new Note(default, $"add {what} to '{type.Name}', as '{face.Name}' declares it"));
                }
            }
        }
    }

    private void CheckOverrides(TypeSymbol type, ParsedFile file)
    {
        const Modifier Replaceable = Modifier.Virtual | Modifier.Abstract | Modifier.Override;
        foreach (MethodSymbol method in type.Members.OfType<MethodSymbol>())
        {
            if ((method.Modifiers & Modifier.Override) == 0)
            {
                continue;
            }

            MethodSymbol? plain = null;
            bool replaces = false;

            // Up the chain, ending at the root every class has (toString, equals, getHashCode...)
            var chain = new List<TypeSymbol>();
            for (TypeSymbol? at = type.BaseSymbol; at is not null; at = at.BaseSymbol)
            {
                chain.Add(at);
            }

            if (_builtins.TryGetValue(Builtins.RootName, out TypeSymbol? root) && !chain.Contains(root))
            {
                chain.Add(root);
            }

            foreach (TypeSymbol at in chain)
            {
                if (replaces)
                {
                    break;
                }

                foreach (MethodSymbol other in at.Members.OfType<MethodSymbol>())
                {
                    if (other.Name != method.Name || other.Parameters.Count != method.Parameters.Count)
                    {
                        continue;
                    }

                    if ((other.Modifiers & Replaceable) != 0)
                    {
                        // Reached as the one it replaces is, so it is as open as that one
                        const Modifier access = Modifier.Public | Modifier.Private | Modifier.Protected | Modifier.Internal;
                        if ((method.Modifiers & access) != (other.Modifiers & access))
                        {
                            Diagnostics.Error(DiagId.OverrideAccess, method.Span,
                                $"'{method.Name}' is {Access(method)}, and '{at.Name}.{other.Name}', which it overrides, is {Access(other)}", file.File)
                                .Add(new Note(default, $"make it {Access(other)}"));
                        }

                        replaces = true;
                        break;
                    }

                    plain ??= other;
                }
            }

            if (replaces)
            {
                continue;
            }

            List<Note> notes = Diagnostics.Error(
                DiagId.NothingToOverride,
                method.Span,
                plain is not null
                    ? $"'{method.Name}' overrides '{plain.Container?.Name}.{plain.Name}', which is not virtual: calls through '{plain.Container?.Name}' would never reach it"
                    : $"'{method.Name}' overrides nothing: no base class of '{type.Name}' has a '{method.Name}' to replace",
                file.File);
            notes.Add(new Note(default, plain is not null
                ? $"mark '{plain.Container?.Name}.{plain.Name}' virtual, or leave 'override' out"
                : "leave 'override' out"));
        }
    }

    private static IEnumerable<string> Reachable(ParsedFile file)
    {
        yield return string.Join('.', file.Unit.ModuleName);
        foreach (ImportSyntax import in file.Unit.Imports)
        {
            yield return string.Join('.', import.Parts);
        }
    }

    private ModuleSymbol ModuleFor(string name)
    {
        if (!_modules.TryGetValue(name, out ModuleSymbol? module))
        {
            module = new ModuleSymbol(name);
            _modules[name] = module;

            // Its parents too, so `Lib.Words.Shout(...)` walks from `Lib`
            int dot = name.LastIndexOf('.');
            if (dot > 0)
            {
                ModuleFor(name[..dot]);
            }
        }

        return module;
    }

    // A module this compilation's files declare into: its own copy of a library module (holding the
    // library's types too), so declaring never changes the library every other script shares
    private ModuleSymbol OwnModuleFor(IReadOnlyList<string> parts)
    {
        string name = string.Join('.', parts);
        ModuleSymbol module = ModuleFor(name);
        if (_library is not null && _library._modules.TryGetValue(name, out ModuleSymbol? shared) && ReferenceEquals(module, shared))
        {
            module = new ModuleSymbol(name);
            foreach (TypeSymbol type in shared.Types)
            {
                module.Declare(type);
            }

            _modules[name] = module;
        }

        return module;
    }

    /// <summary>
    /// Creates a symbol for every type, so that nothing later has to care about declaration order.
    /// </summary>
    private void DeclareTypes(ParsedFile file)
    {
        ModuleSymbol module = OwnModuleFor(file.Unit.ModuleName);

        foreach (MemberDeclaration declaration in file.Unit.Types)
        {
            DeclareType(declaration, module, file);
        }

        DeclareLooseMembers(module, file);
    }

    /// <summary>Gathers what a file declared straight in its module into a type of its own.</summary>
    /// <param name="module">The module.</param>
    /// <param name="file">The file.</param>
    /// <remarks>
    /// <para>
    /// <b>So a module of functions is a module of functions.</b> A file that says
    /// <c>public static Widget Toolbar(...)</c> with no class around it used to parse and then vanish:
    /// everything downstream works from a type, and a loose member belongs to none. Wrapping them in one
    /// keeps every later pass exactly as it was — members, binding, generation — and costs the author
    /// nothing, which is the whole point of writing a page as a set of functions.
    /// </para>
    /// <para>
    /// <b>One per file, not one per module.</b> Binding a member needs the file's imports, and two
    /// files of the same module import different things — a shared holder would resolve one file's names
    /// in the other's scope. The name cannot be written by hand, so nothing collides with it and nobody
    /// has to know it is there.
    /// </para>
    /// </remarks>
    private void DeclareLooseMembers(ModuleSymbol module, ParsedFile file)
    {
        var loose = file.Unit.Types
            .Where(d => d is not (TypeDeclaration or EnumDeclaration or DelegateDeclaration))
            .ToList();

        if (loose.Count == 0)
        {
            return;
        }

        // A function or field outside any class belongs to its module and to nothing that has instances:
        // static, with a body of its own. Who sees it: `private` (the default) its module, every file of
        // it; `internal` its module's family (all of System, for the library); `public` anyone who
        // imports it (`import { View } from React.Native;`) or names it (`React.Native.View`)
        const Modifier Seen = Modifier.Public | Modifier.Private | Modifier.Internal;
        const Modifier Allowed = Modifier.Async | Modifier.Const | Seen;
        foreach (MemberDeclaration member in loose)
        {
            // A module's `const` field: set once by its initializer, read-only after (final)
            Modifier allowed = member is FieldDeclaration ? Allowed | Modifier.Final : Allowed;
            if ((member.Modifiers & ~allowed) != 0)
            {
                Diagnostics.Error(
                    DiagId.ModifierOutsideClass,
                    member.Span,
                    $"'{(member.Modifiers & ~allowed).ToString().ToLowerInvariant().Replace(",", "", StringComparison.Ordinal)}' "
                        + "does not apply outside a class",
                    file.File)
                    .Add(new Note(
                        default,
                        "a function outside a class belongs to its module: it is static and has a body; "
                        + "'public', 'private' or 'internal' say who sees it"));
            }

            Modifier seen = member.Modifiers & Seen;
            member.Modifiers = (member.Modifiers & allowed & ~Seen) | Modifier.Static
                | (seen == Modifier.None ? Modifier.Private : seen);
        }

        var holder = new TypeDeclaration
        {
            Name = LooseTypeName(file),
            Kind = TypeDeclarationKind.Class,
            Modifiers = Modifier.Public | Modifier.Static,
            Members = loose,
            NameSpan = file.Unit.ModuleSpan,
        };

        DeclareType(holder, module, file);
    }

    /// <summary>What a file's loose members are gathered under.</summary>
    /// <remarks>
    /// Starts with <c>$</c>, which no identifier may, so it is a name only the compiler can say — the
    /// same trick <c>$init</c> and <c>$staticinit</c> use. The file's path is in it (its folders and name, without the
    /// extension), so two files of one name in different folders (every UI's <c>App.asl</c>, compiled as one program)
    /// have holders of their own; the separators and dots become <c>$</c>, as a qualified name is split at its dots.
    /// </remarks>
    private static string LooseTypeName(ParsedFile file)
    {
        string name = file.File.Name.Replace('\\', '/');
        string extension = System.IO.Path.GetExtension(name);
        if (extension.Length > 0) name = name[..^extension.Length];
        return "$file$" + name.Replace('/', '$').Replace('.', '$');
    }

    private void DeclareType(MemberDeclaration declaration, Symbol container, ParsedFile file)
    {
        AggregateKind kind = declaration switch
        {
            TypeDeclaration { Kind: TypeDeclarationKind.Struct } => AggregateKind.Struct,
            TypeDeclaration { Kind: TypeDeclarationKind.Interface } => AggregateKind.Interface,
            TypeDeclaration => AggregateKind.Class,
            EnumDeclaration => AggregateKind.Enum,
            DelegateDeclaration => AggregateKind.Delegate,
            _ => AggregateKind.Class,
        };

        if (declaration is not (TypeDeclaration or EnumDeclaration or DelegateDeclaration))
        {
            return;
        }

        var type = new TypeSymbol(declaration.Name, kind)
        {
            Container = container,
            Span = declaration.NameSpan,
            File = file.File,
            Modifiers = declaration.Modifiers,
            Attributes = declaration.Attributes,
            Declaration = declaration as TypeDeclaration,
            IsShape = declaration is TypeDeclaration { IsShape: true },
            Syntax = declaration,
            OwnArity = declaration switch
            {
                TypeDeclaration generic => generic.TypeParameters.Count,
                DelegateDeclaration generic => generic.TypeParameters.Count,
                _ => 0,
            },
        };

        if (container is ModuleSymbol module)
        {
            if (!module.Declare(type))
            {
                Diagnostics.Error(
                    DiagId.DuplicateDeclaration,
                    declaration.NameSpan,
                    $"'{type.Name}' is already declared in module '{module.Name}'",
                    file.File);
                return;
            }
        }
        else if (container is TypeSymbol outer)
        {
            outer.Members.Add(type);
        }

        _typeFiles[type] = file;

        // Nested types are declared here too, so a member's type can name one without the outer
        // type having been finished first.
        if (declaration is TypeDeclaration nesting)
        {
            foreach (MemberDeclaration member in nesting.Members)
            {
                if (member is TypeDeclaration or EnumDeclaration or DelegateDeclaration)
                {
                    DeclareType(member, type, file);
                }
            }
        }
    }

    /// <summary>Creates a type's own parameters, and the ones its enclosing type lends it.</summary>
    private void ResolveTypeParameters(TypeSymbol type, ParsedFile file)
    {
        if (!_headersResolved.Add(type))
        {
            return;
        }

        // The enclosing type first, because a nested type's parameter list begins with its
        // enclosing type's and cannot be built until those exist. Recursion rather than an ordering
        // rule, so nothing depends on which of the two the file happened to declare first.
        if (type.Container is TypeSymbol outer && _typeFiles.TryGetValue(outer, out ParsedFile outerFile))
        {
            ResolveTypeParameters(outer, outerFile);
        }

        var scope = new TypeScope(this, file, type);

        // `class Pair` inside `class Box<T>` is one type per T, because its members can say T. So it
        // gets a T of its own, taken from the enclosing type — the same symbols, so the two always
        // agree — and the count is kept because nobody ever writes them at a use site.
        var parameters = new List<TypeParameterSymbol>(
            type.Container is TypeSymbol enclosing ? enclosing.TypeParameters : []);
        type.InheritedTypeParameters = parameters.Count;

        // Then its own, from whichever declaration form this was — so a generic delegate gets them
        // before anything tries to resolve a signature written in terms of them.
        parameters.AddRange(type.Syntax switch
        {
            TypeDeclaration typeDeclaration =>
                DeclareTypeParameters(typeDeclaration.TypeParameters, type, scope, parameters.Count),
            DelegateDeclaration delegateDeclaration =>
                DeclareTypeParameters(delegateDeclaration.TypeParameters, type, scope, parameters.Count),
            _ => [],
        });

        type.TypeParameters = parameters;
    }

    /// <summary>Resolves what a type extends and implements, now that every arity is known.</summary>
    private void ResolveBaseTypes(TypeSymbol type, ParsedFile file)
    {
        if (type.Declaration is not { } declaration)
        {
            return;
        }

        var scope = new TypeScope(this, file, type);

        if (declaration.BaseType is { } baseSyntax)
        {
            ASLType resolved = scope.ResolveType(baseSyntax);

            // Extending an interface is how an interface says what it requires; extending one
            // from a class is a mistake the base list cannot express.
            if (resolved is AggregateType { Definition.AggregateKind: AggregateKind.Interface })
            {
                if (type.AggregateKind is AggregateKind.Class or AggregateKind.Struct)
                {
                    Diagnostics.Error(DiagId.BaseNotClass, baseSyntax.Span, $"'{type.Name}' extends '{resolved}', which is an interface", file.File)
                        .Add(new Note(default, $"an interface is implemented: 'implements {resolved}'"));
                }

                type.Interfaces = [.. type.Interfaces, resolved];
            }
            else if (Reaches(resolved, type))
            {
                // A class that extends itself, directly or round a chain: every walk up the chain would
                // go on forever, so the link is not made
                Diagnostics.Error(
                    DiagId.CyclicBase,
                    baseSyntax.Span,
                    $"'{type.Name}' cannot extend '{resolved}': that would make it its own base",
                    file.File);
            }
            else
            {
                type.BaseType = resolved;
            }
        }

        if (declaration.Interfaces.Count > 0)
        {
            type.Interfaces = [.. type.Interfaces, .. declaration.Interfaces.Select(scope.ResolveType)];
        }
    }

    // Whether walking up from a base gets back to the type
    private static bool Reaches(ASLType start, TypeSymbol type)
    {
        var seen = new HashSet<TypeSymbol>();
        for (TypeSymbol? at = (start as AggregateType)?.Definition; at is not null && seen.Add(at); at = at.BaseSymbol)
        {
            if (ReferenceEquals(at, type))
            {
                return true;
            }
        }

        return false;
    }

    // A struct's fields are stored in it, so one that holds the struct itself would have no end: the error is at the field
    private void CheckStructFields(TypeSymbol type, ParsedFile file)
    {
        foreach (FieldSymbol field in type.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic))
        {
            if (Bytecode.Layout.StructOf(field.Type) is null || !Holds(field.Type, type, [])) continue;
            Diagnostics.Error(DiagId.StructInItself, field.Span, $"'{type.Name}' cannot hold '{field.Type}' in '{field.Name}': it would hold itself", file.File)
                .Add(new Note(default, $"a struct is stored where its field is; make it a class, '{field.Type}?' or an array"));
        }
    }

    // Whether a value of a struct type has one of the struct in it, at any depth
    private static bool Holds(ASLType held, TypeSymbol type, HashSet<ASLType> seen)
    {
        if (held is not AggregateType aggregate || Bytecode.Layout.StructOf(held) is null || !seen.Add(held)) return false;
        TypeSymbol definition = aggregate.Definition.InstantiatedFrom ?? aggregate.Definition;
        if (ReferenceEquals(definition, type)) return true;
        IReadOnlyList<ASLType> arguments = aggregate.Definition.InstantiatedFrom is null ? aggregate.TypeArguments : aggregate.Definition.TypeArguments;
        return definition.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic)
            .Any(f => Holds(Runtime.RuntimeLayout.Resolve(f.Type, definition, arguments), type, seen));
    }

    private static IReadOnlyList<TypeParameterSymbol> DeclareTypeParameters(
        IReadOnlyList<TypeParameterSyntax> syntax, Symbol owner, TypeScope scope, int firstOrdinal = 0)
    {
        if (syntax.Count == 0)
        {
            return [];
        }

        var parameters = new List<TypeParameterSymbol>(syntax.Count);
        for (int i = 0; i < syntax.Count; i++)
        {
            parameters.Add(new TypeParameterSymbol(syntax[i].Name, firstOrdinal + i)
            {
                Container = owner,
                Span = syntax[i].NameSpan,
                File = scope.File,
            });
        }

        // The constraints are resolved after every parameter exists, so one may be constrained in
        // terms of another.
        scope.WithTypeParameters(parameters, () =>
        {
            for (int i = 0; i < syntax.Count; i++)
            {
                if (syntax[i].BaseConstraint is { } baseConstraint)
                {
                    parameters[i].BaseConstraint = scope.ResolveType(baseConstraint);
                }

                parameters[i].InterfaceConstraints =
                    [.. syntax[i].InterfaceConstraints.Select(scope.ResolveType)];
            }
        });

        return parameters;
    }

    private void DeclareMembers(TypeSymbol type, ParsedFile file)
    {
        // Once each: a shape made of others declares theirs first, when it gets to them (ShapeFields)
        if (!_membersDeclared.Add(type))
        {
            return;
        }

        var scope = new TypeScope(this, file, type);

        switch (type.AggregateKind)
        {
            case AggregateKind.Enum when type.Syntax is EnumDeclaration enumeration:
                DeclareEnumMembers(type, enumeration, scope);
                return;

            case AggregateKind.Delegate when type.Syntax is DelegateDeclaration del:
                DeclareDelegateInvoke(type, del, scope);
                return;
        }

        if (type.Declaration is not { } declaration)
        {
            return;
        }

        foreach (MemberDeclaration member in declaration.Members)
        {
            switch (member)
            {
                case FieldDeclaration field:
                    DeclareFields(type, field, scope);
                    break;

                case MethodDeclaration method:
                    type.Members.Add(DeclareMethod(type, method, scope, SymbolKind.Method));
                    break;

                case ConstructorDeclaration constructor:
                    type.Members.Add(DeclareConstructor(type, constructor, scope));
                    break;

                case OperatorDeclaration op:
                    type.Members.Add(DeclareOperator(type, op, scope));
                    break;

                case ConversionDeclaration conversion:
                    type.Members.Add(DeclareConversion(type, conversion, scope));
                    break;
            }
        }

        if (declaration is TypeDeclaration { Includes.Count: > 0 } made)
        {
            IncludeFields(type, made, scope);
        }
    }

    /// <summary>
    /// Gives each enum member its value, following on from the one before when none was written.
    /// </summary>
    private void DeclareEnumMembers(TypeSymbol type, EnumDeclaration declaration, TypeScope scope)
    {
        type.BackingType = declaration.BackingType is { } backing ? scope.ResolveType(backing) : Types.Int;
        type.IsFlags = declaration.IsFlags;

        // Its members are numbers: a whole number type holds them
        if (type.BackingType is { IsError: false } backingType && backingType.Kind is not (TypeKind.Byte or TypeKind.Int or TypeKind.Long))
        {
            Diagnostics.Error(DiagId.BadEnumBacking, declaration.BackingType!.Span, $"an enum is held as a whole number, not a '{backingType}'", scope.File)
                .Add(new Note(default, "write ': byte', ': int' or ': long', or leave it out for an int"));
            type.BackingType = Types.Int;
        }

        long next = 0;
        foreach (EnumMemberSyntax member in declaration.Members)
        {
            long value = next;
            if (member.Value is { } written)
            {
                if (FoldEnumValue(written, type, out long folded))
                {
                    value = folded;
                }
                else
                {
                    Diagnostics.Error(
                        DiagId.NotConstant,
                        written.Span,
                        $"'{member.Name}' must be a constant, and this is not one the compiler can work out",
                        scope.File);
                }
            }

            type.Members.Add(new EnumMemberSymbol(member.Name, value)
            {
                Container = type,
                Span = member.NameSpan,
                File = scope.File,
                Modifiers = Modifier.Public | Modifier.Static,
                Attributes = member.Attributes,
            });

            next = value + 1;
        }
    }

    /// <summary>Works out what an enum member's value comes to.</summary>
    /// <remarks>
    /// <para>
    /// Deliberately not a general constant evaluator — that belongs to the binder, which has the
    /// types, and this runs before any of them are known. It handles exactly what an enum member may
    /// legally be: a literal, a sign in front of one, another member of the same enum, and the
    /// operators that combine them. That last part is the whole reason it exists:
    /// <c>all = read | write | delete</c> is what a flags enum is for, and folding only a bare
    /// literal makes it silently zero.
    /// </para>
    /// <para>
    /// A member may only refer to one declared <b>earlier</b>. Forward references are refused rather
    /// than detected, which is how a cycle stays impossible instead of merely being caught.
    /// </para>
    /// </remarks>
    private static bool FoldEnumValue(Expression syntax, TypeSymbol owner, out long value)
    {
        value = 0;

        switch (syntax)
        {
            case LiteralExpression { Literal: TokenKind.True }:
                value = 1;
                return true;

            case LiteralExpression { Literal: TokenKind.False }:
                return true;

            case LiteralExpression { Literal: TokenKind.IntLiteral or TokenKind.CharLiteral } literal:
                value = literal.Literal == TokenKind.CharLiteral
                    ? Literals.Character(literal.Text)
                    : Literals.Integer(literal.Text).Value;
                return true;

            case NameExpression name:
                foreach (Symbol member in owner.Members)
                {
                    if (member is EnumMemberSymbol enumMember
                        && string.Equals(member.Name, name.Name, StringComparison.Ordinal))
                    {
                        value = enumMember.Value;
                        return true;
                    }
                }

                return false;

            case ParenthesizedExpression parenthesized:
                return parenthesized.Inner is { } inner && FoldEnumValue(inner, owner, out value);

            case UnaryExpression unary when unary.Operand is { } operand
                && FoldEnumValue(operand, owner, out long single):
                switch (unary.Operator)
                {
                    case TokenKind.Minus: value = -single; return true;
                    case TokenKind.Plus: value = single; return true;
                    case TokenKind.Tilde: value = ~single; return true;
                    default: return false;
                }

            case BinaryExpression binary when binary.Left is { } leftSyntax
                && binary.Right is { } rightSyntax
                && FoldEnumValue(leftSyntax, owner, out long left)
                && FoldEnumValue(rightSyntax, owner, out long right):
                switch (binary.Operator)
                {
                    case TokenKind.Pipe: value = left | right; return true;
                    case TokenKind.Ampersand: value = left & right; return true;
                    case TokenKind.Caret: value = left ^ right; return true;
                    case TokenKind.Plus: value = left + right; return true;
                    case TokenKind.Minus: value = left - right; return true;
                    case TokenKind.Star: value = left * right; return true;
                    case TokenKind.LessLess: value = left << (int)right; return true;
                    // The lexer has no `>>` token — it would swallow the close of a nested generic —
                    // so the parser spells a right shift with the compound one. See ParserExpressions.
                    case TokenKind.GreaterGreaterEqual: value = left >> (int)right; return true;
                    case TokenKind.GreaterGreaterGreater: value = (long)((ulong)left >> (int)right); return true;
                    case TokenKind.Slash when right != 0: value = left / right; return true;
                    default: return false;
                }

            default:
                return false;
        }
    }

    /// <summary>
    /// Turns a delegate into a type with one method, so a call through it is an ordinary call.
    /// </summary>
    private void DeclareDelegateInvoke(TypeSymbol type, DelegateDeclaration declaration, TypeScope scope)
    {
        var invoke = new MethodSymbol(SymbolKind.Method, "invoke")
        {
            Container = type,
            Span = declaration.NameSpan,
            File = scope.File,
            Modifiers = Modifier.Public,
            ReturnType = declaration.ReturnType is { } returnType ? scope.ResolveType(returnType) : Types.Void,
        };

        invoke.Parameters = DeclareParameters(declaration.Parameters, invoke, scope);
        type.Members.Add(invoke);
    }

    private void DeclareFields(TypeSymbol type, FieldDeclaration declaration, TypeScope scope)
    {
        ASLType fieldType = declaration.Type is { } syntax ? scope.ResolveType(syntax) : Types.Error;

        // `rare?: bool` is a `bool?`: not given, it is null,
        // which a read tells from false and JSON leaves out. A reference is already what null can be.
        if (declaration.Optional && !fieldType.IsError)
        {
            fieldType = Types.Nullable(fieldType);
        }

        // A `const` has one value for the whole program, so it has no per-instance storage and
        // nothing to read through an instance. Making it static is not a convenience — it is what the
        // modifier already means, and without it `C.K` reports "belongs to an instance".
        Modifier modifiers = (declaration.Modifiers & Modifier.Const) != 0
            ? declaration.Modifiers | Modifier.Static
            : declaration.Modifiers;

        foreach (VariableDeclarator declarator in declaration.Declarators)
        {
            type.Members.Add(new FieldSymbol(declarator.Name, fieldType)
            {
                Container = type,
                Span = declarator.NameSpan,
                File = scope.File,
                Modifiers = modifiers,
                Attributes = declaration.Attributes,
                Initializer = declarator.Initializer,
                IsInferred = declaration.Inferred,
                IsOptional = declaration.Optional,
                SetByScript = declaration.SetByScript,
            });
        }
    }

    private MethodSymbol DeclareMethod(
        TypeSymbol type, MethodDeclaration declaration, TypeScope scope, SymbolKind kind)
    {
        var method = new MethodSymbol(kind, declaration.Name)
        {
            Container = type,
            Span = declaration.NameSpan,
            File = scope.File,
            Modifiers = declaration.Modifiers,
            Attributes = declaration.Attributes,
            IsPropertyGet = declaration.IsPropertyGet,
            IsPropertySet = declaration.IsPropertySet,
            IsScriptBody = declaration.IsScriptBody,
            Body = declaration.Body,
        };

        method.TypeParameters = DeclareTypeParameters(declaration.TypeParameters, method, scope);

        scope.WithTypeParameters(method.TypeParameters, () =>
        {
            method.ReturnType = declaration.ReturnType is { } returnType
                ? scope.ResolveType(returnType)
                : Types.Void;
            method.Parameters = DeclareParameters(declaration.Parameters, method, scope);

            // `x is Card`: which parameter, and what it is where the function returned true
            if (declaration.ReturnType is PredicateTypeSyntax predicate)
            {
                int index = declaration.Parameters.ToList().FindIndex(p => p.Name == predicate.Parameter);
                ASLType proven = scope.ResolveType(predicate.Type);
                if (index < 0)
                {
                    Diagnostics.Error(DiagId.UnresolvedName, predicate.ParameterSpan,
                        $"'{predicate.Parameter}' is not a parameter of '{declaration.Name}'", scope.File);
                }
                else if (!proven.IsError)
                {
                    method.Predicate = (index, proven);
                }
            }
        });

        // `function name()` with no return type: what its returns are, worked out when first asked
        if (declaration.InfersReturn && declaration.Body is { } body)
        {
            ParsedFile file = _typeFiles[type];
            method.ReturnType = Types.Error;
            method.InferReturn = () => new Binder(this, file, type, method).InferReturnType(body);
        }

        return method;
    }

    private MethodSymbol DeclareConstructor(
        TypeSymbol type, ConstructorDeclaration declaration, TypeScope scope)
    {
        var constructor = new MethodSymbol(SymbolKind.Constructor, declaration.Name)
        {
            Container = type,
            Span = declaration.NameSpan,
            File = scope.File,
            Modifiers = declaration.Modifiers,
            Attributes = declaration.Attributes,
            ReturnType = Types.Void,
            Body = declaration.Body,
        };

        constructor.Parameters = DeclareParameters(declaration.Parameters, constructor, scope);
        return constructor;
    }

    private MethodSymbol DeclareOperator(TypeSymbol type, OperatorDeclaration declaration, TypeScope scope)
    {
        var op = new MethodSymbol(SymbolKind.Operator, declaration.Name)
        {
            Container = type,
            Span = declaration.NameSpan,
            File = scope.File,
            Modifiers = declaration.Modifiers,
            Attributes = declaration.Attributes,
            ReturnType = declaration.ReturnType is { } returnType ? scope.ResolveType(returnType) : Types.Void,
            Body = declaration.Body,
            Operator = declaration.Operator,
            IsIndexer = declaration.IsIndexer,
            IsIndexerSet = declaration.IsIndexerSet,
            IsCompoundOperator = declaration.IsCompound,
        };

        op.Parameters = DeclareParameters(declaration.Parameters, op, scope);
        return op;
    }

    private MethodSymbol DeclareConversion(
        TypeSymbol type, ConversionDeclaration declaration, TypeScope scope)
    {
        var conversion = new MethodSymbol(SymbolKind.Conversion, declaration.Name)
        {
            Container = type,
            Span = declaration.NameSpan,
            File = scope.File,
            Modifiers = declaration.Modifiers,
            Attributes = declaration.Attributes,
            ReturnType = declaration.TargetType is { } target ? scope.ResolveType(target) : Types.Void,
            Body = declaration.Body,
            IsImplicitConversion = declaration.IsImplicit,
        };

        conversion.Parameters = DeclareParameters(declaration.Parameters, conversion, scope);
        return conversion;
    }

    private IReadOnlyList<ParameterSymbol> DeclareParameters(
        IReadOnlyList<ParameterSyntax> syntax, Symbol owner, TypeScope scope)
    {
        if (syntax.Count == 0)
        {
            return [];
        }

        var parameters = new List<ParameterSymbol>(syntax.Count);
        for (int i = 0; i < syntax.Count; i++)
        {
            ParameterSyntax parameter = syntax[i];
            if (syntax.Take(i).Any(p => p.Name == parameter.Name && p.Group == parameter.Group))
            {
                Diagnostics.Error(DiagId.DuplicateParameter, parameter.NameSpan, $"'{parameter.Name}' names two parameters", scope.File);
            }

            if (parameter.IsVarargs && i < syntax.Count - 1)
            {
                Diagnostics.Error(DiagId.VarargsNotLast, parameter.NameSpan, $"'...{parameter.Name}' takes the rest, so it comes last", scope.File);
            }

            ASLType type = parameter.Type is { } typeSyntax ? scope.ResolveType(typeSyntax) : Types.Error;
            Expression? defaultValue = parameter.DefaultValue;
            ASLType? groupProps = null;

            // Taken out of a destructured parameter (`{ label, disabled = false }: Props`): its field's type, one that may be
            // left out defaulting to nothing
            if (parameter is { IsPropsRest: true, FieldOf: { } restOf })
            {
                // `...rest`: an object of the props' other fields, each optional, as TypeScript's `Omit<Props, taken>`
                ASLType props = scope.ResolveType(restOf);
                groupProps = props;
                var taken = new HashSet<string>(syntax.Where(p => p.Group == parameter.Group && !p.IsPropsRest).Select(p => p.Name), System.StringComparer.Ordinal);
                if (ShapeFields(props) is { } fields)
                {
                    type = Types.Aggregate(ObjectType([.. fields.Where(f => !taken.Contains(f.Name)).Select(f => (f.Name, true, f.Type))], scope.Container, scope.File));
                }
                else
                {
                    if (!props.IsError)
                    {
                        Diagnostics.Error(DiagId.CannotConvert, parameter.NameSpan, $"'...{parameter.Name}' takes the rest of an object type, and '{props}' is none", scope.File);
                    }

                    type = Types.Error;
                }

                defaultValue = null;
            }
            else if (parameter.FieldOf is { } from)
            {
                ASLType props = scope.ResolveType(from);
                groupProps = props;
                FieldSymbol? field = props is AggregateType { Definition: var shape } ? shape.Members.OfType<FieldSymbol>().FirstOrDefault(f => f.Name == parameter.Name) : null;
                if (field is null)
                {
                    if (!props.IsError)
                    {
                        Diagnostics.Error(DiagId.UnknownMember, parameter.NameSpan, $"'{props}' has no field '{parameter.Name}'", scope.File);
                    }

                    type = Types.Error;
                }
                else
                {
                    type = field.Type;
                    if (field.IsOptional && defaultValue is null)
                    {
                        defaultValue = new LiteralExpression { Literal = Lexing.TokenKind.Null, Text = "null", Span = parameter.NameSpan };
                        if (type.IsValueType && type is not NullableType) type = Types.Nullable(type);
                    }
                    // `{ short = false }: { short?: bool }` is a `bool`: a default that is not null fills in what was not
                    // given, so the parameter is never null
                    else if (field.IsOptional && type is NullableType { Element: var element } && defaultValue is not LiteralExpression { Literal: Lexing.TokenKind.Null })
                    {
                        type = element;
                    }
                }
            }

            // `T... values` is an array of T where the body reads it; the call site is what builds
            // one. Writing the array in the declaration would make the two spellings differ for no
            // reason, and leaving the parameter as a T makes every use of it inside a type error.
            if (parameter.IsVarargs && !type.IsError)
            {
                type = Types.Array(type);
            }

            parameters.Add(new ParameterSymbol(parameter.Name, type, i)
            {
                Container = owner,
                Span = parameter.NameSpan,
                File = scope.File,
                Mode = parameter.Mode,
                IsVarargs = parameter.IsVarargs,
                IsNamed = parameter.IsNamed,
                Group = parameter.Group,
                GroupLabel = parameter.GroupLabel,
                DefaultValue = defaultValue,
                LocalName = parameter.LocalName,
                IsPropsRest = parameter.IsPropsRest,
                GroupProps = groupProps,
                Attributes = parameter.Attributes,
            });
        }

        return parameters;
    }
}
