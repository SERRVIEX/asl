#nullable enable
using System;
using System.Linq;
using System.Threading;

namespace ASL;

using ASL.Image;

/// <summary>A compiled file read, verified and linked (<see cref="ASLScript.Link"/>), not yet loaded: what a host
/// prepares on a worker. It loads once (<see cref="ASLScript.Load(ASLLinkedFile, ASLOptions?)"/>); one never loaded
/// is disposed, which lets go of what linking put in the library's shared tables.</summary>
public sealed class ASLLinkedFile : IDisposable
{
    private ASLXLinked? _linked;
    private readonly ASLXHost? _policy;

    internal ASLLinkedFile(byte[] image, ASLXHost? host)
    {
        // A worker can finish linking long before the host loads the script. Validate the
        // same snapshot we retain, even when the host supplies mutable lists.
        if (host is not null)
        {
            _policy = new ASLXHost
            {
                Name = host.Name,
                Natives = host.Natives?.ToArray(),
                Refused = host.Refused.ToArray(),
            };
        }

        _linked = ASLX.Link(image, _policy);
    }

    /// <summary>Whether it can still be loaded (not loaded, not disposed).</summary>
    public bool Ready => Volatile.Read(ref _linked) is not null;

    /// <summary>Lets go of it unless it was loaded.</summary>
    public void Dispose()
    {
        if (Interlocked.Exchange(ref _linked, null) is { } linked)
        {
            ASLX.Forget(linked.Compilation);
        }
    }

    internal ASLXLinked Take(ASLXHost? host)
    {
        var linked = Interlocked.Exchange(ref _linked, null)
            ?? throw new InvalidOperationException("the linked file was loaded or disposed already");
        if (host is null || Matches(host)) return linked;

        ASLX.Forget(linked.Compilation);
        throw new ASLXException("host permissions changed after linking, link the file again for this host");
    }

    // Order and diagnostic wording are immaterial. An explicit empty list grants no
    // host natives, whereas a missing list imposes no native allowlist.
    private bool Matches(ASLXHost host)
    {
        if (_policy?.Natives is { } natives)
        {
            if (host.Natives is null || !natives.ToHashSet().SetEquals(host.Natives)) return false;
        }
        else if (host.Natives is not null) return false;

        if (_policy is null || _policy.Refused.Count == 0) return host.Refused.Count == 0;
        return _policy.Refused.Select(r => r.Name).ToHashSet(StringComparer.Ordinal)
            .SetEquals(host.Refused.Select(r => r.Name));
    }
}
