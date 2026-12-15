using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Web.Script.Serialization;
using CrossLanguage;

CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
var workloads = new Dictionary<string, Func<string>>(StringComparer.Ordinal)
{
    ["benchmark"] = Benchmark.Run, ["binarytrees"] = BinaryTrees.Run,
    ["bulkcopy"] = Bulk.Copy, ["bulkfill"] = Bulk.Fill,
    ["dispatch"] = Dispatch.Run, ["dynamiclookup"] = DynamicLookup.Run,
    ["mandelbrot"] = Mandelbrot.Run, ["nbody"] = NBody.Run,
    ["nqueens"] = NQueens.Run, ["properties"] = Properties.Run,
    ["sort"] = Sort.Run, ["stress"] = Stress.Run,
    ["structstorage"] = StructStorage.Run, ["wordcount"] = WordCount.Run,
};
if (args.Contains("--list"))
{
    Console.WriteLine(string.Join("\n", workloads.Keys));
    return 0;
}
bool check = args.Contains("--check");
int warmups = check ? 0 : int.Parse(Arg("--warmups", "1"));
int iterations = check ? 1 : int.Parse(Arg("--iterations", "3"));
if (warmups < 0 || iterations < 1) throw new ArgumentException("warmups must be nonnegative and iterations positive");
string goldens = Arg("--goldens", FindGoldens());
string selected = Arg("--only", "");
string[] names = selected.Length == 0 ? workloads.Keys.ToArray() : selected.Split(',');
Type monoRuntime = typeof(object).Assembly.GetType("Mono.Runtime")
    ?? throw new InvalidOperationException("This executable must run with Mono --interp");
string monoVersion = (string)monoRuntime.GetMethod("GetDisplayName", BindingFlags.NonPublic | BindingFlags.Static)!.Invoke(null, null)!;
Emit(new
{
    kind = "environment", language = "csharp", runtimeVersion = "Mono " + monoVersion,
    runtimeFlavor = "mono", executionMode = "mono-interpreter", jitEnabled = false,
    runtimeArguments = new[] { "--interp" },
    timestampUtc = DateTime.UtcNow.ToString("O"), processId = Measurement.ProcessId, warmups, iterations,
    architecture = IntPtr.Size == 8 ? "64-bit" : "32-bit", os = Environment.OSVersion.ToString(),
    assemblySha256 = Hash(File.ReadAllBytes(typeof(Measurement).Assembly.Location)),
    rssSource = "proc_pidinfo(PROC_PIDTASKINFO).pti_resident_size",
    peakSource = "endpoint maximum; coordinator attaches externally sampled peak",
    cpuPercentMeaning = "100% means one fully occupied logical CPU; includes process runtime threads",
    memoryMeaning = "RSS is whole-process resident RAM",
});

int passed = 0, failed = 0;
foreach (string name in names)
{
    try
    {
        if (!workloads.TryGetValue(name, out Func<string>? run)) throw new ArgumentException("Unknown benchmark: " + name);
        string goldenPath = Path.Combine(goldens, name + ".txt");
        string expected = Normalize(File.ReadAllText(goldenPath));
        for (int iteration = -warmups; iteration < iterations; iteration++)
        {
            bool warmup = iteration < 0;
            Emit(new { kind = "begin", benchmark = name, iteration, warmup });
            int gc0 = GC.CollectionCount(0), gc1 = GC.CollectionCount(1), gc2 = GC.CollectionCount(2);
            Measurement before = Measurement.Read();
            long start = Stopwatch.GetTimestamp();
            string output = run();
            double wallMs = (Stopwatch.GetTimestamp() - start) * 1000.0 / Stopwatch.Frequency;
            Measurement after = Measurement.Read();
            double cpuMs = after.CpuMs - before.CpuMs;
            string actual = Normalize(output);
            if (actual != expected) throw new InvalidOperationException($"Golden mismatch for {name}: expected '{expected}', got '{actual}'");
            Emit(new
            {
                kind = "sample", benchmark = name,
                sample = new
                {
                    iteration, warmup, wallMs, cpuMs, cpuPercent = cpuMs / wallMs * 100,
                    rssStartBytes = before.RssBytes, rssEndBytes = after.RssBytes,
                    sampledPeakRssBytes = Math.Max(before.RssBytes, after.RssBytes), goldenMatches = true,
                    hostGen0Collections = GC.CollectionCount(0) - gc0,
                    hostGen1Collections = GC.CollectionCount(1) - gc1,
                    hostGen2Collections = GC.CollectionCount(2) - gc2,
                },
            });
        }
        string sourcePath = Path.GetFullPath(Path.Combine(goldens, "../../corpus", name + ".asl"));
        Emit(new
        {
            kind = "benchmark", language = "csharp", benchmark = name, passed = true,
            sourceSha256 = File.Exists(sourcePath) ? Hash(File.ReadAllBytes(sourcePath)) : null,
            goldenSha256 = Hash(File.ReadAllBytes(goldenPath)),
        });
        passed++;
    }
    catch (Exception error)
    {
        failed++;
        Emit(new { kind = "failure", benchmark = name, error = error.ToString() });
    }
}
Emit(new { kind = "complete", passed, failed });
return failed == 0 ? 0 : 1;

