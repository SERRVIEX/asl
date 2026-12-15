#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Semantics;

/// <summary>Several scripts compiled as one: their entries and the modules they share parsed, checked and made into
/// bytecode once, then a script made for each entry.</summary>
/// <remarks>
/// <code>
/// ASLProgram program = ASLProgram.Compile(entries, shared);
/// IReadOnlyList&lt;ASLScript&gt; scripts = program.Start();   // one per entry, in order
/// </code>
/// Each script is its own on Forge: its own statics (a module's state is each script's), its own host bindings, its own
/// event loop and objects, as if it had been compiled alone; only the compiling is done once. What the scripts share in
/// the library's tables is let go when the last of them is disposed.
/// </remarks>
public sealed class ASLProgram
{
    private readonly SourceFile[] _entries;
    private readonly string[] _shared;
    private readonly ASLOptions _options;
    private int _live;
    private bool _started;

    /// <summary>What the scripts were compiled from.</summary>
    public Compilation Compilation { get; }

    /// <summary>Their bytecode, every entry's and every shared module's.</summary>
    public BytecodeModule Module { get; }

    /// <summary>The entries' file names, in the order their scripts come.</summary>
    public IReadOnlyList<string> Entries => [.. _entries.Select(e => e.Name)];

    /// <summary>What the compiler warned of (the language's lint among them): the program runs all the same.</summary>
    public IReadOnlyList<Diagnostic> Warnings { get; private init; } = [];

    private ASLProgram(Compilation compilation, BytecodeModule module, SourceFile[] entries, string[] shared, ASLOptions options)
    {
        Compilation = compilation;
        Module = module;
        _entries = entries;
        _shared = shared;
        _options = options;
    }

    /// <summary>Compiles entries and the modules they share, once, over the standard library.</summary>
    /// <param name="entries">The entry scripts (each one's top-level statements its script's start); their file names
    /// must differ.</param>
    /// <param name="shared">The modules every entry may import.</param>
    /// <param name="options">How to build and run them (its <see cref="ASLOptions.FileName"/> and <see cref="ASLOptions.Sources"/>
    /// are not used); the defaults when null.</param>
    /// <returns>The program.</returns>
    /// <exception cref="ASLCompileException">Any of them does not compile.</exception>
    public static ASLProgram Compile(IReadOnlyList<SourceFile> entries, IReadOnlyList<SourceFile> shared, ASLOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(entries);
        ArgumentNullException.ThrowIfNull(shared);
        if (entries.Count == 0) throw new ArgumentException("a program needs an entry", nameof(entries));
        options ??= new ASLOptions();

        // Compiled to a file and loaded from it, as every script is
        Image.ASLXCompiled compiled = ASLScript.CompileProgramImage(entries, shared, options);
        Image.ASLXLinked linked = Image.ASLX.Link(compiled.Bytes, options.Host);
        return new ASLProgram(linked.Compilation, linked.Module, [.. entries], [.. shared.Select(s => s.Name)], options)
        {
            Warnings = compiled.Warnings,
        };
    }

    /// <summary>Makes a script for every entry, in order, its statics set; then lets go of what only compiling needed.
    /// Once.</summary>
    /// <returns>The scripts.</returns>
    public IReadOnlyList<ASLScript> Start()
    {
        if (_started) throw new InvalidOperationException("a program's scripts are made once");
        _started = true;

        var made = new List<ForgeScript>();
        try
        {
            foreach (SourceFile entry in _entries)
            {
                made.Add(new ForgeScript(Compilation, Module, [entry.Name, .. _shared], _options, this));
                _live++;
            }
        }
        catch
        {
            foreach (ForgeScript script in made) script.Dispose();
            throw;
        }

        // Every script's statics are set: the bound trees can go, and the bytecode no script still reads
        Compilation.Release();
        if (!_options.KeepBytecode)
        {
            foreach (ForgeScript script in made) script.LowerAll();
            foreach (BytecodeFunction function in Module.Functions)
            {
                if (!made.Any(s => s.IsDynamicEntry(function))) function.ReleaseCode();
            }
        }

        return made;
    }

    /// <summary>A script of it is disposed.</summary>
    /// <returns>Whether it was the last: what they shared can go.</returns>
    internal bool Dropped() => --_live == 0;
}
