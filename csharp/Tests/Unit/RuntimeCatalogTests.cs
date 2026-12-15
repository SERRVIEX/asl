namespace ASL.Tests.Unit;

using ASL.Image;
using ASL.Semantics;

public class RuntimeCatalogTests
{
    [Fact]
    public void NumericLookupsLeaveUnrelatedLibrariesUnmaterialized()
    {
        bool sources = StandardLibrary.AreSourcesLoaded;
        bool compiler = StandardLibrary.IsCompilerLoaded;
        ASLXRuntimeCatalog catalog = NewCatalog();
        Compilation library = catalog.Compilation;
        Assert.True(catalog.MaterializedDefinitionCount < catalog.DefinitionCount);
        Assert.Empty(library.Modules["React.Native"].Types);
        Assert.All(library.Modules.Where(pair => pair.Key.StartsWith("Expo", StringComparison.Ordinal)),
            pair => Assert.Empty(pair.Value.Types));

        TypeSymbol math = library.FindType("System.Math")!;
        Assert.NotNull(math);
        Assert.NotEmpty(math.Members);
        int count = catalog.MaterializedDefinitionCount;
        Assert.Same(math, library.FindType("System.Math"));
        Assert.Equal(count, catalog.MaterializedDefinitionCount);
        Assert.True(count < catalog.DefinitionCount);
        Assert.Empty(library.Modules["React.Native"].Types);
        Assert.All(library.Modules.Where(pair => pair.Key.StartsWith("Expo", StringComparison.Ordinal)),
            pair => Assert.Empty(pair.Value.Types));
        Assert.Equal(sources, StandardLibrary.AreSourcesLoaded);
        Assert.Equal(compiler, StandardLibrary.IsCompilerLoaded);
        Assert.Empty(library.Files);
        Assert.Empty(library.Bodies);
        Assert.Empty(library.StaticInitializers);
    }

    [Fact]
    public void LaterExpansionKeepsExistingSymbolsAndTrustedFileIdentities()
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        Compilation library = catalog.Compilation;
        TypeSymbol math = library.FindType("System.Math")!;
        Symbol[] mathMembers = [.. math.Members];
        SourceFile mathFile = math.File!;
        int before = catalog.MaterializedDefinitionCount;

        TypeSymbol animated = library.FindType("React.Native.Animated")!;
        TypeSymbol value = Assert.Single(animated.Members.OfType<TypeSymbol>(), type => type.Name == "Value");
        Assert.Same(animated, value.Container);
        Assert.Same(library.FindType("React.Native.AnimatedValue"), value.BaseSymbol);
        Assert.True(catalog.MaterializedDefinitionCount > before);
        Assert.Same(math, library.FindType("System.Math"));
        Assert.Same(mathFile, math.File);
        Assert.Equal(mathMembers, math.Members);
        Assert.True(catalog.Owns(mathFile));
        Assert.True(catalog.Owns(value.File!));
        Assert.False(catalog.Owns(new SourceFile(mathFile.Name, "")));

