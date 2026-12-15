using System.Collections;
using System.Diagnostics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using ASL;
using ASL.Forge;

// Deliberately opt-in: reflection and phase snapshots are outside the normal benchmark path.
internal static unsafe class MemoryPhases
{
    private const BindingFlags PrivateStatic = BindingFlags.NonPublic | BindingFlags.Static;
    private const BindingFlags PrivateInstance = BindingFlags.NonPublic | BindingFlags.Instance;

    public static int EmitImage(string corpus, string? name, string destination)
    {
        if (string.IsNullOrEmpty(name) || name.Contains(','))
            throw new ArgumentException("--emit-image requires exactly one --only workload");
        string source = name == "empty" ? "return 0;" : File.ReadAllText(Path.Combine(corpus, name + ".asl"));
        long start = Stopwatch.GetTimestamp();
        var image = ASLScript.CompileImage(source, ImageOptions(name));
        double compileMs = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
        string path = Path.GetFullPath(destination);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllBytes(path, image.Bytes);
        Emit(new { kind = "image-emitted", benchmark = name, path, imageBytes = image.Bytes.Length, compileMs,
            imageSha256 = Hash(image.Bytes), assemblySha256 = Hash(File.ReadAllBytes(typeof(ASLScript).Assembly.Location)) });
        return 0;
    }

    public static int RunImage(string imagePath, string goldens, string name, int copies, bool collect)
    {
        if (copies < 1) throw new ArgumentOutOfRangeException(nameof(copies), "--copies must be positive");
        Snapshot("host-start", 0, nativeInitialized: false);
        Emit(new { kind = "diagnostics", benchmark = name, inputMode = "image-without-bootstrap",
            processId = Environment.ProcessId, runtime = RuntimeInformation.FrameworkDescription,
            assemblySha256 = Hash(File.ReadAllBytes(typeof(ASLScript).Assembly.Location)),
            imagePath = Path.GetFullPath(imagePath), copies, forcedCollection = collect,
            note = "This process never calls Forge or CompileImage. Load may initialize runtime/library metadata internally. All copies remain live through execution; image bytes are shared. Explicit diagnostic GC, when requested, runs after preparation and again after scope release; never in ordinary benchmark mode." });
        int result = ImageWorkload(imagePath, goldens, name, copies, collect);
        Snapshot("scope-released", 0);
        if (collect)
        {
            long start = Stopwatch.GetTimestamp();
            CollectHost();
            Snapshot("diagnostic-host-gc", Stopwatch.GetElapsedTime(start).TotalMilliseconds);
        }
        return result;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static int ImageWorkload(string imagePath, string goldens, string name, int copies, bool collect)
    {
        byte[] image = File.ReadAllBytes(imagePath);
        string expected = name == "empty" ? "0" : Normalize(File.ReadAllText(Path.Combine(goldens, name + ".txt")));
        Emit(new { kind = "image", imageSha256 = Hash(image), imageBytes = image.Length });
        Snapshot("image-read", 0, nativeInitialized: false, imageBytes: image.Length);
        var scripts = new List<ASLScript>(copies);
        int passed = 0;
        try
        {
            long allLoads = Stopwatch.GetTimestamp();
            for (int i = 0; i < copies; i++)
            {
                long start = Stopwatch.GetTimestamp();
                ASLScript script = ASLScript.Load(image, ImageOptions(name));
                scripts.Add(script);
                if (i == 0) Snapshot("first-image-loaded-and-lowered", Stopwatch.GetElapsedTime(start).TotalMilliseconds,
                    script, imageBytes: image.Length, liveScripts: scripts);
                start = Stopwatch.GetTimestamp();
                script.Prepare();
                if (i == 0) Snapshot("first-image-prepared", Stopwatch.GetElapsedTime(start).TotalMilliseconds,
                    script, liveScripts: scripts);
            }
            Snapshot("all-images-prepared", Stopwatch.GetElapsedTime(allLoads).TotalMilliseconds, liveScripts: scripts);
            if (collect)
            {
                long start = Stopwatch.GetTimestamp();
                CollectHost();
                Snapshot("diagnostic-host-gc-images-live", Stopwatch.GetElapsedTime(start).TotalMilliseconds, liveScripts: scripts);
            }
            long executing = Stopwatch.GetTimestamp();
            foreach (ASLScript script in scripts)
            {
                object? output = script.RunUntilSettled(script.Run());
                if (Normalize(output as string ?? output?.ToString() ?? "") == expected) passed++;
            }
            Snapshot("all-images-executed", Stopwatch.GetElapsedTime(executing).TotalMilliseconds, liveScripts: scripts);
        }
        finally
        {
            long start = Stopwatch.GetTimestamp();
            foreach (ASLScript script in scripts) script.Dispose();
            scripts.Clear();
            Snapshot("all-images-disposed", Stopwatch.GetElapsedTime(start).TotalMilliseconds);
        }
        Emit(new { kind = "diagnostic-complete", benchmark = name, copies, passed, failed = copies - passed, goldenMatches = passed == copies });
        return passed == copies ? 0 : 1;
    }

    private static ASLOptions ImageOptions(string name) => new()
    {
        FileName = name + ".asl", KeepBytecode = false, ApprovedDomains = ASLDomains.Any,
        MemoryLimit = 512L << 20, TimeLimit = TimeSpan.FromMinutes(2),
    };

    private static void CollectHost()
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
    }

