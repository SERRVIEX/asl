namespace ASL.Tests.Unit;

using ASL.Image;
using ASL.Semantics;

public class RuntimeLibraryTests
{
    [Fact]
    public void ImageMetadataDoesNotInitializeTheSourceCompiler()
    {
        // Also run this test by itself in a fresh test process: both flags then start false.
        bool sources = StandardLibrary.AreSourcesLoaded;
        bool compiler = StandardLibrary.IsCompilerLoaded;
        Compilation library = StandardLibrary.Runtime;
        Assert.Equal(sources, StandardLibrary.AreSourcesLoaded);
        Assert.Equal(compiler, StandardLibrary.IsCompilerLoaded);
        Assert.Empty(library.Files);
        if (library.IsFromImage)
        {
            Assert.Empty(library.Bodies);
            Assert.Empty(library.StaticInitializers);
        }
        else
        {
            // A source-first process reuses the library it already paid to compile.
            Assert.True(compiler);
            Assert.Same(StandardLibrary.Compiled, library);
        }

        TypeSymbol arrays = library.FindType("System.Arrays")!;
        Assert.NotNull(arrays);
        Assert.NotNull(arrays.File);
        if (library.IsFromImage) Assert.Empty(arrays.File!.Text);
        Assert.True(StandardLibrary.Owns(arrays.File));
        // An untrusted image cannot acquire intrinsic privileges by copying a library filename.
        Assert.False(StandardLibrary.Owns(new SourceFile(arrays.File.Name, "")));
    }

    [Fact]
    public void CacheFingerprintDoesNotLoadSourcesAndMatchesTheSourceContract()
    {
        bool sources = StandardLibrary.AreSourcesLoaded;
        bool compiler = StandardLibrary.IsCompilerLoaded;
        string actual = ASLX.LibraryFingerprint;
        Assert.Equal(sources, StandardLibrary.AreSourcesLoaded);
        Assert.Equal(compiler, StandardLibrary.IsCompilerLoaded);
        using var hash = System.Security.Cryptography.IncrementalHash.CreateHash(System.Security.Cryptography.HashAlgorithmName.SHA256);
        foreach (SourceFile file in StandardLibrary.Files.OrderBy(file => file.Name, StringComparer.Ordinal))
        {
            hash.AppendData(System.Text.Encoding.UTF8.GetBytes(file.Name));
            hash.AppendData([0]);
            hash.AppendData(System.Text.Encoding.UTF8.GetBytes(file.Text));
            hash.AppendData([0]);
        }
        Assert.Equal(Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant(), actual);
    }

