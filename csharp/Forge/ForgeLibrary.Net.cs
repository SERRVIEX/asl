#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;

namespace ASL.Forge;

/// <summary>Regex's and Uri's externs: regular expressions, and URLs taken apart.</summary>
internal static unsafe partial class ForgeLibrary
{
    // Compiled once a pattern; a runaway pattern stops after two seconds instead of holding the frame
    private static readonly ConcurrentDictionary<string, Regex> Patterns = new(StringComparer.Ordinal);

    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(2);

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> NetNamed(string name) => name switch
    {
        "System.Text.Regex.groupsIn" => &RegexGroupsIn,
        "System.Text.Regex.matches" => &RegexMatches,
        "System.Text.Regex.located" => &RegexLocated,
        "System.Text.Regex.locatedAll" => &RegexLocatedAll,
        "System.Text.Regex.replaced" => &RegexReplaced,

        "System.Net.Uri.parts" => &UriParts,
        "System.Net.Uri.joined" => &UriJoined,
        "System.Net.Uri.encode" => &UriEncode,
        "System.Net.Uri.decode" => &UriDecode,
        "System.Net.Uri.queryPairs" => &UriQueryPairs,
        _ => null,
    };

    // ---- Regex --------------------------------------------------------------------------------------------

    private static Regex? Pattern(ForgeInstruction* ip, ulong* f, int word, out ForgeInstruction* fault)
    {
        fault = null;
        string pattern = ForgeStrings.Span(Ref(f, word)).ToString();
        try
        {
            if (Patterns.Count > 512)
            {
                Patterns.Clear();
            }

            return Patterns.GetOrAdd(pattern, static p => new Regex(p, RegexOptions.CultureInvariant, Patience));
        }
        catch (ArgumentException bad)
        {
            fault = ForgeExceptions.Raise(ip, f, "System.ArgumentException", $"'{pattern}' is not a pattern: {bad.Message}");
            return null;
        }
    }

