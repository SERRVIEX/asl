#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace ASL;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Image;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Running ASL in one call: source in, a script to call out.</summary>
/// <remarks>
/// <code>
/// using ASLScript script = ASLScript.Forge(source);
/// object? result = script.Run();
/// long doubled = script.Call&lt;long&gt;("Game.Rules.Double", 42);
/// </code>
/// Everything between — the standard library, parsing, binding, the bytecode, lowering it for Forge —
/// is done here. Forge is the engine scripts run on; Forge AOT, writing a script out as host code ahead of time
/// (<c>ASL_AOT</c>), is compiled in only when a build asks for it.
/// </remarks>
public abstract partial class ASLScript
{
    /// <summary>What the compiler warned of (the language's lint among them): the script runs all the same.</summary>
    public IReadOnlyList<Diagnostic> Warnings { get; internal set; } = [];

    /// <summary>Compiles a script and makes it ready to run on Forge.</summary>
    /// <param name="source">The script's source.</param>
    /// <param name="options">How to build it; the defaults when null.</param>
    /// <returns>The script.</returns>
    /// <exception cref="ASLCompileException">It does not compile.</exception>
    /// <remarks>The one way a script is loaded is from a compiled file: the source is compiled to one first (in
    /// memory, or taken from <see cref="ASLOptions.Cache"/> when this source set was compiled before), then loaded as
    /// <see cref="Load(byte[], ASLOptions?)"/> loads any.</remarks>
    public static ASLScript Forge(string source, ASLOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(source);
        options ??= new ASLOptions();
        IReadOnlyList<Diagnostic> warnings;
        byte[] image;
        byte[]? hash = null;
        if (options.Cache is { } cache)
        {
            hash = ASLX.SourceHash(ModuleNameOf(options.FileName), [new SourceFile(options.FileName, source), .. options.Sources],
                ASLX.APIFiles(options), options.Strip, options.StandardLibrary);
            if (cache.Get(hash) is { } cached)
            {
                try
                {
                    return Load(cached, options);
                }
                catch (ASLXException)
                {
                    // Damaged, or made for another host: compiled again below
                    cache.Remove(hash);
                }
            }
        }

        ASLXCompiled compiled = CompileImage(source, options);
        image = compiled.Bytes;
        warnings = compiled.Warnings;
        if (options.Cache is { } keep && hash is not null)
        {
            keep.Put(hash, image);
        }

        ASLScript script = Load(image, options);
        script.Warnings = warnings;
        return script;
    }

    /// <summary>Loads a compiled file: read, verified, linked against this runtime and <see cref="ASLOptions.Host"/>,
    /// and its static initialisers run.</summary>
    /// <param name="image">The <c>.aslx</c>'s bytes.</param>
    /// <param name="options">How to run it (its file name and sources are the file's own and are not read).</param>
    /// <returns>The script.</returns>
    /// <exception cref="ASLXException">The file is damaged, does not verify, needs what this runtime or host does not
    /// provide, or uses what the host refuses.</exception>
    public static ASLScript Load(byte[] image, ASLOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(image);
        options ??= new ASLOptions();
        return Load(ASLX.Link(image, options.Host), options);
    }

    /// <summary>Reads, verifies and links a compiled file against this runtime and <paramref name="host"/>, without
    /// running anything of it: the part of <see cref="Load(byte[], ASLOptions?)"/> that may run on any thread (a host
    /// links its scripts on a worker, then loads them where they run, <see cref="Load(ASLLinkedFile, ASLOptions?)"/>).</summary>
    /// <param name="image">The <c>.aslx</c>'s bytes.</param>
    /// <param name="host">What it is linked against (as <see cref="ASLOptions.Host"/>).</param>
    /// <returns>The linked file: loaded once, or disposed when it is not loaded after all.</returns>
    /// <exception cref="ASLXException">The file is damaged, does not verify, needs what this runtime or host does not
    /// provide, or uses what the host refuses.</exception>
    public static ASLLinkedFile Link(byte[] image, ASLXHost? host = null)
    {
        ArgumentNullException.ThrowIfNull(image);
        return new ASLLinkedFile(image, host);
    }

    /// <summary>Loads a file linked by <see cref="Link"/>: its static initialisers run (on this thread). A linked file
    /// loads once.</summary>
    /// <param name="linked">The linked file.</param>
    /// <param name="options">How to run it. Omit <see cref="ASLOptions.Host"/> to use the linked permissions,
    /// or supply the same native signatures and refused names. A change requires linking again.</param>
    /// <returns>The script.</returns>
    /// <exception cref="ASLXException">It does not load.</exception>
    /// <exception cref="InvalidOperationException">It was loaded or disposed already.</exception>
    public static ASLScript Load(ASLLinkedFile linked, ASLOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(linked);
        return Load(linked.Take(options?.Host), options ?? new ASLOptions());
    }

