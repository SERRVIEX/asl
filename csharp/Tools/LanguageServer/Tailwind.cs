using System.Globalization;
using System.Text.RegularExpressions;

namespace ASL.LanguageServer;

/// <summary>
/// Tailwind's classes for completion in a <c>className="..."</c> (or <c>tw("...")</c>) string: read from the library's
/// own Tailwind (its fixed utilities in Resolver.asl, its palette and scales in Theme.asl), so the editor offers what the
/// library knows. Each class with what it sets; a colour with its colour, which VS Code shows as a swatch.
/// </summary>
internal static class Tailwind
{
    /// <summary>The variants, put before a class with a colon.</summary>
    public static readonly (string Name, string Means)[] Variants =
    [
        ("hover", "while the pointer is over it (a Pressable)"),
        ("active", "while it is held (a Pressable)"),
        ("focus", "while it has the focus (a Pressable)"),
        ("disabled", "while it is disabled (a Pressable)"),
        ("dark", "in the dark colour scheme"),
        ("light", "in the light colour scheme"),
        ("sm", "the window at least 640 px wide"),
        ("md", "the window at least 768 px wide"),
        ("lg", "the window at least 1024 px wide"),
        ("xl", "the window at least 1280 px wide"),
        ("2xl", "the window at least 1536 px wide"),
        ("max-md", "the window narrower than 768 px"),
        ("portrait", "the window upright"),
        ("landscape", "the window sideways"),
        ("ios", "on iOS"),
        ("android", "on Android"),
        ("native", "on a phone (iOS or Android)"),
        ("windows", "on Windows"),
        ("macos", "on macOS"),
        ("linux", "on Linux"),
        ("motion-reduce", "when the system asks for less motion"),
        ("motion-safe", "when it does not"),
    ];

    private static readonly string[] Steps =
        ["0", "px", "0.5", "1", "1.5", "2", "2.5", "3", "3.5", "4", "5", "6", "7", "8", "9", "10", "11", "12", "14", "16", "20", "24", "28", "32", "36", "40", "44", "48", "52", "56", "60", "64", "72", "80", "96"];

    private static readonly (string Head, string Property)[] Spacing =
    [
        ("p", "padding"), ("px", "padding-left, padding-right"), ("py", "padding-top, padding-bottom"), ("pt", "padding-top"),
        ("pr", "padding-right"), ("pb", "padding-bottom"), ("pl", "padding-left"),
        ("m", "margin"), ("mx", "margin-left, margin-right"), ("my", "margin-top, margin-bottom"), ("mt", "margin-top"),
        ("mr", "margin-right"), ("mb", "margin-bottom"), ("ml", "margin-left"),
        ("gap", "gap"), ("gap-x", "column-gap"), ("gap-y", "row-gap"), ("space-x", "column-gap"), ("space-y", "row-gap"),
        ("w", "width"), ("h", "height"), ("size", "width, height"), ("min-w", "min-width"), ("min-h", "min-height"),
        ("max-h", "max-height"), ("inset", "top, right, bottom, left"), ("inset-x", "left, right"), ("inset-y", "top, bottom"),
        ("top", "top"), ("right", "right"), ("bottom", "bottom"), ("left", "left"), ("basis", "flex-basis"),
        ("translate-x", "transform: translateX"), ("translate-y", "transform: translateY"),
    ];

    private static readonly (string Head, string Property)[] Colored =
    [
        ("bg", "background-color"), ("text", "color"), ("border", "border-color"), ("outline", "outline-color"),
        ("ring", "the ring's colour"), ("ring-offset", "the ring offset's colour"), ("shadow", "the shadow's colour"),
        ("decoration", "text-decoration-color"), ("caret", "caret-color"), ("accent", "accent-color"),
    ];

    private static List<Utility>? _all;
    private static string? _from;