    private static ForgeInstruction* TooSlow(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.TimeoutException", "the pattern took too long to match");

    // How many groups a match has, the whole match included
    private static ForgeInstruction* RegexGroupsIn(ForgeInstruction* ip, ulong* f)
    {
        Regex? regex = Pattern(ip, f, ip->B, out ForgeInstruction* fault);
        return regex == null ? fault : Answer(ip, f, (long)regex.GetGroupNumbers().Length);
    }

    private static ForgeInstruction* RegexMatches(ForgeInstruction* ip, ulong* f)
    {
        Regex? regex = Pattern(ip, f, ip->B, out ForgeInstruction* fault);
        if (regex == null)
        {
            return fault;
        }

        try
        {
            return Answer(ip, f, regex.IsMatch(ForgeStrings.Span(Ref(f, ip->C))));
        }
        catch (RegexMatchTimeoutException)
        {
            return TooSlow(ip, f);
        }
    }

    // Where each UTF-16 unit of a text falls in code points, as the script counts positions (a pair's second unit with
    // its first, one past the end last); null when the text has no pairs, each unit then being a code point
    private static int[]? PointsAt(string text)
    {
        int i = 0;
        while (i + 1 < text.Length && !char.IsSurrogatePair(text[i], text[i + 1]))
        {
            i++;
        }

        if (i + 1 >= text.Length)
        {
            return null;
        }

        var at = new int[text.Length + 1];
        int point = 0;
        for (i = 0; i < text.Length; i++, point++)
        {
            at[i] = point;
            if (i + 1 < text.Length && char.IsSurrogatePair(text[i], text[i + 1]))
            {
                at[++i] = point;
            }
        }

        at[text.Length] = point;
        return at;
    }

    // Each group's start and length in code points (-1, 0 for one that took no part), the whole match first
    private static void Spans(Match match, int[]? points, List<int> into)
    {
        foreach (Group group in match.Groups)
        {
            if (!group.Success)
            {
                into.Add(-1);
                into.Add(0);
            }
            else if (points == null)
            {
                into.Add(group.Index);
                into.Add(group.Length);
            }
            else
            {
                into.Add(points[group.Index]);
                into.Add(points[group.Index + group.Length] - points[group.Index]);
            }
        }
    }

    // The first match at or after `from` (a code point), as spans; none for no match
    private static ForgeInstruction* RegexLocated(ForgeInstruction* ip, ulong* f)
    {
        Regex? regex = Pattern(ip, f, ip->B, out ForgeInstruction* fault);
        if (regex == null)
        {
            return fault;
        }

        string text = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        int[]? points = PointsAt(text);
        long from = (long)f[ip->D];
        var spans = new List<int>();
        try
        {
            int unit = points == null ? (int)Math.Clamp(from, -1, text.Length + 1L) : Array.IndexOf(points, (int)Math.Clamp(from, -1, int.MaxValue));
            if (from >= 0 && unit >= 0 && unit <= text.Length && regex.Match(text, unit) is { Success: true } match)
            {
                Spans(match, points, spans);
            }
        }
        catch (RegexMatchTimeoutException)
        {
            return TooSlow(ip, f);
        }

        return Answer(ip, f, (ulong)NewInts(f, spans.ToArray()));
    }

    // Every match, one after the other, as spans; an empty match moves on by one
    private static ForgeInstruction* RegexLocatedAll(ForgeInstruction* ip, ulong* f)
    {
        Regex? regex = Pattern(ip, f, ip->B, out ForgeInstruction* fault);
        if (regex == null)
        {
            return fault;
        }

        var spans = new List<int>();
        string text = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        int[]? points = PointsAt(text);
        try
        {
            foreach (Match match in regex.Matches(text))
            {
                Spans(match, points, spans);
            }
        }
        catch (RegexMatchTimeoutException)
        {
            return TooSlow(ip, f);
        }

        return Answer(ip, f, (ulong)NewInts(f, spans.ToArray()));
    }

    // Every match replaced by the text as it is (no `$1`)
    private static ForgeInstruction* RegexReplaced(ForgeInstruction* ip, ulong* f)
    {
        Regex? regex = Pattern(ip, f, ip->B, out ForgeInstruction* fault);
        if (regex == null)
        {
            return fault;
        }

        string with = ForgeStrings.Span(Ref(f, ip->D)).ToString();
        try
        {
            return Answer(ip, f, regex.Replace(ForgeStrings.Span(Ref(f, ip->C)).ToString(), _ => with));
        }
        catch (RegexMatchTimeoutException)
        {
            return TooSlow(ip, f);
        }
    }

    // ---- Uri ----------------------------------------------------------------------------------------------

    // scheme, host, port, path, query, fragment, and "ok" when it is a URL: the scheme up to `://`, the fragment after
    // `#` (never sent, whatever it looks like), the query after `?`, the path from the first `/`, a port after `:`
    // (0 to 65535; 443 for https, else 80, when none is written), an IPv6 host in its brackets. The scheme and the host
    // in lower case, as they compare
    private static ForgeInstruction* UriParts(ForgeInstruction* ip, ulong* f)
    {
        string rest = ForgeStrings.Span(Ref(f, ip->B)).ToString();
        string scheme = "", host = "", path = "/", query = "", fragment = "";
        int port = 0;
        bool ok = false;
        int at = rest.IndexOf("://", StringComparison.Ordinal);
        if (rest.Length > 0 && at >= 0)
        {
            scheme = rest[..at].ToLowerInvariant();
            rest = rest[(at + 3)..];
            int hash = rest.IndexOf('#');
            if (hash >= 0)
            {
                fragment = rest[(hash + 1)..];
                rest = rest[..hash];
            }

            int question = rest.IndexOf('?');
            if (question >= 0)
            {
                query = rest[(question + 1)..];
                rest = rest[..question];
            }

            int slash = rest.IndexOf('/');
            if (slash >= 0)
            {
                path = rest[slash..];
                rest = rest[..slash];
            }

            // An IPv6 host keeps its colons inside its brackets; the port is after them
            int close = rest.StartsWith('[') ? rest.IndexOf(']') : -1;
            int colon = rest.IndexOf(':', close < 0 ? 0 : close);
            bool portOk = !rest.StartsWith('[') || close > 0;
            if (colon >= 0)
            {
                portOk = portOk && int.TryParse(rest.AsSpan(colon + 1), System.Globalization.NumberStyles.None,
                    System.Globalization.CultureInfo.InvariantCulture, out port) && port <= 65535;
                rest = rest[..colon];
            }
            else
            {
                port = scheme == "https" ? 443 : 80;
            }

            if (portOk)
            {
                host = rest.ToLowerInvariant();
                ok = host.Length > 0;
            }
        }

        string[] parts = [scheme, host, port.ToString(System.Globalization.CultureInfo.InvariantCulture), path, query, fragment, ok ? "ok" : ""];
        return Answer(ip, f, (ulong)NewStrings(f, parts));
    }

    // scheme://host[:port]path[?query][#fragment], the port left out when it is the scheme's own
    private static ForgeInstruction* UriJoined(ForgeInstruction* ip, ulong* f)
    {
        ulong* parts = Ref(f, ip->B);
        if (parts == null)
        {
            return NoArray(ip, f);
        }

        string Part(int i) => i < (int)parts[1] ? ForgeStrings.Span((ulong*)parts[2 + i]).ToString() : "";
        string scheme = Part(0), host = Part(1), port = Part(2), path = Part(3), query = Part(4), fragment = Part(5);
        bool usual = (scheme == "https" && port == "443") || (scheme == "http" && port == "80");
        var text = new StringBuilder(scheme).Append("://").Append(host);
        if (!usual)
        {
            text.Append(':').Append(port);
        }

        text.Append(path);
        if (query.Length > 0)
        {
            text.Append('?').Append(query);
        }

        if (fragment.Length > 0)
        {
            text.Append('#').Append(fragment);
        }

        return Answer(ip, f, text.ToString());
    }

    // Percent-encoding of the UTF-8, the unreserved characters (letters, digits, - _ . ~) left as they are
    private static ForgeInstruction* UriEncode(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, System.Uri.EscapeDataString(ForgeStrings.Span(text).ToString()));
    }

    // `%xx` (UTF-8) and `+` (a space) undone
    private static ForgeInstruction* UriDecode(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, WebUtility.UrlDecode(ForgeStrings.Span(text).ToString()));
    }

    // `a=1&b=2` as decoded names and values, one after the other; a pair with no `=` has an empty value
    private static ForgeInstruction* UriQueryPairs(ForgeInstruction* ip, ulong* f)
    {
        var pairs = new List<string>();
        foreach (string pair in ForgeStrings.Span(Ref(f, ip->B)).ToString().Split('&'))
        {
            if (pair.Length == 0)
            {
                continue;
            }

            int equals = pair.IndexOf('=');
            pairs.Add(WebUtility.UrlDecode(equals < 0 ? pair : pair[..equals]));
            pairs.Add(equals < 0 ? "" : WebUtility.UrlDecode(pair[(equals + 1)..]));
        }

        return Answer(ip, f, (ulong)NewStrings(f, pairs));
    }
}