    private static ASLScript Load(ASLXLinked linked, ASLOptions options)
    {
        try
        {
            return new ForgeScript(linked.Compilation, linked.Module, linked.Files, options);
        }
        catch (Exception e) when (e is not (ASLException or ASLXException or OutOfMemoryException or InsufficientExecutionStackException))
        {
            // A file that verified and still cannot be lowered, or whose static initialisers broke the runtime's own
            // expectations (only a file made by hand gets here): refused like any other
            ASLX.Forget(linked.Compilation);
            throw new ASLXException($"the file does not load: {e.GetType().Name}: {e.Message}");
        }
        catch
        {
            ASLX.Forget(linked.Compilation);
            throw;
        }
    }

    /// <summary>A script's module name: its file's, without the extension.</summary>
    internal static string ModuleNameOf(string fileName) => Path.GetFileNameWithoutExtension(fileName);

    /// <summary>Compiles a script to a compiled file, and lets go of everything the compile left in the library's tables.</summary>
    internal static ASLXCompiled CompileImage(string source, ASLOptions options)
    {
        ArgumentNullException.ThrowIfNull(source);
        List<SourceFile> api = ASLX.APIFiles(options);
        var files = new List<SourceFile> { new(options.FileName, source) };
        files.AddRange(options.Sources);
        byte[] hash = ASLX.SourceHash(ModuleNameOf(options.FileName), files, api, options.Strip, options.StandardLibrary);
        Compilation? library = options.StandardLibrary ? StandardLibrary.Compiled : null;
        if (library is null)
        {
            return Imaged(CompileOver(new Compilation(), source, options), api, hash, options.Strip);
        }

        lock (library)
        {
            return Imaged(CompileOver(new Compilation(library), source, options), api, hash, options.Strip);
        }
    }

    /// <summary>Compiles a program of several entries to one compiled file.</summary>
    internal static ASLXCompiled CompileProgramImage(IReadOnlyList<SourceFile> entries, IReadOnlyList<SourceFile> shared, ASLOptions options)
    {
        List<SourceFile> api = ASLX.APIFiles(options);
        byte[] hash = ASLX.SourceHash("program", [.. entries, .. shared], api, options.Strip, options.StandardLibrary);
        Compilation library = StandardLibrary.Compiled;
        lock (library)
        {
            (Compilation compilation, BytecodeModule module) = CompileAll(entries, shared, options);
            return Imaged((compilation, module, [.. entries.Select(e => e.Name), .. shared.Select(s => s.Name)]), api, hash, options.Strip);
        }
    }

    // The compiled file of a compile, which is then let go of: what runs is what the file holds
    private static ASLXCompiled Imaged((Compilation Compilation, BytecodeModule Module, string[] Files) compiled, List<SourceFile> api, byte[] hash, bool strip)
    {
        try
        {
            var warnings = compiled.Compilation.Diagnostics.Items.Where(d => d.Severity == Severity.Warning).ToList();
            ASLXFile file = new ASLXBuilder(compiled.Compilation, compiled.Module, compiled.Files, [.. api.Select(a => a.Name)], strip).Build(hash);
            return new ASLXCompiled(ASLXCodec.Write(file), warnings, hash);
        }
        finally
        {
            Abandon(compiled.Compilation);
        }
    }

#if ASL_AOT
    /// <summary>Compiles a script and writes it out as host code to build into a program ahead of time: Forge's
    /// lowering of every function it reaches, with an <c>Attach</c> that plugs them into the script.</summary>
    /// <param name="source">The script's source.</param>
    /// <param name="className">What to call the generated class.</param>
    /// <param name="options">How to build it; the defaults when null.</param>
    /// <returns>The host code.</returns>
    /// <remarks>At run time: <c>var script = ASLScript.Forge(source); ClassName.Attach(script);</c> and every
    /// call runs the compiled code.</remarks>
    /// <exception cref="ASLCompileException">It does not compile.</exception>
    public static string AOT(string source, string className, ASLOptions? options = null)
    {
        options ??= new ASLOptions();
        using ASLScript script = Forge(source, new ASLOptions
        {
            StandardLibrary = options.StandardLibrary,
            FileName = options.FileName,
            Foreign = options.Foreign,
            Output = options.Output,
            Sources = options.Sources,
            Listings = true,
            KeepBytecode = true,
        });
        return ASL.AOT.ForgeAOT.Generate(script, className);
    }
#endif

    /// <summary>Compiles a script with the standard library (and the host's declarations) into bytecode.</summary>
    /// <param name="source">The script's source.</param>
    /// <param name="options">How to build it.</param>
    /// <returns>The compilation, its bytecode, and the script's own file names.</returns>
    /// <exception cref="ASLCompileException">It does not compile.</exception>
    public static (Compilation Compilation, BytecodeModule Module, string[] Files) Compile(string source, ASLOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(source);
        options ??= new ASLOptions();
        if (!options.StandardLibrary)
        {
            return CompileOver(new Compilation(), source, options);
        }

        // Over the library compiled once for the process: only the script's own files are compiled
        // here. Generating its bytecode adds instantiations to the library's symbols, hence the lock.
        Compilation library = StandardLibrary.Compiled;
        lock (library)
        {
            return CompileOver(new Compilation(library), source, options);
        }
    }