    [Fact]
    public void ACacheHitRunsAnOlderImageWithoutInitializingTheSourceCompiler()
    {
        // An image made before this process (fixtures/README.md): it runs as it is, nothing compiled
        byte[] image = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "fixtures", "empty.aslx"));
        bool sources = StandardLibrary.AreSourcesLoaded;
        bool compiler = StandardLibrary.IsCompilerLoaded;
        string folder = Path.Combine(Path.GetTempPath(), "asl-runtime-cache-" + Guid.NewGuid().ToString("N"));
        try
        {
            var cache = new ASLXCache(folder);
            byte[] key = ASLX.SourceHash("empty", [new SourceFile("empty.asl", "return 0;")], [], strip: false);
            // Keyed for this build: the fixture's own source hash changes when the library does
            cache.Put(key, image);
            using ASLScript script = ASLScript.Forge("return 0;", new ASLOptions { FileName = "empty.asl", Cache = cache });
            Assert.Equal(0, script.Run());
            Assert.Equal(1, cache.Hits);
            Assert.Equal(0, cache.Misses);
            Assert.Equal(sources, StandardLibrary.AreSourcesLoaded);
            Assert.Equal(compiler, StandardLibrary.IsCompilerLoaded);
        }
        finally { if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true); }
    }

    [Fact]
    public void CompilingSourceDoesNotReplaceRuntimeSymbolIdentities()
    {
        bool compilerAlreadyLoaded = StandardLibrary.IsCompilerLoaded;
        Compilation runtime = StandardLibrary.Runtime;
        TypeSymbol arrays = runtime.FindType("System.Arrays")!;
        TypeSymbol sourceArrays = StandardLibrary.Compiled.FindType("System.Arrays")!;
        if (!compilerAlreadyLoaded) Assert.NotSame(sourceArrays, arrays);
        Assert.Same(arrays, StandardLibrary.Runtime.FindType("System.Arrays"));
        Assert.Equal(
            sourceArrays.Members.OfType<MethodSymbol>().Where(m => m.InstantiatedFrom is null).Select(m => m.Signature),
            arrays.Members.OfType<MethodSymbol>().Where(m => m.InstantiatedFrom is null).Select(m => m.Signature));
    }

    [Fact]
    public void ASourceFirstProcessReusesItsExistingLibrary()
    {
        Compilation? existingRuntime = StandardLibrary.RuntimeIfLoaded;
        Compilation compiler = StandardLibrary.Compiled;
        // Run separately too: a fresh process has no runtime catalog, and must reuse the compiler.
        Assert.Same(existingRuntime ?? compiler, StandardLibrary.Runtime);
    }

    [Fact]
    public void LiveImagesKeepTheirGenericsWhenOtherScriptsCompileAndDispose()
    {
        const string source = """
            import { List, Map } from System.Collections;
            class Item { public n: int; public Item(n: int) { self.n = n; } }
            const items = new List<Item>();
            items.add(new Item(3)); items.add(new Item(7));
            const counts = new Map<string, int>();
            counts.set("x", items.count());
            public function total(): int
            {
                let sum = 0;
                foreach (const item in items) { sum += item.n; }
                const add = (n: int) => n + counts.get("x");
                return add(sum);
            }
            return total();
            """;
        byte[] image = ASLX.Compile(source, new ASLOptions { FileName = "runtime-generics.asl" }).Bytes;
        using ASLScript survivor = ASLScript.Load(image);
        Assert.Equal(12, survivor.Run());
        for (int i = 0; i < 3; i++)
        {
            using (ASLScript peer = ASLScript.Load(image)) Assert.Equal(12, peer.Run());
            using (ASLScript compiled = ASLScript.Forge(source, new ASLOptions { FileName = "another-runtime-generics.asl" }))
                Assert.Equal(12, compiled.Run());
            Assert.Equal(12, survivor.Call<int>("total"));
        }
    }

    [Fact]
    public void LaterImagesPreserveLiveGenericInterfacesNativeCallsAndNestedDynamicObjects()
    {
        // Selecting the runtime before compiling keeps this an image-first catalog in a fresh
        // process. Compilation of test inputs must not swap the graph used by loaded images.
        Compilation library = StandardLibrary.Runtime;
        const string source = """
            import { List, IReadOnlyList } from System.Collections;
            const items = new List<int>();
            items.add(4); items.add(7);
            const read: IReadOnlyList<int> = items;
            public function total(): int { return read.get(0) + read.get(1); }
            return total();
            """;
        byte[] first = ASLX.Compile(source, new ASLOptions { FileName = "runtime-interface.asl" }).Bytes;
        byte[] second = ASLX.Compile("""
            import { Animated } from React.Native;
            const value: any = new Animated.Value(2.0);
            value.setValue(9.0);
            public function total(): double { return value.getValue() + Math.sqrt(9.0); }
            return total();
            """, new ASLOptions { FileName = "runtime-nested-dynamic.asl" }).Bytes;

        using ASLScript survivor = ASLScript.Load(first);
        Assert.Equal(11, survivor.Run());
        TypeSymbol list = survivor.Compilation.FindType("System.Collections.List", 1)!;
        SourceFile listFile = list.File!;
        using (ASLScript expanding = ASLScript.Load(second))
        {
            Assert.Equal(12.0, expanding.Run());
            Assert.Same(library, expanding.Compilation.Library);
            Assert.Equal(12.0, expanding.Call<double>("total"));
            Assert.Equal(11, survivor.Call<int>("total"));
        }
        Assert.Same(library, survivor.Compilation.Library);
        Assert.Same(list, survivor.Context.FindType("System.Collections.List"));
        Assert.Same(listFile, list.File);
        Assert.True(StandardLibrary.Owns(listFile));
        Assert.False(StandardLibrary.Owns(new SourceFile(listFile.Name, "")));
        Assert.Equal(11, survivor.Call<int>("total"));
    }

    [Fact]
    public async Task LinkingAdditionalImagesCanOverlapScriptPreparation()
    {
        Compilation library = StandardLibrary.Runtime;
        string[] sources =
        [
            "import { List } from System.Collections; const a = new List<int>(); a.add(4); return a.get(0);",
            "import { Animated } from React.Native; return new Animated.Value(4.0).getValue();",
            "import { Map } from System.Collections; const m = new Map<string, int>(); m.set(\"v\", 4); return m.get(\"v\");",
        ];
        byte[][] images = sources.Select((source, i) => ASLX.Compile(source,
            new ASLOptions { FileName = "runtime-concurrent-" + i + ".asl" }).Bytes).ToArray();
        using var start = new ManualResetEventSlim();
        Task linker = Task.Run(() =>
        {
            start.Wait();
            for (int round = 0; round < 4; round++)
                foreach (byte[] image in images)
                    using (ASLLinkedFile linked = ASLScript.Link(image)) Assert.True(linked.Ready);
        });
        start.Set();
        for (int round = 0; round < 4; round++)
        {
            using ASLScript script = ASLScript.Load(images[round % images.Length]);
            Assert.Equal(4.0, Convert.ToDouble(script.Run()));
            Assert.Same(library, script.Compilation.Library);
            Assert.NotNull(script.Context.FindType("System.Math"));
        }
        await linker.WaitAsync(TimeSpan.FromSeconds(20));
    }
}