string Arg(string flag, string fallback)
{
    int at = Array.IndexOf(args, flag);
    return at >= 0 && at + 1 < args.Length ? args[at + 1] : fallback;
}
static string Normalize(string value) => value.Replace("\r\n", "\n").TrimEnd('\r', '\n');
static string Hash(byte[] bytes)
{
    using SHA256 algorithm = SHA256.Create();
    return BitConverter.ToString(algorithm.ComputeHash(bytes)).Replace("-", "").ToLowerInvariant();
}
static void Emit(object value) => Console.WriteLine(new JavaScriptSerializer().Serialize(value));
static string FindGoldens()
{
    foreach (string root in new[] { Environment.CurrentDirectory, AppContext.BaseDirectory })
        for (DirectoryInfo? directory = new(root); directory is not null; directory = directory.Parent)
            foreach (string relative in new[] { "csharp/Tests/golden/bench", "Tests/golden/bench" })
            {
                string path = Path.Combine(directory.FullName, relative);
                if (Directory.Exists(path)) return path;
            }
    return "csharp/Tests/golden/bench";
}

readonly struct Measurement
{
    public static readonly int ProcessId = Process.GetCurrentProcess().Id;
    public readonly long RssBytes;
    public readonly double CpuMs;
    public Measurement(long rssBytes, double cpuMs) { RssBytes = rssBytes; CpuMs = cpuMs; }
    public static Measurement Read() => MacMeasurement.Read();
}

static unsafe class MacMeasurement
{
    private static readonly double TickMilliseconds = GetTickMilliseconds();
    // Apple sys/proc_info.h: PROC_PIDTASKINFO=4; six uint64 and twelve int32.
    [StructLayout(LayoutKind.Sequential)]
    private struct TaskInfo
    {
        public ulong VirtualSize, ResidentSize, TotalUser, TotalSystem, ThreadsUser, ThreadsSystem;
        public int Policy, Faults, Pageins, CowFaults, MessagesSent, MessagesReceived, SyscallsMach, SyscallsUnix,
            Csw, Threadnum, Numrunning, Priority;
    }
    [DllImport("/usr/lib/libproc.dylib", EntryPoint = "proc_pidinfo")]
    private static extern int PidInfo(int pid, int flavor, ulong arg, TaskInfo* buffer, int bufferSize);
    [StructLayout(LayoutKind.Sequential)]
    private struct Timebase { public uint Numerator, Denominator; }
    [DllImport("/usr/lib/libSystem.B.dylib", EntryPoint = "mach_timebase_info")]
    private static extern int TimebaseInfo(out Timebase info);
    private static double GetTickMilliseconds()
    {
        if (TimebaseInfo(out Timebase info) != 0 || info.Denominator == 0)
            throw new InvalidOperationException("mach_timebase_info failed");
        return (double)info.Numerator / info.Denominator / 1_000_000.0;
    }
    public static Measurement Read()
    {
        TaskInfo info = default;
        int bytes = PidInfo(Measurement.ProcessId, 4, 0, &info, sizeof(TaskInfo));
        if (bytes != sizeof(TaskInfo)) throw new InvalidOperationException($"proc_pidinfo returned {bytes} bytes");
        return new(checked((long)info.ResidentSize), (info.TotalUser + info.TotalSystem) * TickMilliseconds);
    }
}
