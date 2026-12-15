#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Image;

/// <summary>Record locations collected while reading and verifying the catalog.</summary>
internal sealed class ASLXMetadataOffsets
{
    public int[] Definitions = [];
    public int[] Types = [];
}

/// <summary>
/// Fully verified library metadata kept as packed ASLX bytes and integer offsets. A requested
/// definition is decoded temporarily; unused definitions never become permanent symbol objects.
/// Ordinary program images continue through the complete reader and linker.
/// </summary>
internal sealed class ASLXCompactMetadata
{
    private readonly byte[] _bytes;
    private readonly ASLXMetadataOffsets _offsets;

    /// <summary>The catalog's header, strings, imports and file provenance; record lists are empty.</summary>
    internal ASLXFile File { get; }
    internal int DefinitionCount => _offsets.Definitions.Length;
    internal int TypeCount => _offsets.Types.Length;

    private ASLXCompactMetadata(byte[] bytes, ASLXFile file, ASLXMetadataOffsets offsets)
    {
        _bytes = bytes;
        _offsets = offsets;
        File = file;
        // Drop both the rich records and their list backing arrays after full verification.
        file.Definitions = [];
        file.Types = [];
    }

    internal static ASLXCompactMetadata ReadVerified(byte[] bytes)
    {
        // Own the exact bytes checked: callers cannot alter a later deferred decode.
        return TakeVerified((byte[])bytes.Clone());
    }

    /// <summary>Takes exclusive ownership of a private buffer. The caller must never use it again.</summary>
    /// <remarks>Only the embedded-resource loader transfers its freshly allocated buffer here.
    /// Other callers use ReadVerified, which protects deferred records from caller mutation.</remarks>
    internal static ASLXCompactMetadata TakeVerified(byte[] owned)
    {
        var offsets = new ASLXMetadataOffsets();
        ASLXFile file = ASLXCodec.Read(owned, metadataOffsets: offsets);
        List<string> problems = ASLXVerifier.Verify(file);
        if (problems.Count != 0) throw new ASLXException(problems);
        if ((file.Flags & ASLXFormat.FlagNoStandardLibrary) == 0 || file.Functions.Count != 0)
            throw new ASLXException("a compact runtime catalog must contain only self-contained metadata");
        return new ASLXCompactMetadata(owned, file, offsets);
    }

    internal ASLXDefinition Definition(int index)
    {
        var reader = new ASLXReaderSpan(_bytes.AsSpan(_offsets.Definitions[index]), "catalog TYPES");
        return ASLXCodec.ReadDefinition(ref reader, File.Strings);
    }

    /// <summary>Indexes names without allocating a rich record for every unused definition.</summary>
    internal (byte Kind, string Name, int Container, int OwnArity, int File) DefinitionHeader(int index)
    {
        var reader = new ASLXReaderSpan(_bytes.AsSpan(_offsets.Definitions[index]), "catalog TYPES");
        byte kind = reader.Byte();
        string name = File.Strings[reader.UVar()];
        int container = reader.Ref();
        _ = reader.UVar(); // modifiers
        int file = reader.UVar();
        int arity = 0;
        if (kind == ASLXDefinition.TypeKind)
        {
            _ = reader.Byte(); // aggregate kind
            arity = reader.UVar();
        }

        return (kind, name, container, arity, file);
    }

    internal ASLXTypeRef Type(int index)
    {
        var reader = new ASLXReaderSpan(_bytes.AsSpan(_offsets.Types[index]), "catalog TYPEREFS");
        return ASLXCodec.ReadType(ref reader, File.Strings);
    }
}
