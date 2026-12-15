#nullable enable
using System;
using System.Threading;

namespace ASL;

using System.Diagnostics;

/// <summary>
/// Watches a run's memory and kills it the moment it passes a ceiling.
/// </summary>
/// <remarks>
/// <para>
/// An interpreter that leaks does not slow down — it climbs, steadily, until the machine starts
/// swapping and then stops responding. By the time that is obvious from the outside the only way
/// out is a hard reset, and whatever the benchmark was going to report is lost anyway.
/// </para>
/// <para>
/// So this treats crossing the ceiling as a defect rather than as a resource problem: it prints
/// what the run had reached, and exits. Not an exception — an exception unwinds, runs finalizers
/// and can itself allocate, all while the machine is already in trouble. The process ends.
/// </para>
/// <para>
/// The default ceiling is one gigabyte. No ASL program in the corpus comes near it; anything that
/// does is climbing rather than using.
/// </para>
/// </remarks>
public sealed class MemoryGuard : IDisposable
{
    private readonly Timer _timer;
    private readonly long _ceilingBytes;
    private readonly Func<string>? _describe;
    private long _peakBytes;

    /// <summary>The largest working set seen so far, in bytes.</summary>
    public long PeakBytes => Interlocked.Read(ref _peakBytes);

    /// <summary>The largest working set seen so far, in megabytes.</summary>
    public double PeakMegabytes => PeakBytes / (double)(1 << 20);

    /// <summary>The current working set, in bytes.</summary>
    /// <remarks>
    /// The working set rather than the managed heap. A leak in an interpreter is as likely to be in
    /// a native buffer, a pinned handle or an unbounded cache as in a reachable object graph, and
    /// only the process-wide number sees all of them.
    /// </remarks>
    public static long CurrentBytes
    {
        get
        {
            using var process = Process.GetCurrentProcess();
            process.Refresh();
            return process.WorkingSet64;
        }
    }

    /// <summary>Starts watching.</summary>
    /// <param name="ceilingBytes">The limit, in bytes.</param>
    /// <param name="describe">
    /// Called when the ceiling is crossed, to report what the run had got to — an iteration count,
    /// the current source line. Whatever makes the failure attributable.
    /// </param>
    /// <param name="samplePeriod">How often to look, in milliseconds.</param>
    public MemoryGuard(long ceilingBytes = 1L << 30, Func<string>? describe = null, int samplePeriod = 50)
    {
        _ceilingBytes = ceilingBytes;
        _describe = describe;
        _timer = new Timer(Sample, null, 0, samplePeriod);
    }

    /// <summary>Stops watching.</summary>
    public void Dispose() => _timer.Dispose();

    /// <summary>Takes one reading, and ends the process if it is over the ceiling.</summary>
    public void Check() => Sample(null);

    private void Sample(object? _)
    {
        long current = CurrentBytes;

        long peak = Interlocked.Read(ref _peakBytes);
        while (current > peak && Interlocked.CompareExchange(ref _peakBytes, current, peak) != peak)
        {
            peak = Interlocked.Read(ref _peakBytes);
        }

        if (current <= _ceilingBytes)
        {
            return;
        }

        Console.Error.WriteLine();
        Console.Error.WriteLine($"MEMORY CEILING CROSSED: {current / (double)(1 << 20):N0} MB "
            + $"exceeds {_ceilingBytes / (double)(1 << 20):N0} MB");

        if (_describe is not null)
        {
            try
            {
                Console.Error.WriteLine($"  reached: {_describe()}");
            }
            catch (Exception e)
            {
                Console.Error.WriteLine($"  reached: unavailable ({e.GetType().Name})");
            }
        }

        Console.Error.WriteLine("  treating this as a leak, not as a slow run, and stopping now.");
        Console.Error.Flush();

        // Exit rather than throw. An exception unwinds, runs finalizers and allocates on the way —
        // all while the machine is already short of memory.
        Environment.Exit(2);
    }
}
