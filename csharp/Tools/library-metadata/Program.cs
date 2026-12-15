using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using ASL;
using ASL.Bytecode;
using ASL.Image;
using ASL.Semantics;

// Generates runtime symbols, including binder-generated nested types, without executable code.
// --check hashes inputs only; it never parses or binds the library.
string root = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "../../../../../"));
string? output = null;
bool check = false;
for (int i = 0; i < args.Length; i++)
{
    switch (args[i])
    {
        case "--root" when i + 1 < args.Length: root = Path.GetFullPath(args[++i]); break;
        case "--output" when i + 1 < args.Length: output = Path.GetFullPath(args[++i]); break;
        case "--check": check = true; break;
        case "--generate": check = false; break;
        default:
            Console.Error.WriteLine("usage: asl-library-metadata [--generate|--check] --root <asl directory> [--output <standard-library.aslx>]");
            return 2;
    }
}

if (!File.Exists(Path.Combine(root, "ASL.csproj")))
{
    Console.Error.WriteLine($"not an ASL source directory: {root}");
    return 2;
}

output ??= Path.Combine(root, "Library/Runtime/standard-library.aslx");
string manifestPath = Path.ChangeExtension(output, ".manifest.json");
string inventoryPath = Path.ChangeExtension(output, ".sha256");
string fingerprintPath = Path.ChangeExtension(output, ".fingerprint");
try
{
    InputFile[] inputs = MetadataInputs.Read(root);
    string fingerprint = MetadataInputs.Fingerprint(inputs);
    if (check)
    {
        if (!File.Exists(output) || !File.Exists(manifestPath))
            throw new InvalidOperationException("the runtime library catalog is missing; regenerate it with Tools/library-metadata");
        Manifest manifest = JsonSerializer.Deserialize<Manifest>(File.ReadAllText(manifestPath), MetadataInputs.Json)
            ?? throw new InvalidOperationException("the runtime library catalog manifest is empty");
        if (manifest.Schema != MetadataInputs.Schema || manifest.InputSha256 != fingerprint
            || !manifest.Inputs.SequenceEqual(inputs))
            throw new InvalidOperationException("the runtime library catalog is stale; regenerate it with Tools/library-metadata");
        if (manifest.ArtifactSha256 != MetadataInputs.Hash(File.ReadAllBytes(output)))
            throw new InvalidOperationException("the runtime library catalog does not match its manifest");
        if (!File.Exists(fingerprintPath) || MetadataInputs.LFText(fingerprintPath) != manifest.LibrarySha256 + "\n")
            throw new InvalidOperationException("the runtime library source fingerprint does not match its manifest");
        if (!File.Exists(inventoryPath) || MetadataInputs.LFText(inventoryPath) != Inventory(root, output, inputs, manifest.ArtifactSha256, manifest.LibrarySha256))
            throw new InvalidOperationException("the runtime library catalog hash inventory does not match its manifest");
        Console.WriteLine($"runtime library catalog is current: {manifest.ArtifactSha256}");
        return 0;
    }

    (byte[] bytes, string libraryFingerprint, int definitions, int types) = Generate(root, fingerprint);
    var made = new Manifest(MetadataInputs.Schema, fingerprint, MetadataInputs.Hash(bytes), libraryFingerprint,
        ASLXFormat.Version, ASLX.CompilerVersion, inputs);
    Directory.CreateDirectory(Path.GetDirectoryName(output)!);
    WriteIfChanged(output, bytes);
    WriteIfChanged(manifestPath, Encoding.UTF8.GetBytes(JsonSerializer.Serialize(made, MetadataInputs.Json) + "\n"));
    WriteIfChanged(fingerprintPath, Encoding.UTF8.GetBytes(libraryFingerprint + "\n"));
    WriteIfChanged(inventoryPath, Encoding.UTF8.GetBytes(Inventory(root, output, inputs, made.ArtifactSha256, libraryFingerprint)));
    Console.WriteLine($"wrote {output}: {bytes.Length} bytes, {definitions} definitions, {types} types, sha256 {made.ArtifactSha256}");
    return 0;
}
catch (Exception error)
{
    Console.Error.WriteLine(error.Message);
    return 1;
}

