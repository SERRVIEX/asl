#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace ASL.Image;

/// <summary>A compiled program: the file's bytes, and what the compiler warned of (none when it came from a cache).</summary>
/// <param name="Bytes">The <c>.aslx</c>.</param>
/// <param name="Warnings">What compiling warned of.</param>
/// <param name="SourceHash">The hash of the source set it was compiled from (the header's).</param>
public sealed record ASLXCompiled(byte[] Bytes, IReadOnlyList<Diagnostic> Warnings, byte[] SourceHash);

/// <summary>
/// ASL's compiled files: compile a source set to an <c>.aslx</c>, read one back (checked, verified, linked against the
/// runtime and the host). The runtime loads programs only this way: <see cref="ASLScript.Forge(string, ASLOptions?)"/>
/// compiles to a file first, in memory or through <see cref="ASLXCache"/>. The format is <c>Docs/ASLX.md</c>.
/// </summary>
public static class ASLX
{
    private static readonly Lazy<string> Fingerprint = new(() =>
    {
        // Cache lookups need the library's identity, not its source texts. The metadata generator
        // computes the same sorted, null-delimited source hash when this assembly is built.
        using Stream stream = typeof(ASLX).Assembly.GetManifestResourceStream("lib-runtime.fingerprint")
            ?? throw new InvalidOperationException("the runtime's standard-library fingerprint is missing; regenerate the library metadata when building ASL");
        using var reader = new StreamReader(stream, Encoding.UTF8);
        string fingerprint = reader.ReadToEnd().Trim();
        if (fingerprint.Length != 64 || fingerprint.Any(c => c is not (>= '0' and <= '9') and not (>= 'a' and <= 'f')))
            throw new InvalidOperationException("the runtime's standard-library fingerprint is invalid");
        return fingerprint;
    });

    /// <summary>The compiler version every file records (the same text in every implementation of ASL).</summary>
    public static string CompilerVersion => ASLXFormat.CompilerVersion;

    /// <summary>What identifies this build of the runtime: a cache keeps a file per build, as a new build may compile differently.</summary>
    public static string Build { get; } = typeof(ASLX).Assembly.ManifestModule.ModuleVersionId.ToString("N")[..12];

    /// <summary>The standard library's fingerprint: SHA-256 over its files, sorted by name.</summary>
    public static string LibraryFingerprint => Fingerprint.Value;

    /// <summary>The hash of a source set (<c>Docs/ASLX.md</c>, "Source hash"): what a compiled file says it came from.</summary>
    public static byte[] SourceHash(string moduleName, IReadOnlyList<SourceFile> files, IReadOnlyList<SourceFile> apiFiles, bool strip, bool standardLibrary = true)
    {
        var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        Add(hash, ASLXFormat.CompilerVersion);
        Add(hash, standardLibrary ? LibraryFingerprint : "none");
        Add(hash, moduleName);
        foreach (SourceFile file in files)
        {
            Add(hash, file.Name);
            Add(hash, file.Text);
        }

        foreach (SourceFile file in apiFiles)
        {
            Add(hash, file.Name);
            Add(hash, file.Text);
        }

        Add(hash, strip ? "strip" : "full");
        return hash.GetHashAndReset();
    }

    private static void Add(IncrementalHash hash, string text)
    {
        hash.AppendData(Encoding.UTF8.GetBytes(text));
        hash.AppendData([0]);
    }

    /// <summary>The host API files a compile with these options declares (the host's sources, and the foreign types').</summary>
    internal static List<SourceFile> APIFiles(ASLOptions options)
    {
        var api = new List<SourceFile>();
        if (options.Foreign is { } foreign) api.Add(new SourceFile("host.g.asl", foreign.Declare()));
        if (options.Host is { } host) api.AddRange(host.Sources);
        return api;
    }

    /// <summary>Compiles a script (and <see cref="ASLOptions.Sources"/>) to a file.</summary>
    /// <exception cref="ASLCompileException">It does not compile.</exception>
    public static ASLXCompiled Compile(string source, ASLOptions? options = null)
        => ASLScript.CompileImage(source, options ?? new ASLOptions());

    /// <summary>Compiles several entry scripts and the modules they share to one file (what <see cref="ASLProgram"/> loads).</summary>
    /// <exception cref="ASLCompileException">It does not compile.</exception>
    public static ASLXCompiled CompileProgram(IReadOnlyList<SourceFile> entries, IReadOnlyList<SourceFile> shared, ASLOptions? options = null)
        => ASLScript.CompileProgramImage(entries, shared, options ?? new ASLOptions());

