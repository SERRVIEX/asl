#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace ASL;

using System.Reflection;
using ASL.Image;
using ASL.Semantics;

/// <summary>The standard library's sources, built into the assembly: what every script is compiled with.</summary>
public static class StandardLibrary
{
    private static readonly Lazy<SourceFile[]> Loaded = new(Load);

    private static readonly Lazy<Compilation> Shared = new(Compile);

    // Images need signatures and layouts, not bound bodies. Reuse an existing compiler library,
    // or load metadata; either choice keeps its symbol identities for the process lifetime.
    private static readonly Lazy<RuntimeCatalog> Catalog = new(LoadRuntime);

    private sealed record RuntimeCatalog(Compilation Compilation, ASLXRuntimeCatalog? Metadata);

    /// <summary>Every file of the library.</summary>
    public static IReadOnlyList<SourceFile> Files => Loaded.Value;

    /// <summary>The library compiled once for the whole process: declared and bound, its syntax let go.
    /// Every script compiles its own files over it (<see cref="Compilation(Compilation)"/>), so the
    /// library's symbols and bodies are in memory once however many scripts there are.</summary>
    /// <remarks>Scripts add generic instantiations to its symbols as they compile, so a script compiles
    /// under its lock.</remarks>
    public static Compilation Compiled => Shared.Value;

    /// <summary>The existing compiler library or build-generated metadata, without forcing source binding.</summary>
    internal static Compilation Runtime => Catalog.Value.Compilation;

    internal static Compilation? RuntimeIfLoaded => Catalog.IsValueCreated ? Catalog.Value.Compilation : null;
    internal static Compilation? CompilerIfLoaded => Shared.IsValueCreated ? Shared.Value : null;

    internal static int? RuntimeMetadataDefinitionCount => Catalog.IsValueCreated ? Catalog.Value.Metadata?.DefinitionCount : null;
    internal static int? RuntimeMetadataMaterializedCount => Catalog.IsValueCreated ? Catalog.Value.Metadata?.MaterializedDefinitionCount : null;

    /// <summary>Whether source compilation has initialized its shared bound library.</summary>
    internal static bool IsCompilerLoaded => Shared.IsValueCreated;

    /// <summary>Whether the compiler's embedded source texts have been loaded.</summary>
    internal static bool AreSourcesLoaded => Loaded.IsValueCreated;

    /// <summary>Whether a file is one of the library's own (the language's lint does not judge it: it implements the hooks).</summary>
    /// <param name="file">The file.</param>
    /// <returns>Whether it is.</returns>
    public static bool Owns(SourceFile file)
        => Loaded.IsValueCreated && Array.IndexOf(Loaded.Value, file) >= 0
            || Catalog.IsValueCreated && Catalog.Value.Metadata?.Owns(file) == true;

    private static RuntimeCatalog LoadRuntime()
    {
        // Source-first applications already retain these symbols. Capture that graph once rather
        // than loading a duplicate; image-first applications keep their metadata graph even if
        // source compilation initializes Shared later. Owns already recognizes compiler files.
        if (Shared.IsValueCreated) return new RuntimeCatalog(Shared.Value, null);

        using Stream stream = typeof(StandardLibrary).Assembly.GetManifestResourceStream("lib-runtime.aslx")
            ?? throw new InvalidOperationException("the runtime's standard-library metadata is missing; regenerate lib-runtime.aslx when building ASL");
        // The resource has a known length. Read it into its final private backing array rather
        // than growing a MemoryStream, copying it out, and cloning it again for deferred reads.
        byte[] bytes = new byte[checked((int)stream.Length)];
        stream.ReadExactly(bytes);
        var metadata = new ASLXRuntimeCatalog(ASLXCompactMetadata.TakeVerified(bytes));
        return new RuntimeCatalog(metadata.Compilation, metadata);
    }

    private static Compilation Compile()
    {
        // The library implements the hooks and the rest: the lint is for what is written over it
        var library = new Compilation { Lint = false };
        library.AddSources(Files);

        library.Declare();
        library.BindBodies();
        if (library.Diagnostics.HasErrors)
        {
            throw new InvalidOperationException("the standard library does not compile: "
                + string.Join("; ", library.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Take(5).Select(d => d + " " + string.Join(", ", d.Notes.Select(n => n.Message)))));
        }

        library.ReleaseSyntax();
        return library;
    }

    private static SourceFile[] Load()
    {
        Assembly assembly = typeof(StandardLibrary).Assembly;
        var files = new List<SourceFile>();
        foreach (string name in assembly.GetManifestResourceNames().Where(n => n.StartsWith("lib/", StringComparison.Ordinal)).Order(StringComparer.Ordinal))
        {
            using Stream stream = assembly.GetManifestResourceStream(name)!;
            using var reader = new StreamReader(stream);
            files.Add(new SourceFile(Path.GetFileName(name), reader.ReadToEnd()));
        }

        return [.. files];
    }
}
