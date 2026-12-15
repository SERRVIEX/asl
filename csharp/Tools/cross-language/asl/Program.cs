using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using ASL;
using ASL.Forge;

CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
string root = AppContext.BaseDirectory;
while (root.Length > 1 && !File.Exists(Path.Combine(root, "Tests", "ASL.Tests.csproj")))
    root = Path.GetDirectoryName(root.TrimEnd(Path.DirectorySeparatorChar)) ?? "/";
string corpus = Arg("--corpus", Path.Combine(root, "Tests", "corpus"));
string goldens = Arg("--goldens", Path.Combine(root, "Tests", "golden", "bench"));
string label = Arg("--label", "ASL");
string? only = Arg("--only", "");
string imagePath = Arg("--image", "");
string emitImagePath = Arg("--emit-image", "");
if (imagePath.Length != 0 && emitImagePath.Length != 0)
    throw new ArgumentException("--image and --emit-image are separate process modes");
if (emitImagePath.Length != 0)
    return MemoryPhases.EmitImage(corpus, only, emitImagePath);
if (imagePath.Length != 0)
{
    only = string.IsNullOrEmpty(only) ? Path.GetFileNameWithoutExtension(imagePath) : only;
    if (only.Contains(',')) throw new ArgumentException("--image accepts exactly one workload name");
}
int warmups = int.Parse(Arg("--warmups", "8"));
int iterations = int.Parse(Arg("--iterations", "3"));
if (args.Contains("--diagnostics"))
    return imagePath.Length == 0
        ? MemoryPhases.Run(corpus, goldens, only, args.Contains("--diagnostics-collect"))
        : MemoryPhases.RunImage(imagePath, goldens, only!, int.Parse(Arg("--copies", "1")), args.Contains("--diagnostics-collect"));
using var process = Process.GetCurrentProcess();
if (args.Contains("--probe"))
{
    Emit(new { kind = "probe", pid = Environment.ProcessId, rssBytes = Resident.Read(), dotnetWorkingSetBytes = process.WorkingSet64,
        cpuMilliseconds = process.TotalProcessorTime.TotalMilliseconds });
    return 0;
}

using var resident = new ResidentMonitor();
string dll = Path.Combine(AppContext.BaseDirectory, "ASL.dll");
Emit(new { kind = "environment", label, timestampUtc = DateTime.UtcNow, processId = Environment.ProcessId,
    runtime = RuntimeInformation.FrameworkDescription, os = RuntimeInformation.OSDescription,
    architecture = RuntimeInformation.ProcessArchitecture.ToString(), logicalProcessors = Environment.ProcessorCount,
    assemblySha256 = Hash(File.ReadAllBytes(dll)), warmups, iterations,
    inputMode = imagePath.Length == 0 ? "source-with-bootstrap" : "image-without-bootstrap",
    rssSource = "macOS proc_pidinfo(PROC_PIDTASKINFO).pti_resident_size", rssSampleIntervalMs = 0, externalSampler = "common run.py samples every10ms",
    cpuPercentMeaning = "100% is one fully occupied logical core; process CPU includes runtime threads; RSS sampler runs in parent process",
    memoryMeaning = "RSS is whole-process resident RAM; allocated-byte counters are allocation traffic, not RAM",
    corpus, goldens });

if (imagePath.Length == 0)
{
    resident.Reset();
    long startupStart = Stopwatch.GetTimestamp();
    using (ASLScript bootstrap = ASLScript.Forge("return 0;"))
    {
        bootstrap.Prepare();
        if (!Equals(bootstrap.Run(), 0)) throw new Exception("bootstrap failed");
    }
    Emit(new { kind = "startup", label, milliseconds = Stopwatch.GetElapsedTime(startupStart).TotalMilliseconds,
        rssBytes = Resident.Read(), sampledPeakRssBytes = resident.Peak });
}

string[] programs = string.IsNullOrEmpty(only)
    ? Directory.GetFiles(goldens, "*.txt").Select(Path.GetFileNameWithoutExtension).OfType<string>().Order(StringComparer.Ordinal).ToArray()
    : only.Split(',');
