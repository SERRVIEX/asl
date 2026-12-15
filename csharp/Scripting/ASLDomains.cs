#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

/// <summary>The domains a script's <c>fetch</c> may reach.</summary>
/// <remarks>
/// <para>
/// The network is on for every script, and a request goes out only to a host on its list: anything
/// else, and every redirect that leads anywhere else, is refused and the fetch rejects saying which
/// host it was. The list is the host program's to write — ASL keeps none of its own.
/// </para>
/// <para>
/// An entry is a host name: <c>api.example.com</c> is that host only, <c>*.example.com</c> any host
/// under it (not <c>example.com</c> itself: list both for both), <c>*</c> any host at all. Case does
/// not matter; a scheme, a port or a path written in one is ignored. Only <c>http</c> and <c>https</c>
/// are ever fetched.
/// </para>
/// </remarks>
public sealed class ASLDomains
{
    private readonly object _guard = new();
    private string[] _entries;

    /// <summary>A list that lets nothing through.</summary>
    public static ASLDomains None => new();

    /// <summary>A list that lets every host through: for a tool on a developer's machine, not a game.</summary>
    public static ASLDomains Any => new("*");

    /// <summary>What it holds.</summary>
    public IReadOnlyList<string> Entries
    {
        get
        {
            lock (_guard)
            {
                return _entries;
            }
        }
    }

    /// <summary>A list holding these.</summary>
    /// <param name="entries">Host names, <c>*.</c> patterns, or <c>*</c>.</param>
    public ASLDomains(params string[] entries) => _entries = [.. Clean(entries)];

    /// <summary>Adds entries.</summary>
    /// <returns>This list, to add more.</returns>
    public ASLDomains Approve(params string[] entries)
    {
        lock (_guard)
        {
            _entries = [.. _entries.Concat(Clean(entries)).Distinct()];
        }

        return this;
    }

    /// <summary>Takes entries off.</summary>
    /// <returns>This list.</returns>
    public ASLDomains Revoke(params string[] entries)
    {
        HashSet<string> gone = [.. Clean(entries)];
        lock (_guard)
        {
            _entries = [.. _entries.Where(e => !gone.Contains(e))];
        }

        return this;
    }

    /// <summary>Takes every entry off.</summary>
    public void Clear()
    {
        lock (_guard)
        {
            _entries = [];
        }
    }

    /// <summary>Whether a script may fetch this address: http or https, its host on the list.</summary>
    public bool Allows(Uri address)
        => address.IsAbsoluteUri
            && (address.Scheme == Uri.UriSchemeHttp || address.Scheme == Uri.UriSchemeHttps)
            && AllowsHost(address.IdnHost);

    /// <summary>Whether a host name is on the list.</summary>
    public bool AllowsHost(string host)
    {
        host = host.Trim().TrimEnd('.').ToLowerInvariant();
        foreach (string entry in Entries)
        {
            if (entry == "*" || entry == host
                || (entry.StartsWith("*.", StringComparison.Ordinal) && host.EndsWith(entry[1..], StringComparison.Ordinal)))
            {
                return true;
            }
        }

        return false;
    }

    // `https://Api.Example.com:443/x` is `api.example.com`: an entry names a host and nothing more
    private static IEnumerable<string> Clean(IEnumerable<string> entries)
    {
        foreach (string written in entries)
        {
            string entry = written.Trim().ToLowerInvariant();
            int scheme = entry.IndexOf("://", StringComparison.Ordinal);
            if (scheme >= 0)
            {
                entry = entry[(scheme + 3)..];
            }

            int end = entry.IndexOfAny(['/', ':', '?', '#']);
            if (end >= 0)
            {
                entry = entry[..end];
            }

            entry = entry.TrimEnd('.');
            if (entry.Length > 0)
            {
                yield return entry;
            }
        }
    }
}