    /// <summary>Reads a file's tables and verifies them, without linking: what a tool inspects.</summary>
    /// <exception cref="ASLXException">It is damaged or does not verify.</exception>
    internal static ASLXFile ReadVerified(byte[] bytes)
    {
        ASLXFile file = ASLXCodec.Read(bytes);
        List<string> problems = ASLXVerifier.Verify(file);
        if (problems.Count > 0) throw new ASLXException(problems);
        return file;
    }

    /// <summary>Checks a file all the way: read, verified and linked against this runtime and a host, nothing run.</summary>
    /// <returns>The problems, none when it would load.</returns>
    public static IReadOnlyList<string> Check(byte[] bytes, ASLXHost? host = null)
    {
        try
        {
            ASLXFile file = ReadVerified(bytes);
            ASLXLinked linked = ASLXLinker.Link(file, host);
            Forget(linked.Compilation);
            return [];
        }
        catch (ASLXException e)
        {
            return e.Problems;
        }
    }

    /// <summary>Reads, verifies and links a file.</summary>
    internal static ASLXLinked Link(byte[] bytes, ASLXHost? host)
    {
        ASLXFile file = ReadVerified(bytes);
        return ASLXLinker.Link(file, host);
    }

    /// <summary>The source hash a file records.</summary>
    /// <exception cref="ASLXException">It is not a file.</exception>
    public static byte[] SourceHashOf(byte[] bytes)
    {
        if (bytes.Length < ASLXFormat.HeaderSize || !bytes.AsSpan(0, 8).SequenceEqual(ASLXFormat.Magic)) throw new ASLXException("not an ASLX file");
        return bytes.AsSpan(16, 32).ToArray();
    }