int failed = 0;
foreach (string name in programs)
{
    try
    {
        string path = Path.Combine(corpus, name + ".asl");
        string expectedPath = Path.Combine(goldens, name + ".txt");
        string expected = Normalize(File.ReadAllText(expectedPath));
        string? source = imagePath.Length == 0 ? File.ReadAllText(path) : null;
        long rssBeforeCompile = Resident.Read();
        resident.Reset();
        long compiling = Stopwatch.GetTimestamp();
        var options = new ASLOptions
        {
            FileName = name + ".asl", KeepBytecode = false, ApprovedDomains = ASLDomains.Any,
            MemoryLimit = 512L << 20, TimeLimit = TimeSpan.FromMinutes(2),
        };
        using ASLScript script = imagePath.Length == 0 ? ASLScript.Forge(source!, options)
            : ASLScript.Load(File.ReadAllBytes(imagePath), options);
        script.Prepare();
        double readyMs = Stopwatch.GetElapsedTime(compiling).TotalMilliseconds;
        long rssAfterCompile = Resident.Read(), compilePeak = resident.Peak;
        var functions = Metrics(script);
        var samples = new List<Sample>();
        for (int run = -warmups; run < iterations; run++)
        {
            Emit(new { kind = "begin", benchmark = name, iteration = run, warmup = run < 0 });
            resident.Reset();
            long rssStart = Resident.Read();
            process.Refresh();
            double cpuStart = process.TotalProcessorTime.TotalMilliseconds;
            long hostStart = GC.GetTotalAllocatedBytes(precise: true), forgeStart = ForgeStats.AllocatedBytes;
            int forgeCollectionsStart = ForgeStats.Collections;
            int gc0 = GC.CollectionCount(0), gc1 = GC.CollectionCount(1), gc2 = GC.CollectionCount(2);
            long start = Stopwatch.GetTimestamp();
            object? result = script.RunUntilSettled(script.Run());
            double wallMs = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
            long hostBytes = GC.GetTotalAllocatedBytes(precise: true) - hostStart;
            long forgeBytes = ForgeStats.AllocatedBytes - forgeStart;
            process.Refresh();
            double cpuMs = process.TotalProcessorTime.TotalMilliseconds - cpuStart;
            long rssEnd = Resident.Read(), peak = Math.Max(resident.Peak, Math.Max(rssStart, rssEnd));
            string actual = Normalize(result as string ?? result?.ToString() ?? string.Empty);
            if (actual != expected) throw new Exception($"{name} {(run < 0 ? "warmup" : "timed")} run {run}: expected '{expected}', got '{actual}'");
            var sample = new Sample(run, run < 0, wallMs, cpuMs, cpuMs / wallMs * 100, rssStart, rssEnd, peak,
                hostBytes, forgeBytes, ForgeStats.LiveBytes, ForgeStats.Collections - forgeCollectionsStart,
                GC.CollectionCount(0) - gc0, GC.CollectionCount(1) - gc1, GC.CollectionCount(2) - gc2, true);
            samples.Add(sample);
            Emit(new { kind = "sample", label, benchmark = name, sample });
        }

        Sample[] timed = samples.Where(s => !s.Warmup).ToArray();
        Emit(new { kind = "benchmark", label, benchmark = name, passed = true,
            sourceSha256 = File.Exists(path) ? Hash(File.ReadAllBytes(path)) : null,
            imageSha256 = imagePath.Length == 0 ? null : Hash(File.ReadAllBytes(imagePath)),
            goldenSha256 = Hash(File.ReadAllBytes(expectedPath)),
            compileAndPrepareMs = readyMs, rssBeforeCompileBytes = rssBeforeCompile, rssAfterCompileBytes = rssAfterCompile,
            compileSampledPeakRssBytes = compilePeak, functionCount = functions.Count,
            totalFunctionFrameWords = functions.Sum(f => f.FrameWords), totalLoweredInstructions = functions.Sum(f => f.Instructions),
            functions, medianWallMs = Median(timed.Select(s => s.WallMs)), minWallMs = timed.Min(s => s.WallMs), maxWallMs = timed.Max(s => s.WallMs),
            medianCpuMs = Median(timed.Select(s => s.CpuMs)), medianCpuPercent = Median(timed.Select(s => s.CpuPercent)),
            medianPeakRssBytes = Median(timed.Select(s => (double)s.SampledPeakRssBytes)), peakRssBytes = timed.Max(s => s.SampledPeakRssBytes),
            medianHostAllocatedBytes = Median(timed.Select(s => (double)s.HostAllocatedBytes)),
            medianForgeAllocatedBytes = Median(timed.Select(s => (double)s.ForgeAllocatedBytes)), samples });
    }
    catch (Exception error)
    {
        failed++;
        Emit(new { kind = "failure", label, benchmark = name, error = error.ToString() });
    }
}
Emit(new { kind = "complete", label, total = programs.Length, passed = programs.Length - failed, failed });
return failed == 0 ? 0 : 1;