    /// <summary>Every class there is, read once from the library.</summary>
    public static IReadOnlyList<Utility> All(string libraryFolder)
    {
        if (_all != null && _from == libraryFolder) return _all;
        _from = libraryFolder;
        var made = new List<Utility>();
        string folder = Path.Combine(libraryFolder, "Tailwind");
        string resolver = Read(Path.Combine(folder, "Resolver.asl"));
        string theme = Read(Path.Combine(folder, "Theme.asl"));

        // The fixed utilities: `name: property value; property value`
        Match fixedText = Regex.Match(resolver, "const fixedText = \"\"\"(.*?)\"\"\"", RegexOptions.Singleline);
        foreach (string line in fixedText.Groups[1].Value.Split('\n'))
        {
            int colon = line.IndexOf(':');
            if (colon <= 0) continue;
            string sets = line[(colon + 1)..].Trim();
            made.Add(new Utility(line[..colon].Trim(), sets == "-" ? "(nothing here)" : Css(sets), null));
        }

        // The palette: every colour for every property that takes one
        var colors = new List<(string Name, string Value)> { ("black", "#000000"), ("white", "#ffffff"), ("transparent", "transparent"), ("current", "currentColor"), ("inherit", "inherit") };
        string[] shades = ["50", "100", "200", "300", "400", "500", "600", "700", "800", "900", "950"];
        foreach (Match row in Regex.Matches(theme, @"(?m)^(\w+):([0-9a-f,]+)\s*$"))
        {
            string[] hexes = row.Groups[2].Value.Split(',');
            for (int i = 0; i < hexes.Length && i < shades.Length; i++) colors.Add(($"{row.Groups[1].Value}-{shades[i]}", "#" + hexes[i]));
        }
        foreach ((string head, string property) in Colored)
            foreach ((string name, string value) in colors)
                made.Add(new Utility($"{head}-{name}", $"{property}: {value}", value.StartsWith('#') ? value : null));

        // Spacing and sizing by steps of 4 px
        foreach ((string head, string property) in Spacing)
        {
            foreach (string step in Steps)
            {
                string px = step == "px" ? "1px" : (double.Parse(step, CultureInfo.InvariantCulture) * 4).ToString(CultureInfo.InvariantCulture) + "px";
                made.Add(new Utility($"{head}-{step}", $"{property}: {px}", null));
            }
            if (head is "w" or "h" or "size" or "min-w" or "min-h" or "max-h" or "basis" or "inset" or "top" or "right" or "bottom" or "left" or "translate-x" or "translate-y" or "m" or "mx" or "my" or "mt" or "mr" or "mb" or "ml")
            {
                foreach (string fraction in new[] { "1/2", "1/3", "2/3", "1/4", "3/4", "1/5", "2/5", "3/5", "4/5", "full" })
                    made.Add(new Utility($"{head}-{fraction}", $"{property}: {(fraction == "full" ? "100%" : Percent(fraction))}", null));
                made.Add(new Utility($"{head}-auto", $"{property}: auto", null));
            }
            if (head is "w" or "h" or "size" or "min-h" or "min-w" or "max-h")
            {
                made.Add(new Utility($"{head}-screen", $"{property}: {(head.EndsWith('h') ? "100vh" : "100vw")}", null));
                foreach (string keyword in new[] { "min", "max", "fit" }) made.Add(new Utility($"{head}-{keyword}", $"{property}: {keyword}-content", null));
            }
        }

        // The theme's scales
        Scale(made, theme, "fontSizes", "text", "font-size");
        Scale(made, theme, "fontWeights", "font", "font-weight", weights: true);
        made.Add(new Utility("font-sans", "font-family: sans-serif", null));
        made.Add(new Utility("font-serif", "font-family: serif", null));
        made.Add(new Utility("font-mono", "font-family: monospace", null));
        foreach (string name in new[] { "none", "sm", "", "md", "lg", "xl", "2xl", "3xl", "full" })
        {
            string radius = name switch { "none" => "0", "sm" => "2px", "" => "4px", "md" => "6px", "lg" => "8px", "xl" => "12px", "2xl" => "16px", "3xl" => "24px", _ => "9999px" };
            foreach (string side in new[] { "", "-t", "-r", "-b", "-l", "-tl", "-tr", "-br", "-bl" })
                made.Add(new Utility("rounded" + side + (name.Length > 0 ? "-" + name : ""), "border-radius" + (side.Length > 0 ? " (" + side[1..] + ")" : "") + ": " + radius, null));
        }
        foreach (string name in new[] { "sm", "", "md", "lg", "xl", "2xl", "inner", "none" }) made.Add(new Utility("shadow" + (name.Length > 0 ? "-" + name : ""), "box-shadow (" + (name.Length > 0 ? name : "default") + ")", null));
        foreach (string name in new[] { "none", "sm", "", "md", "lg", "xl", "2xl", "3xl" })
        {
            made.Add(new Utility("blur" + (name.Length > 0 ? "-" + name : ""), "filter: blur", null));
            made.Add(new Utility("backdrop-blur" + (name.Length > 0 ? "-" + name : ""), "backdrop-filter: blur (a frosted panel)", null));
        }
        foreach (string side in new[] { "", "-x", "-y", "-t", "-r", "-b", "-l" })
            foreach (string width in new[] { "", "0", "2", "4", "8" })
                made.Add(new Utility("border" + side + (width.Length > 0 ? "-" + width : ""), $"border{(side.Length > 0 ? " (" + side[1..] + ")" : "")}-width: {(width.Length > 0 ? width : "1")}px", null));
        foreach (string width in new[] { "", "0", "1", "2", "4", "8" }) made.Add(new Utility("ring" + (width.Length > 0 ? "-" + width : ""), $"a ring of {(width.Length > 0 ? width : "3")}px (box-shadow)", null));
        foreach (string width in new[] { "0", "1", "2", "4", "8" }) made.Add(new Utility("ring-offset-" + width, $"the ring {width}px out", null));
        foreach (string width in new[] { "0", "1", "2", "4", "8" }) made.Add(new Utility("outline-" + width, $"outline-width: {width}px", null));
        made.Add(new Utility("ring-inset", "the ring inside the box", null));
        for (int n = 0; n <= 100; n += 5) made.Add(new Utility("opacity-" + n, "opacity: " + (n / 100.0).ToString(CultureInfo.InvariantCulture), null));
        foreach (string n in new[] { "0", "10", "20", "30", "40", "50", "auto" }) made.Add(new Utility("z-" + n, "z-index: " + n, null));
        foreach (string n in new[] { "0", "50", "75", "90", "95", "100", "105", "110", "125", "150" })
            foreach (string axis in new[] { "", "-x", "-y" }) made.Add(new Utility("scale" + axis + "-" + n, "transform: scale" + axis.TrimStart('-').ToUpperInvariant() + "(" + (int.Parse(n) / 100.0).ToString(CultureInfo.InvariantCulture) + ")", null));
        foreach (string n in new[] { "0", "1", "2", "3", "6", "12", "45", "90", "180" }) made.Add(new Utility("rotate-" + n, $"transform: rotate({n}deg)", null));
        foreach (string n in new[] { "0", "1", "2", "3", "6", "12" }) { made.Add(new Utility("skew-x-" + n, $"transform: skewX({n}deg)", null)); made.Add(new Utility("skew-y-" + n, $"transform: skewY({n}deg)", null)); }
        foreach (string n in new[] { "none", "tight", "snug", "normal", "relaxed", "loose", "3", "4", "5", "6", "7", "8", "9", "10" }) made.Add(new Utility("leading-" + n, "line-height", null));
        foreach (string n in new[] { "tighter", "tight", "normal", "wide", "wider", "widest" }) made.Add(new Utility("tracking-" + n, "letter-spacing", null));
        foreach (string n in new[] { "none", "3xs", "2xs", "xs", "sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "full", "prose", "screen-sm", "screen-md", "screen-lg", "screen-xl" }) made.Add(new Utility("max-w-" + n, "max-width", null));
        for (int n = 1; n <= 12; n++)
        {
            made.Add(new Utility("grid-cols-" + n, $"grid-template-columns: repeat({n}, minmax(0, 1fr))", null));
            made.Add(new Utility("grid-rows-" + n, $"grid-template-rows: repeat({n}, minmax(0, 1fr))", null));
            made.Add(new Utility("col-span-" + n, $"grid-column: span {n} / span {n}", null));
            made.Add(new Utility("row-span-" + n, $"grid-row: span {n} / span {n}", null));
            made.Add(new Utility("order-" + n, "order: " + n, null));
        }
        for (int n = 1; n <= 6; n++) made.Add(new Utility("line-clamp-" + n, $"at most {n} lines", null));
        foreach (string n in new[] { "auto", "default", "pointer", "wait", "text", "move", "help", "not-allowed", "grab", "grabbing" }) made.Add(new Utility("cursor-" + n, "cursor: " + n, null));
        foreach (string n in new[] { "center", "top", "top-right", "right", "bottom-right", "bottom", "bottom-left", "left", "top-left" }) made.Add(new Utility("origin-" + n, "transform-origin: " + n.Replace('-', ' '), null));
        made.Add(new Utility("container", "width: 100%, max-width: the screen's", null));

        _all = made.GroupBy(u => u.Name).Select(g => g.First()).ToList();
        return _all;
    }

    /// <summary>Whether a string that starts at <paramref name="quote"/> holds Tailwind's classes: a className prop's
    /// value, a <c>className:</c> field, or tw/Tailwind.style(s)/check's argument.</summary>
    public static bool IsClassString(string text, int quote)
    {
        int from = Math.Max(0, quote - 80);
        string before = text[from..quote];
        return Regex.IsMatch(before, @"\b(className|contentContainerClassName)\s*(=|:)\s*\{?\s*$")
            || Regex.IsMatch(before, @"\b(tw|Tailwind\.(style|styles|check))\s*\(\s*$");
    }

    // `property value; property value` as CSS: `display: flex`
    private static string Css(string sets) =>
        string.Join("; ", sets.Split(';').Select(s => s.Trim()).Where(s => s.Length > 0).Select(s =>
        {
            int space = s.IndexOf(' ');
            return space < 0 ? s : Regex.Replace(s[..space], "[A-Z]", m => "-" + m.Value.ToLowerInvariant()) + ": " + s[(space + 1)..];
        }));

    private static string Percent(string fraction)
    {
        string[] parts = fraction.Split('/');
        double value = double.Parse(parts[0], CultureInfo.InvariantCulture) / double.Parse(parts[1], CultureInfo.InvariantCulture) * 100;
        return Math.Round(value, 6).ToString(CultureInfo.InvariantCulture) + "%";
    }

    // A theme scale's names, read from `const sizes = [...]` / `const weights = [...]` in Theme.asl
    private static void Scale(List<Utility> made, string theme, string scale, string head, string property, bool weights = false)
    {
        string names = Regex.Match(theme, weights ? @"const weights = \[([^\]]*)\]" : @"const sizes = \[([^\]]*)\]").Groups[1].Value;
        string px = weights ? string.Empty : Regex.Match(theme, @"const px = \[([^\]]*)\]").Groups[1].Value;
        string[] each = names.Split(',').Select(n => n.Trim().Trim('"')).Where(n => n.Length > 0).ToArray();
        string[] values = px.Split(',').Select(n => n.Trim()).ToArray();
        for (int i = 0; i < each.Length; i++)
        {
            string value = weights ? ((i + 1) * 100).ToString(CultureInfo.InvariantCulture) : (i < values.Length ? values[i].TrimEnd('0').TrimEnd('.') + "px" : "");
            made.Add(new Utility($"{head}-{each[i]}", $"{property}: {value}", null));
        }
    }

    private static string Read(string file) => File.Exists(file) ? File.ReadAllText(file) : string.Empty;

    /// <summary>One class: its name, what it sets, and its colour when it is one.</summary>
    public readonly record struct Utility(string Name, string Sets, string? Color);
}