    /// <summary>A file's tables and code as text (what <c>aslc --dump</c> prints).</summary>
    public static string Dump(byte[] bytes)
    {
        ASLXFile file = ASLXCodec.Read(bytes);
        var text = new StringBuilder();
        foreach (string problem in ASLXVerifier.Verify(file)) text.AppendLine(CultureInfo.InvariantCulture, $"does not verify: {problem}");
        text.AppendLine(CultureInfo.InvariantCulture, $"aslx {file.Version}, {file.CompilerVersion}, module {file.ModuleName}, flags {file.Flags}");
        text.AppendLine(CultureInfo.InvariantCulture, $"source hash {Convert.ToHexString(file.SourceHash).ToLowerInvariant()}");
        text.AppendLine(CultureInfo.InvariantCulture, $"files: {string.Join(", ", file.Files)}; API: {string.Join(", ", file.APIFiles)}");
        text.AppendLine(CultureInfo.InvariantCulture, $"budget: {file.Budget.Functions} functions, {file.Budget.Instructions} instructions, {file.Budget.MostRegisters} registers, {file.Budget.MostSlots} slots, {file.Budget.StaticWords} statics, {file.Budget.StringBytes} string bytes");
        text.AppendLine(CultureInfo.InvariantCulture, $"{file.Imports.Count} imports, {file.Definitions.Count} definitions, {file.Types.Count} types");
        foreach (ASLXNative native in file.Natives) text.AppendLine(CultureInfo.InvariantCulture, $"native {native.Signature}");
        foreach (ASLXExport export in file.Exports) text.AppendLine(CultureInfo.InvariantCulture, $"export {(export.Kind == ASLXExport.ScriptBody ? "body" : "public")} {export.Name}");
        for (int i = 0; i < file.Imports.Count; i++)
        {
            ASLXImport import = file.Imports[i];
            text.AppendLine(CultureInfo.InvariantCulture, $"  #{i} import {import.Kind} {(import.Parent >= 0 ? "#" + import.Parent + " " : "")}{import.ModulePath}{(import.ModulePath.Length > 0 ? "." : "")}{(import.Signature.Length > 0 ? import.Signature : import.Name)}");
        }

        for (int j = 0; j < file.Definitions.Count; j++)
        {
            ASLXDefinition d = file.Definitions[j];
            text.AppendLine(CultureInfo.InvariantCulture, $"  #{file.Imports.Count + j} def {d.Kind} {d.Name}{(d.Container >= 0 ? " in #" + d.Container : "")}");
        }

        foreach (ASLXFunction function in file.Functions)
        {
            text.AppendLine(CultureInfo.InvariantCulture, $"func {function.Name} ({function.ParameterTypes.Length} parameters, {function.RegisterCount} registers)");
            for (int b = 0; b < function.Blocks.Length; b++)
            {
                text.AppendLine(CultureInfo.InvariantCulture, $" bb{b}:");
                foreach (ASLXInstruction ip in function.Blocks[b])
                {
                    string operands = string.Join(", ", ip.Operands.Select(o => o.Kind switch
                    {
                        ASLXOperand.Register => "%" + o.Index,
                        ASLXOperand.Parameter => "arg" + o.Index,
                        ASLXOperand.Block => "bb" + o.Index,
                        ASLXOperand.Symbol => "#" + o.Index,
                        ASLXOperand.Slot => $"[{o.Index}:{o.Width}{(o.IsFloat ? "f" : "")}]",
                        ASLXOperand.Integer => o.Constant.ToString(System.Globalization.CultureInfo.InvariantCulture),
                        _ => BitConverter.Int64BitsToDouble(o.Constant).ToString("R", System.Globalization.CultureInfo.InvariantCulture),
                    }));
                    string result = (ip.Flags & ASLXInstruction.HasResult) == 0 ? "" : ((ip.Flags & ASLXInstruction.ResultIsSlot) != 0 ? "$" : "%") + ip.Result + " = ";
                    string symbol = ip.Symbol >= 0 ? " #" + ip.Symbol : "";
                    text.AppendLine(CultureInfo.InvariantCulture, $"  {result}{Bytecode.Ops.NameOf((Bytecode.Op)ip.Op)}{symbol} {operands}");
                }
            }
        }

        return text.ToString();
    }

    /// <summary>Lets go of what a linked compilation put in the library's shared tables (a file checked and not run).</summary>
    internal static void Forget(Semantics.Compilation compilation)
    {
        if (compilation.Library is not { } library || compilation.OwnTypes.IsEmpty) return;
        lock (library)
        {
            library.Types.Forget(compilation.OwnTypes);
            library.Instantiations.Forget(compilation.OwnTypes);
            Bytecode.Layout.Forget(compilation.OwnTypes);
        }
    }
}

/// <summary>
/// Compiled files on disk, one for each source set and runtime build: a program loaded again from the same source skips
/// compiling. The oldest go once there are more than <see cref="MostEntries"/>. A damaged entry is compiled again.
/// </summary>
public sealed class ASLXCache
{
    /// <summary>Files kept at most.</summary>
    public const int MostEntries = 256;

    /// <summary>The folder (made on first write).</summary>
    public string Folder { get; }

    /// <summary>Hits since it was made.</summary>
    public int Hits { get; private set; }

    /// <summary>Misses since it was made.</summary>
    public int Misses { get; private set; }

    /// <summary>A cache in a folder.</summary>
    public ASLXCache(string folder) => Folder = folder;

    /// <summary>Where a key's file is kept: the key in hex and this runtime's build (a new build compiles again).</summary>
    /// <remarks>The key is what the file was made from: <see cref="ASLX.SourceHash"/> of its source set, or a host's own
    /// hash that also covers what the host adds to the source (the file's header then names a source set the host
    /// made from it). Whatever comes back is read, verified and linked like any file before it runs.</remarks>
    public string PathOf(byte[] key)
        => Path.Combine(Folder, Convert.ToHexString(key).ToLowerInvariant() + "-" + ASLX.Build + ".aslx");

    /// <summary>The file kept for this key by this build, or null.</summary>
    public byte[]? Get(byte[] key)
    {
        string path = PathOf(key);
        try
        {
            if (!File.Exists(path))
            {
                Misses++;
                return null;
            }

            byte[] bytes = File.ReadAllBytes(path);
            if (bytes.Length < ASLXFormat.HeaderSize)
            {
                Misses++;
                return null;
            }

            Hits++;
            return bytes;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Misses++;
            return null;
        }
    }

    /// <summary>Keeps a file (quietly nothing when the folder cannot be written).</summary>
    public void Put(byte[] key, byte[] bytes)
    {
        try
        {
            Directory.CreateDirectory(Folder);
            string path = PathOf(key);
            string temporary = path + ".tmp";
            File.WriteAllBytes(temporary, bytes);
            File.Move(temporary, path, true);
            FileInfo[] files = new DirectoryInfo(Folder).GetFiles("*.aslx");
            if (files.Length > MostEntries)
            {
                foreach (FileInfo old in files.OrderBy(f => f.LastWriteTimeUtc).Take(files.Length - MostEntries)) old.Delete();
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
    }

    /// <summary>Forgets a source set's file (a file that failed to load).</summary>
    public void Remove(byte[] key)
    {
        try
        {
            File.Delete(PathOf(key));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
    }
}