string Arg(string flag, string fallback)
{
    int at = Array.IndexOf(args, flag);
    return at >= 0 && at + 1 < args.Length ? args[at + 1] : fallback;
}
static string Normalize(string text) => text.Replace("\r\n", "\n").TrimEnd('\r', '\n');
static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
static void Emit(object value) => Console.WriteLine(JsonSerializer.Serialize(value, new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.CamelCase }));
static double Median(IEnumerable<double> values)
{
    double[] ordered = values.Order().ToArray();
    return ordered.Length % 2 == 0 ? (ordered[ordered.Length / 2 - 1] + ordered[ordered.Length / 2]) / 2 : ordered[ordered.Length / 2];
}
static unsafe List<FunctionMetric> Metrics(ASLScript script)
{
    var module = ((ForgeScript)script).Lowered;
    var metrics = new List<FunctionMetric>();
    foreach (var function in script.Module.Functions.Where(f => f.Symbol?.File is { } file && script.IsScriptFile(file.Name)))
    {
        ForgeCallee* callee = module.Prepare(function, out string? why);
        if (callee == null) throw new Exception($"Cannot lower {function.Name}: {why}");
        metrics.Add(new FunctionMetric(function.Name, callee->FrameWords, module.CountOf(function)));
    }
    return metrics;
}
record FunctionMetric(string Name, int FrameWords, int Instructions);
record Sample(int Iteration, bool Warmup, double WallMs, double CpuMs, double CpuPercent,
    long RssStartBytes, long RssEndBytes, long SampledPeakRssBytes, long HostAllocatedBytes,
    long ForgeAllocatedBytes, long ForgeLiveAfterLastCollectionBytes, int ForgeCollections,
    int HostGen0Collections, int HostGen1Collections, int HostGen2Collections, bool GoldenMatches);

// The common parent runner samples process RSS every10ms, outside the measured process.
// These endpoints are retained when this harness runs on its own.
sealed class ResidentMonitor : IDisposable
{
    public long Peak => Resident.Read();
    public void Reset() { }
    public void Dispose() { }
}
static unsafe class Resident
{
    // Installed Apple SDK sys/proc_info.h: PROC_PIDTASKINFO=4, proc_taskinfo is 6 uint64 + 12 int32.
    [StructLayout(LayoutKind.Sequential)]
    private struct TaskInfo
    {
        public ulong VirtualSize, ResidentSize, TotalUser, TotalSystem, ThreadsUser, ThreadsSystem;
        public int Policy, Faults, Pageins, CowFaults, MessagesSent, MessagesReceived, SyscallsMach, SyscallsUnix, Csw, Threadnum, Numrunning, Priority;
    }
    [DllImport("/usr/lib/libproc.dylib", EntryPoint = "proc_pidinfo")]
    private static extern int PidInfo(int pid, int flavor, ulong arg, TaskInfo* buffer, int bufferSize);
    public static long Read()
    {
        TaskInfo info = default;
        int bytes = PidInfo(Environment.ProcessId, 4, 0, &info, sizeof(TaskInfo));
        if (bytes != sizeof(TaskInfo)) throw new InvalidOperationException($"proc_pidinfo returned {bytes} bytes");
        return checked((long)info.ResidentSize);
    }
}