    /// <summary>Compiles several entry scripts and the modules they share into one bytecode module, over the standard
    /// library (what <see cref="ASLProgram.Compile"/> does).</summary>
    internal static (Compilation Compilation, BytecodeModule Module) CompileAll(
        IReadOnlyList<SourceFile> entries, IReadOnlyList<SourceFile> shared, ASLOptions options)
    {
        Compilation library = StandardLibrary.Compiled;
        lock (library)
        {
            var compilation = options.StandardLibrary ? new Compilation(library) : new Compilation();
            try
            {
                compilation.AddSources([.. ASLX.APIFiles(options), .. entries, .. shared]);
                compilation.Declare();
                compilation.BindBodies();
                if (compilation.Diagnostics.HasErrors)
                {
                    throw new ASLCompileException([.. compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error)]);
                }

                // What any entry can reach: every entry's code and every shared module's, and the library functions they use
                var own = new HashSet<string>(entries.Select(e => e.Name).Concat(shared.Select(s => s.Name)), StringComparer.Ordinal);
                var module = new BytecodeModule("program");
                new BytecodeGenerator(compilation, module).GenerateReachable(m => m.File is { } file && own.Contains(file.Name));
                return (compilation, module);
            }
            catch
            {
                Abandon(compilation);
                throw;
            }
        }
    }

    /// <summary>The natives a host's declaration files make: each extern they declare, by qualified name and signature
    /// (what <see cref="ASLXHost.Describe"/> lists).</summary>
    /// <exception cref="ASLCompileException">The declarations do not compile.</exception>
    internal static List<(string Name, string Signature)> NativesOf(IReadOnlyList<SourceFile> sources)
    {
        var own = new HashSet<string>(sources.Select(s => s.Name), StringComparer.Ordinal);
        Compilation library = StandardLibrary.Compiled;
        lock (library)
        {
            var compilation = new Compilation(library);
            try
            {
                compilation.AddSources([.. sources]);
                compilation.Declare();
                compilation.BindBodies();
                if (compilation.Diagnostics.HasErrors)
                {
                    throw new ASLCompileException([.. compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error)]);
                }

                var natives = new List<(string Name, string Signature)>();
                var seen = new HashSet<Symbol>(ReferenceEqualityComparer.Instance);
                void Walk(Symbol symbol)
                {
                    if (!seen.Add(symbol)) return;
                    if (symbol is MethodSymbol method && (method.Modifiers & Modifier.Extern) != 0 && method.File is { } file && own.Contains(file.Name))
                    {
                        natives.Add((method.QualifiedName, ASLXBuilder.NativeSignature(method)));
                    }

                    if (symbol is TypeSymbol type)
                    {
                        foreach (Symbol member in type.Members) Walk(member);
                    }
                }

                foreach (ModuleSymbol module in compilation.Modules.Values)
                {
                    foreach (TypeSymbol type in module.Types) Walk(type);
                }

                return [.. natives.Distinct().OrderBy(n => n.Signature, StringComparer.Ordinal)];
            }
            finally
            {
                Abandon(compilation);
            }
        }
    }

    // A compile given up: what it put in the library's shared tables let go of, so the next one does not find it
    private static void Abandon(Compilation compilation)
    {
        try
        {
            compilation.Release();
            if (compilation.Library is { } library && !compilation.OwnTypes.IsEmpty)
            {
                library.Types.Forget(compilation.OwnTypes);
                library.Instantiations.Forget(compilation.OwnTypes);
                Layout.Forget(compilation.OwnTypes);
            }
        }
        catch (Exception)
        {
            // Nothing more to let go of
        }
    }

    private static (Compilation Compilation, BytecodeModule Module, string[] Files) CompileOver(
        Compilation compilation, string source, ASLOptions options)
    {
        foreach (SourceFile api in ASLX.APIFiles(options))
        {
            compilation.AddSource(api);
        }

        var files = new List<string> { options.FileName };
        compilation.AddSource(new SourceFile(options.FileName, source));
        foreach (SourceFile more in options.Sources)
        {
            files.Add(more.Name);
        }

        compilation.AddSources([.. options.Sources]);

        compilation.Declare();
        compilation.BindBodies();
        if (compilation.Diagnostics.HasErrors)
        {
            throw new ASLCompileException([.. compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error)]);
        }

        // Only what the script can reach: its own code, and the library functions that code uses
        var module = new BytecodeModule(Path.GetFileNameWithoutExtension(options.FileName));
        var own = new HashSet<string>(files, StringComparer.Ordinal);
        new BytecodeGenerator(compilation, module).GenerateReachable(m => m.File is { } file && own.Contains(file.Name));
        return (compilation, module, [.. files]);
    }
}