static (byte[] Bytes, string LibraryFingerprint, int Definitions, int Types) Generate(string root, string fingerprint)
{
    // Match StandardLibrary.Load's ordering and file names exactly: generated type names are part
    // of the import contract of existing .aslx files.
    SourceFile[] files = [.. Directory.EnumerateFiles(Path.Combine(root, "Library"), "*.asl", SearchOption.AllDirectories)
        .OrderBy(path => Path.GetRelativePath(Path.Combine(root, "Library"), path).Replace('\\', '/'), StringComparer.Ordinal)
        .Select(path => new SourceFile(Path.GetFileName(path), MetadataInputs.LFText(path)))];
    var library = new Compilation { Lint = false };
    library.AddSources(files);
    if (!library.Declare() || !library.BindBodies())
        throw new InvalidOperationException(string.Join("\n", library.Diagnostics.Items));
    library.ReleaseSyntax();

    // Every library type is rooted by its source file; following its members also includes the
    // closure, iterator and async types that cannot be recovered from declarations alone.
    ASLXFile image = new ASLXBuilder(library, new BytecodeModule("standard-library-metadata"),
        [.. files.Select(file => file.Name)], [], strip: false).Build(Convert.FromHexString(fingerprint));
    if ((image.Flags & ASLXFormat.FlagNoStandardLibrary) == 0 || image.Functions.Count != 0)
        throw new InvalidOperationException("a runtime catalog must bootstrap from builtins and contain no bytecode");
    byte[] bytes = ASLXCodec.Write(image);
    List<string> problems = ASLXVerifier.Verify(ASLXCodec.Read(bytes));
    if (problems.Count != 0) throw new InvalidOperationException(string.Join("\n", problems));

    using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
    foreach (SourceFile file in files.OrderBy(file => file.Name, StringComparer.Ordinal))
    {
        hash.AppendData(Encoding.UTF8.GetBytes(file.Name));
        hash.AppendData([0]);
        hash.AppendData(Encoding.UTF8.GetBytes(file.Text));
        hash.AppendData([0]);
    }

    return (bytes, Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant(), image.Definitions.Count, image.Types.Count);
}

static void WriteIfChanged(string path, byte[] bytes)
{
    if (File.Exists(path) && File.ReadAllBytes(path).AsSpan().SequenceEqual(bytes)) return;
    File.WriteAllBytes(path, bytes);
}

static string Inventory(string root, string output, IEnumerable<InputFile> inputs, string artifactHash, string libraryHash)
    => string.Concat(inputs.Append(new InputFile(Path.GetRelativePath(root, output).Replace('\\', '/'), artifactHash))
        .Append(new InputFile(Path.GetRelativePath(root, Path.ChangeExtension(output, ".fingerprint")).Replace('\\', '/'),
            MetadataInputs.ContentHash(Encoding.UTF8.GetBytes(libraryHash + "\n"))))
        .OrderBy(input => input.Path, StringComparer.Ordinal)
        .Select(input => input.Sha256.ToUpperInvariant() + "  " + input.Path + "\n"));

internal sealed record InputFile(string Path, string Sha256);
internal sealed record Manifest(int Schema, string InputSha256, string ArtifactSha256, string LibrarySha256,
    int AslxVersion, string CompilerVersion, InputFile[] Inputs);

internal static class MetadataInputs
{
    internal const int Schema = 1;
    internal static readonly JsonSerializerOptions Json = new() { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };

    internal static InputFile[] Read(string root)
    {
        var paths = new List<string>();
        foreach (string folder in new[] { "Semantics", "Syntax", "Lexing", "Parsing", "Bytecode", "Image", "Runtime", "Tools/library-metadata" })
            paths.AddRange(Directory.EnumerateFiles(Path.Combine(root, folder), "*.cs", SearchOption.TopDirectoryOnly));
        paths.AddRange(Directory.EnumerateFiles(Path.Combine(root, "Library"), "*.asl", SearchOption.AllDirectories));
        foreach (string name in new[] { "Source.cs", "Diagnostics.cs", "ASL.csproj", "Scripting/StandardLibrary.cs", "Tools/library-metadata/ASL.LibraryMetadata.csproj", "Build/StandardLibraryMetadata.targets" })
            paths.Add(Path.Combine(root, name));
        return [.. paths.Select(path => new InputFile(Path.GetRelativePath(root, path).Replace('\\', '/'), ContentHash(File.ReadAllBytes(path))))
            .OrderBy(input => input.Path, StringComparer.Ordinal)];
    }

    internal static string Fingerprint(IEnumerable<InputFile> inputs)
    {
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        hash.AppendData(Encoding.UTF8.GetBytes($"asl-library-metadata-v{Schema}\0"));
        foreach (InputFile input in inputs)
        {
            hash.AppendData(Encoding.UTF8.GetBytes(input.Path));
            hash.AppendData([0]);
            hash.AppendData(Encoding.UTF8.GetBytes(input.Sha256));
            hash.AppendData([0]);
        }

        return Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant();
    }

    internal static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();

    /// <summary>An input's hash, the same on every platform: a text file (no NUL byte) is hashed with each CR LF read
    /// as LF, so a checkout with Windows line endings hashes as the committed file does; a binary file as it is. The
    /// same rule as the Rust side's <c>content_sha256</c> and the build's check (Build/StandardLibraryMetadata.targets).</summary>
    internal static string ContentHash(byte[] bytes) => Hash(Array.IndexOf(bytes, (byte)0) >= 0 ? bytes : LF(bytes));

    /// <summary>The bytes with each CR LF as LF.</summary>
    internal static byte[] LF(byte[] bytes)
    {
        var text = new List<byte>(bytes.Length);
        for (int i = 0; i < bytes.Length; i++)
            if (bytes[i] != (byte)'\r' || i + 1 >= bytes.Length || bytes[i + 1] != (byte)'\n') text.Add(bytes[i]);
        return [.. text];
    }

    /// <summary>A text file's text with each CR LF as LF.</summary>
    internal static string LFText(string path) => File.ReadAllText(path).Replace("\r\n", "\n");
}