        TypeSymbol list = library.FindType("System.Collections.List", 1)!;
        AggregateType listInterface = Assert.Single(list.Interfaces.OfType<AggregateType>(), type => type.Definition.Name == "IList");
        Assert.Same(library.FindType("System.Collections.IList", 1), listInterface.Definition);
        Assert.NotEmpty(listInterface.Definition.Members);
        Assert.Same(list.TypeParameters[0], Assert.IsType<TypeParameterType>(listInterface.TypeArguments[0]).Symbol);
        int complete = catalog.MaterializedDefinitionCount;
        Assert.Same(list, library.FindType("System.Collections.List", 1));
        Assert.Same(animated, library.FindType("React.Native.Animated"));
        Assert.Equal(complete, catalog.MaterializedDefinitionCount);
    }

    [Theory]
    [InlineData(0, 1)]
    [InlineData(1, 0)]
    public void TypeArityLookupDoesNotAcceptAnAlreadyLoadedWrongArity(int first, int second)
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        Compilation library = catalog.Compilation;
        TypeSymbol a = library.FindType("System.Action", first)!;
        TypeSymbol b = library.FindType("System.Action", second)!;
        Assert.Equal(first, a.OwnArity);
        Assert.Equal(second, b.OwnArity);
        Assert.NotSame(a, b);
        Assert.Same(first == 0 ? a : b, library.FindType("System.Action"));
        Assert.Same(a, library.FindType("System.Action", first));
        Assert.Same(b, library.FindType("System.Action", second));
    }

    [Fact]
    public void OmittedArityStillFindsTheUnmaterializedNonGenericOverload()
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        TypeSymbol generic = catalog.Compilation.FindType("System.Action", 1)!;
        TypeSymbol plain = catalog.Compilation.FindType("System.Action")!;
        Assert.Equal(1, generic.OwnArity);
        Assert.Equal(0, plain.OwnArity);
        Assert.NotSame(generic, plain);
    }

    [Fact]
    public void AnImageModuleOverlayFindsLaterLibraryTypesAndKeepsItsOwnExactArity()
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        var image = new Compilation(catalog.Compilation);
        var module = new ModuleSymbol("System");
        var own = new TypeSymbol("Action", AggregateKind.Class) { Container = module };
        Assert.True(module.Declare(own));
        image.AdoptImage([module], [], [own]);

        Assert.Same(own, image.FindType("System.Action", 0));
        TypeSymbol generic = image.FindType("System.Action", 1)!;
        Assert.Equal(1, generic.OwnArity);
        Assert.Same(catalog.Compilation.FindType("System.Action", 1), generic);
        Assert.Same(own, image.FindType("System.Action"));
        TypeSymbol math = image.FindType("System.Math")!;
        Assert.Same(catalog.Compilation.FindType("System.Math"), math);
        Assert.Same(math, image.FindType("Math"));
    }

    [Fact]
    public void NestedCompilationWrappersKeepTheCatalogLookupAndItsArityRules()
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        var wrapper = new Compilation(new Compilation(catalog.Compilation));
        TypeSymbol generic = wrapper.FindType("System.Action", 1)!;
        TypeSymbol plain = wrapper.FindType("System.Action")!;
        Assert.Equal(1, generic.OwnArity);
        Assert.Equal(0, plain.OwnArity);
        Assert.Same(generic, catalog.Compilation.FindType("System.Action", 1));
        Assert.Same(plain, catalog.Compilation.FindType("System.Action", 0));
        Assert.Same(wrapper.FindType("React.Native.Animated"), catalog.Compilation.FindType("React.Native.Animated"));
    }

    [Fact]
    public async Task ConcurrentLookupsPublishOneCompleteSymbolForEachType()
    {
        ASLXRuntimeCatalog catalog = NewCatalog();
        string[] names = ["System.Math", "System.Arrays", "React.Native.Animated", "System.Collections.List"];
        using var start = new ManualResetEventSlim();
        Task<TypeSymbol[]>[] readers = Enumerable.Range(0, 4).Select(reader => Task.Run(() =>
        {
            start.Wait();
            TypeSymbol[] found = new TypeSymbol[names.Length];
            for (int offset = 0; offset < names.Length; offset++)
            {
                int index = (reader + offset) % names.Length;
                found[index] = catalog.Compilation.FindType(names[index])!;
                Assert.NotEmpty(found[index].Members);
                Assert.True(catalog.Owns(found[index].File!));
            }
            return found;
        })).ToArray();
        start.Set();
        TypeSymbol[][] results = await Task.WhenAll(readers).WaitAsync(TimeSpan.FromSeconds(20));
        for (int i = 0; i < names.Length; i++)
            foreach (TypeSymbol[] result in results) Assert.Same(results[0][i], result[i]);
    }

    private static ASLXRuntimeCatalog NewCatalog()
        => new(ASLXCompactMetadata.ReadVerified(ASLXCompactMetadataTests.CatalogBytes()));
}
