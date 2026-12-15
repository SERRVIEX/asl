namespace ASL.Tests.Unit;

using ASL.Image;

public class ASLXCompactMetadataTests
{
    [Fact]
    public void EveryDeferredRecordMatchesTheCompleteVerifiedReader()
    {
        byte[] bytes = CatalogBytes();
        ASLXFile complete = ASLX.ReadVerified(bytes);
        ASLXCompactMetadata compact = ASLXCompactMetadata.ReadVerified(bytes);
        Assert.Equal(complete.Definitions.Count, compact.DefinitionCount);
        Assert.Equal(complete.Types.Count, compact.TypeCount);
        Assert.Empty(compact.File.Definitions);
        Assert.Empty(compact.File.Types);

        for (int i = 0; i < complete.Definitions.Count; i++)
        {
            ASLXDefinition definition = complete.Definitions[i];
            Assert.Equal((definition.Kind, definition.Name, definition.Container,
                definition.Kind == ASLXDefinition.TypeKind ? definition.OwnArity : 0, definition.File),
                compact.DefinitionHeader(i));
        }

        // Re-encoding every deferred record compares every serialized field, including method
        // defaults, nested owners, constraints, generated types and all type-reference variants.
        Assert.Equal(ASLXCodec.Write(complete), Reencode(compact));
    }

    [Fact]
    public void CallerMutationCannotChangeARecordAfterVerification()
    {
        byte[] bytes = CatalogBytes();
        byte[] expected = ASLXCodec.Write(ASLX.ReadVerified(bytes));
        ASLXCompactMetadata compact = ASLXCompactMetadata.ReadVerified(bytes);
        Array.Fill(bytes, (byte)0xFF);
        Assert.Equal(expected, Reencode(compact));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void InvalidUnrequestedRecordsAreRejectedDuringVerification(bool corruptTypeReference)
    {
        ASLXFile file = ASLX.ReadVerified(CatalogBytes());
        if (corruptTypeReference)
        {
            ASLXTypeRef type = file.Types.Last(type => type.Tag == ASLXTypeRef.Aggregate);
            type.Symbol = file.SymbolCount;
        }
        else
        {
            ASLXDefinition method = file.Definitions.Last(definition => definition.Kind == ASLXDefinition.MethodKind);
            method.ReturnType = file.Types.Count;
        }

        // The writer supplies a valid content hash: rejection must come from verification,
        // before a catalog client asks to materialize even one definition or type.
        byte[] corrupted = ASLXCodec.Write(file);
        Assert.Throws<ASLXException>(() => ASLXCompactMetadata.ReadVerified(corrupted));
    }

    private static byte[] Reencode(ASLXCompactMetadata compact)
    {
        ASLXFile reconstructed = compact.File;
        reconstructed.Definitions = Enumerable.Range(0, compact.DefinitionCount).Select(compact.Definition).ToList();
        reconstructed.Types = Enumerable.Range(0, compact.TypeCount).Select(compact.Type).ToList();
        return ASLXCodec.Write(reconstructed);
    }

    internal static byte[] CatalogBytes()
    {
        using Stream input = typeof(StandardLibrary).Assembly.GetManifestResourceStream("lib-runtime.aslx")!;
        Assert.NotNull(input);
        using var output = new MemoryStream();
        input.CopyTo(output);
        return output.ToArray();
    }
}