    public static int Run(string corpus, string goldens, string? only, bool collectAfterDisposal)
    {
        if (string.IsNullOrEmpty(only) || only.Contains(','))
            throw new ArgumentException("--diagnostics requires exactly one --only workload, in a fresh process");
        Snapshot("host-start", 0, nativeInitialized: false);
        Emit(new { kind = "diagnostics", benchmark = only, processId = Environment.ProcessId,
            runtime = RuntimeInformation.FrameworkDescription,
            assemblySha256 = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(typeof(ASLScript).Assembly.Location))).ToLowerInvariant(),
            forcedCollection = collectAfterDisposal,
            note = "Phase snapshots perturb memory slightly. RSS is resident process memory; native capacities are allocator reservations; managed estimates may contain unreachable objects. No collection is forced unless explicitly requested after disposal." });
        Bootstrap();
        int result = Workload(corpus, goldens, only);
        // Workload returns through a non-inlined boundary, so its script/image/source locals no longer root memory.
        Snapshot("scope-released", 0);
        if (collectAfterDisposal)
        {
            long start = Stopwatch.GetTimestamp();
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            Snapshot("diagnostic-host-gc", Stopwatch.GetElapsedTime(start).TotalMilliseconds);
        }
        return result;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Bootstrap()
    {
        long start = Stopwatch.GetTimestamp();
        using ASLScript script = ASLScript.Forge("return 0;", new ASLOptions { KeepBytecode = false });
        Snapshot("bootstrap-compiled-and-loaded", Stopwatch.GetElapsedTime(start).TotalMilliseconds, script);
        start = Stopwatch.GetTimestamp();
        script.Prepare();
        Snapshot("bootstrap-prepared", Stopwatch.GetElapsedTime(start).TotalMilliseconds, script);
        start = Stopwatch.GetTimestamp();
        if (!Equals(script.Run(), 0)) throw new InvalidOperationException("Bootstrap failed");
        Snapshot("bootstrap-executed", Stopwatch.GetElapsedTime(start).TotalMilliseconds, script);
        start = Stopwatch.GetTimestamp();
        script.Dispose();
        Snapshot("bootstrap-disposed", Stopwatch.GetElapsedTime(start).TotalMilliseconds);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static int Workload(string corpus, string goldens, string name)
    {
        string source = File.ReadAllText(Path.Combine(corpus, name + ".asl"));
        string expected = Normalize(File.ReadAllText(Path.Combine(goldens, name + ".txt")));
        Snapshot("source-loaded", 0);
        var options = new ASLOptions { FileName = name + ".asl", KeepBytecode = false,
            ApprovedDomains = ASLDomains.Any, MemoryLimit = 512L << 20, TimeLimit = TimeSpan.FromMinutes(2) };
        long start = Stopwatch.GetTimestamp();
        var image = ASLScript.CompileImage(source, options);
        Snapshot("source-compiled-to-image", Stopwatch.GetElapsedTime(start).TotalMilliseconds, imageBytes: image.Bytes.Length);
        start = Stopwatch.GetTimestamp();
        using ASLScript script = ASLScript.Load(image.Bytes, options);
        Snapshot("image-loaded-and-lowered", Stopwatch.GetElapsedTime(start).TotalMilliseconds, script, imageBytes: image.Bytes.Length);
        start = Stopwatch.GetTimestamp();
        script.Prepare();
        Snapshot("source-prepared", Stopwatch.GetElapsedTime(start).TotalMilliseconds, script);
        start = Stopwatch.GetTimestamp();
        object? result = script.RunUntilSettled(script.Run());
        double elapsed = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
        bool matches = Normalize(result as string ?? result?.ToString() ?? "") == expected;
        Snapshot("executed", elapsed, script);
        start = Stopwatch.GetTimestamp();
        script.Dispose();
        Snapshot("disposed", Stopwatch.GetElapsedTime(start).TotalMilliseconds);
        Emit(new { kind = "diagnostic-complete", benchmark = name, goldenMatches = matches });
        return matches ? 0 : 1;
    }

    private static void Snapshot(string phase, double operationMs, ASLScript? script = null,
        bool nativeInitialized = true, int? imageBytes = null, IReadOnlyList<ASLScript>? liveScripts = null)
    {
        long rss = Resident.Read();
        long managed = GC.GetTotalMemory(forceFullCollection: false);
        long allocated = GC.GetTotalAllocatedBytes(precise: true);
        GCMemoryInfo gc = GC.GetGCMemoryInfo();
        object? native = nativeInitialized ? Native(script, liveScripts) : null;
        Emit(new { kind = "memory-phase", phase, operationMs, rssBytes = rss,
            managedEstimatedBytes = managed, managedAllocatedTotalBytes = allocated,
            managedHeapBytesAtLastGc = gc.HeapSizeBytes,
            managedCommittedBytesAtLastGc = gc.TotalCommittedBytes,
            managedFragmentedBytesAtLastGc = gc.FragmentedBytes,
            hostGen0Collections = GC.CollectionCount(0), hostGen1Collections = GC.CollectionCount(1), hostGen2Collections = GC.CollectionCount(2),
            sourceLibraryLoaded = LibraryFlag("AreSourcesLoaded"), compilerLibraryLoaded = LibraryFlag("IsCompilerLoaded"),
            imageBytes, native });
    }

    // These diagnostic-only getters inspect Lazy.IsValueCreated; they never request the library.
    // Frozen runtimes without the getters report null rather than requiring a newer engine DLL.
    private static bool? LibraryFlag(string name) => typeof(ASLScript).Assembly
        .GetType("ASL.StandardLibrary")?
        .GetProperty(name, PrivateStatic)?.GetValue(null) as bool?;

    private static object Native(ASLScript? script, IReadOnlyList<ASLScript>? liveScripts)
    {
        // Read the frozen engine's existing structures; do not add counters to hot allocation paths.
        Type sweeper = typeof(ForgeStats).Assembly.GetType("ASL.Forge.Sweeper")!;
        var pages = (IEnumerable)sweeper.GetField("Pages", PrivateStatic)!.GetValue(null)!;
        int pageCount = 0;
        foreach (ICollection sizeClass in pages) pageCount += sizeClass.Count;
        int pageBytes = (int)sweeper.GetField("PageBytes", PrivateStatic)!.GetRawConstantValue()!;
        var large = (IEnumerable<(nint Block, long Bytes, long Room)>)sweeper.GetField("Large", PrivateStatic)!.GetValue(null)!;
        long largeBytes = 0, largeRoom = 0;
        foreach (var block in large) { largeBytes += block.Bytes; largeRoom += block.Room; }
        long kept = (long)sweeper.GetField("_largeKeptBytes", PrivateStatic)!.GetValue(null)!;
        long stackBytes = PointerCapacity(typeof(ForgeStack).GetField("_base", PrivateStatic)!.GetValue(null));
        long contextBytes = PointerCapacity(typeof(ForgeStack).GetField("_context", PrivateStatic)!.GetValue(null));
        object? module = null;
        if (script is ForgeScript forge)
        {
            var owned = (List<nint>)typeof(ForgeModule).GetField("_owned", PrivateInstance)!.GetValue(forge.Lowered)!;
            long usable = 0;
            foreach (nint block in owned) usable += checked((long)MallocSize((void*)block));
            int instructions = script.Module.Functions.Sum(forge.Lowered.CountOf);
            module = new { nativeBlockCount = owned.Count, nativeMallocUsableBytes = usable,
                functionMetadataCount = script.Module.Functions.Count,
                retainedBytecodeBlockCount = script.Module.Functions.Sum(f => f.Blocks.Count),
                retainedBytecodeInstructionCount = script.Module.Functions.Sum(f => f.Blocks.Sum(b => b.Instructions.Count)),
                loweredInstructionCount = instructions, instructionSizeBytes = sizeof(ForgeInstruction),
                loweredInstructionPayloadBytes = (long)instructions * sizeof(ForgeInstruction) };
        }
        long allModuleBytes = 0;
        if (liveScripts is not null)
            foreach (ASLScript live in liveScripts)
                foreach (nint block in (List<nint>)typeof(ForgeModule).GetField("_owned", PrivateInstance)!.GetValue(((ForgeScript)live).Lowered)!)
                    allModuleBytes += checked((long)MallocSize((void*)block));
        return new { forgeAllocatedTotalBytes = ForgeStats.AllocatedBytes,
            forgeAllocationCount = ForgeStats.Allocations, forgeLiveBytesAtLastCollection = ForgeStats.LiveBytes,
            forgeCollections = ForgeStats.Collections,
            sweeperSmallPageCount = pageCount, sweeperSmallPageReservedBytes = (long)pageCount * pageBytes,
            sweeperLargeRequestedBytes = largeBytes, sweeperLargeReservedBytes = largeRoom,
            sweeperCachedLargeBytes = kept, sweeperReservedBytes = (long)pageCount * pageBytes + largeRoom + kept,
            currentThreadStackMallocUsableBytes = stackBytes, currentThreadContextMallocUsableBytes = contextBytes,
            liveModuleCount = liveScripts?.Count, liveModulesMallocUsableBytes = liveScripts is null ? (long?)null : allModuleBytes,
            module };
    }

    private static long PointerCapacity(object? boxed)
    {
        void* pointer = boxed is null ? null : Pointer.Unbox(boxed);
        return pointer == null ? 0 : checked((long)MallocSize(pointer));
    }
    [DllImport("/usr/lib/libSystem.B.dylib", EntryPoint = "malloc_size")]
    private static extern nuint MallocSize(void* pointer);
    private static string Normalize(string text) => text.Replace("\r\n", "\n").TrimEnd('\r', '\n');
    private static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
    private static void Emit(object value) => Console.WriteLine(JsonSerializer.Serialize(value));
}
