#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace ASL.Image;

/// <summary>
/// What a host offers programs, and what it refuses them: the declaration files compiled with every program (its API),
/// the natives it provides (by qualified name, with their signatures), and the names a program may not use. A program
/// compiled against it and loaded by it can reach only what its import table names and this profile allows: the
/// sandbox. The same description is a file (<c>api.json</c>), so programs compile without the host running.
/// </summary>
public sealed class ASLXHost
{
    /// <summary>The format of the description file.</summary>
    public const string FileFormat = "asl-host-api/1";

    /// <summary>What to call the host in errors.</summary>
    public string Name { get; init; } = "this host";

    /// <summary>The declaration files compiled with every program (the host's API in ASL: its types and externs).</summary>
    public IReadOnlyList<SourceFile> Sources { get; init; } = [];

    /// <summary>The natives the host provides: each one's qualified name and signature (<c>Game.Players.setGlow(int, int): void</c>;
    /// overloads are entries of their own); null when the host does not say, and any extern its declarations make is
    /// taken as provided.</summary>
    public IReadOnlyList<(string Name, string Signature)>? Natives { get; init; }

    /// <summary>Refused names (a module, a type, a function, or anything under it) and why.</summary>
    public IReadOnlyList<(string Name, string Why)> Refused { get; init; } = [];

    /// <summary>A host's profile made from its declaration files: the natives are every extern they declare.</summary>
    /// <param name="name">What to call the host in errors.</param>
    /// <param name="sources">Its declaration files.</param>
    /// <param name="refused">What it refuses programs, and why.</param>
    /// <exception cref="ASLCompileException">The declarations do not compile.</exception>
    public static ASLXHost Describe(string name, IReadOnlyList<SourceFile> sources, IReadOnlyList<(string Name, string Why)>? refused = null)
        => new() { Name = name, Sources = sources, Natives = ASLScript.NativesOf(sources), Refused = refused ?? [] };

    /// <summary>Why a qualified name is refused, or null when programs may use it.</summary>
    public string? Why(string qualifiedName)
    {
        string name = WithoutHolders(qualifiedName ?? string.Empty);
        foreach ((string refused, string why) in Refused)
        {
            if (name == refused || name.StartsWith(refused + ".", StringComparison.Ordinal)) return why;
        }

        return null;
    }

    // `System.$file$Fetch.fetch` is `System.fetch` as it is written
    internal static string WithoutHolders(string name)
    {
        int at;
        while ((at = name.IndexOf("$file$", StringComparison.Ordinal)) >= 0)
        {
            int end = name.IndexOf('.', at);
            name = end < 0 ? name[..Math.Max(0, at - 1)] : name[..at] + name[(end + 1)..];
        }

        return name;
    }

    /// <summary>The description as JSON: what <c>aslc --host-api</c> reads.</summary>
    public string ToJSON()
    {
        var root = new JsonObject
        {
            ["format"] = FileFormat,
            ["name"] = Name,
            ["sources"] = new JsonArray([.. Sources.Select(s => (JsonNode)new JsonObject { ["name"] = s.Name, ["text"] = s.Text })]),
            ["natives"] = Natives is null ? null : new JsonArray([.. Natives.OrderBy(n => n.Signature, StringComparer.Ordinal)
                .Select(n => (JsonNode)new JsonObject { ["name"] = n.Name, ["signature"] = n.Signature })]),
            ["refused"] = new JsonArray([.. Refused.Select(r => (JsonNode)new JsonObject { ["name"] = r.Name, ["why"] = r.Why })]),
        };
        return root.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";
    }

    /// <summary>A description read from JSON.</summary>
    /// <exception cref="FormatException">It is not one.</exception>
    public static ASLXHost FromJSON(string json)
    {
        JsonNode? root;
        try
        {
            root = JsonNode.Parse(json);
        }
        catch (JsonException e)
        {
            throw new FormatException($"the host API is not JSON: {e.Message}", e);
        }

        if (root is not JsonObject top || (string?)top["format"] != FileFormat)
        {
            throw new FormatException($"the host API is not an '{FileFormat}' description");
        }

        var sources = new List<SourceFile>();
        foreach (JsonNode? source in top["sources"]?.AsArray() ?? [])
        {
            sources.Add(new SourceFile((string?)source?["name"] ?? "api.asl", (string?)source?["text"] ?? string.Empty));
        }

        // Only a missing or explicit null native list means the host makes no
        // declaration. A malformed policy must never silently lose restrictions.
        static string Required(JsonNode? entry, string key, string path)
        {
            if (entry is not JsonObject obj || obj[key] is not JsonValue value ||
                !value.TryGetValue<string>(out var text) || string.IsNullOrWhiteSpace(text) || text != text.Trim())
                throw new FormatException($"the host API's {path}.{key} must be a nonempty string without surrounding whitespace");
            return text;
        }

        List<(string, string)>? natives = null;
        if (top["natives"] is { } declarations)
        {
            if (declarations is not JsonArray list) throw new FormatException("the host API's natives must be an array or null");
            natives = new(list.Count);
            for (int i = 0; i < list.Count; i++)
            {
                string path = $"natives[{i}]";
                natives.Add((Required(list[i], "name", path), Required(list[i], "signature", path)));
            }
        }

        var refused = new List<(string, string)>();
        if (top.TryGetPropertyValue("refused", out var restrictions))
        {
            if (restrictions is not JsonArray entries) throw new FormatException("the host API's refused must be an array");
            for (int i = 0; i < entries.Count; i++)
            {
                string name = Required(entries[i], "name", $"refused[{i}]");
                string why = "refused by the host";
                if (entries[i] is JsonObject entry && entry.TryGetPropertyValue("why", out var reason))
                {
                    if (reason is not JsonValue value || !value.TryGetValue<string>(out var message))
                        throw new FormatException($"the host API's refused[{i}].why must be a string");
                    why = message;
                }
                refused.Add((name, why));
            }
        }

        return new ASLXHost { Name = (string?)top["name"] ?? "this host", Sources = sources, Natives = natives, Refused = refused };
    }

    /// <summary>A description read from a file.</summary>
    public static ASLXHost Load(string path) => FromJSON(File.ReadAllText(path));
}
