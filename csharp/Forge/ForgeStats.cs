#nullable enable
namespace ASL.Forge;

/// <summary>What Forge's heap (Sweeper) has done, for a host that wants to watch it.</summary>
public static class ForgeStats
{
    /// <summary>Every byte scripts have allocated since the process started.</summary>
    public static long AllocatedBytes => Sweeper.Allocated;

    /// <summary>The number of script heap allocations; a contiguous struct array counts as one.</summary>
    public static long Allocations => Sweeper.Allocations;

    /// <summary>The bytes held after the last collection.</summary>
    public static long LiveBytes => Sweeper.Live;

    /// <summary>The most bytes held after any collection.</summary>
    public static long PeakLiveBytes => Sweeper.PeakLive;

    /// <summary>How many collections have run.</summary>
    public static int Collections => Sweeper.Collections;
}
