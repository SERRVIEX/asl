#nullable enable
namespace ASL.Forge;

/// <summary>The host's half of a script's event loop (<c>System.EventLoop</c> in the library).</summary>
/// <remarks>
/// <para>
/// The loop itself is ASL: its queue of microtasks, its timers, the promises they settle. What it cannot
/// do is run itself, because nothing runs script code but a call from the host. So the library calls
/// <c>EventLoop.wake()</c> when it has something queued, which marks the script here, and once the
/// host's outermost call into that script returns its microtasks are drained, before the host hears
/// back. Timers are the host's to run, once a frame: <see cref="ASLScript.RunEventLoop"/>.
/// </para>
/// <para>
/// One thread: nothing here starts one, and a script never waits.
/// </para>
/// </remarks>
internal static unsafe class ForgeEventLoop
{
    private const int PageShift = 8;
    private const int PageSize = 1 << PageShift;
    private const int PageMask = PageSize - 1;
    private sealed class OwnerPage
    {
        public readonly bool[] Woken = new bool[PageSize];
        public readonly nint[] Drains = new nint[PageSize];
    }

    // Even a script without an event loop calls Forget when its owner is recycled. Only scripts
    // registering a drain or waking their loop need storage beyond this small directory.
    private static readonly OwnerPage?[] Pages = new OwnerPage?[(ForgeLimits.MostOwners + 1) / PageSize];

    internal static int AllocatedPages
    {
        get
        {
            int count = 0;
            foreach (OwnerPage? page in Pages) if (page is not null) count++;
            return count;
        }
    }

    private static OwnerPage EnsurePage(int owner)
        => Pages[owner >> PageShift] ??= new OwnerPage();

    /// <summary>The script's <c>EventLoop.drain</c>, for when its loop has work.</summary>
    public static void Register(int owner, ForgeCallee* drain)
    {
        OwnerPage page = EnsurePage(owner);
        int index = owner & PageMask;
        page.Drains[index] = (nint)drain;
        page.Woken[index] = false;
    }

    /// <summary>The script is gone: its owner number may be another's next.</summary>
    public static void Forget(int owner)
    {
        if (Pages[owner >> PageShift] is not { } page) return;
        int index = owner & PageMask;
        page.Drains[index] = 0;
        page.Woken[index] = false;
    }

    // EventLoop.wake(): the script that called it has microtasks to drain
    public static ForgeInstruction* Wake(ForgeInstruction* ip, ulong* f)
    {
        int owner = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Owner;
        EnsurePage(owner).Woken[owner & PageMask] = true;
        return ip + 1;
    }

    /// <summary>Whether the script has woken its loop since it was last drained.</summary>
    public static bool Waiting(int owner)
        => Pages[owner >> PageShift] is { } page
            && page.Woken[owner & PageMask] && page.Drains[owner & PageMask] != 0;

    /// <summary>Drains the script's microtasks, the ones they queue too; what a microtask throws the
    /// library reports, so only a limit comes out of here.</summary>
    public static void Drain(int owner)
    {
        if (Pages[owner >> PageShift] is not { } page) return;
        int index = owner & PageMask;
        while (page.Woken[index] && page.Drains[index] != 0)
        {
            page.Woken[index] = false;
            ulong* thrown = ForgeCalls.Invoke((ForgeCallee*)page.Drains[index], [], out _);
            if (thrown != null)
            {
                throw ASLException.Of(thrown, owner: owner);
            }
        }
    }
}
