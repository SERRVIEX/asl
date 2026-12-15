#nullable enable
using System;
using System.Threading;

namespace ASL;

using ASL.Image;

/// <summary>A compiled file read, verified and linked (<see cref="ASLScript.Link"/>), not yet loaded: what a host
/// prepares on a worker. It loads once (<see cref="ASLScript.Load(ASLLinkedFile, ASLOptions?)"/>); one never loaded
/// is disposed, which lets go of what linking put in the library's shared tables.</summary>
public sealed class ASLLinkedFile : IDisposable
{
    private ASLXLinked? _linked;

    internal ASLLinkedFile(ASLXLinked linked) => _linked = linked;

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

    // What it holds, once: the load takes it
    internal ASLXLinked Take() =>
        Interlocked.Exchange(ref _linked, null) ?? throw new InvalidOperationException("the linked file was loaded or disposed already");
}
