namespace ASL.Tests.Library;

using System.Text;
using ASL.Runtime;

/// <summary>The standard library outside the collections and the UI: Math, numbers read from text, Random, Guid, the
/// hashes and Bytes, DateTime and TimeSpan, Path, Regex, Uri, Debug, File and Directory through what a host binds,
/// Platform. Each case returns what it computed, and it has to be exactly this; the expected values are the published
/// vectors where there are some (FIPS 180-4, RFC 1321, CRC-32's check value, splitmix64's first outputs).</summary>
public class LibraryTests
{
    // What every case may use; `n` writes a double with at most six places, the zeros after them dropped
    private const string Prelude = """
        import { List, Map, IndexOutOfRange } from System.Collections;
        import { Strings, Numbers, StringBuilder, Regex, Match } from System.Text;
        import { Path, File, Directory } from System.IO;
        import { Uri } from System.Net;
        import { SHA256, SHA1, MD5, CRC32, Bytes } from System.Security;
        import { Debug, AssertionFailed } from System.Diagnostics;
        import { Func, Exception, ArgumentException, FormatException, InvalidCastException, InvalidOperationException, OutOfRangeException,
            TOML, TomlTable, TomlArray, TomlValue, XML, XmlElement } from System;

        function n(x: double): string
        {
            let t = Numbers.fixed(x, 6);
            if (t.indexOf(".") < 0) { return t; }
            while (t.endsWith("0")) { t = t.substring(0, t.length - 1); }
            if (t.endsWith(".")) { t = t.substring(0, t.length - 1); }
            return t == "-0" ? "0" : t;
        }

        """;

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    /// <summary>The cases with what they import, as GcStressTests runs them under collections.</summary>
    internal static Dictionary<string, (string Expected, string Source)> WithPrelude
        => Cases.ToDictionary(c => c.Key, c => (c.Value.Expected, Prelude + c.Value.Source));

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    private static string Run(string source, ASLOptions? options = null)
    {
        using ASLScript script = ASLScript.Forge(Prelude + source, options ?? new ASLOptions { FileName = "case.asl" });
        return script.RunUntilSettled(script.Run())?.ToString() ?? "";
    }

    [Fact]
    public void ARunawayPatternStopsAfterTwoSecondsAsAnException()
    {
        string answer = Run("""
            try { Regex.compile("^(\\w+\\s?)*$").isMatch("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa!"); return "matched"; }
            catch (Exception e) { return e.getType().name + ": " + e.message(); }
            """);
        Assert.Equal("TimeoutException: the pattern took too long to match", answer);
    }

    [Fact]
    public void ABadPatternIsAnArgumentException()
    {
        string answer = Run("""
            try { Regex.compile("("); return "compiled"; }
            catch (ArgumentException e) { return e.message(); }
            """);
        Assert.StartsWith("'(' is not a pattern", answer, StringComparison.Ordinal);
    }

    [Fact]
    public void DebugWritesEachLevelThroughTheHostAndAnAssertStops()
    {
        var output = new StringWriter();
        string answer = Run("""
            Debug.log("one");
            Debug.warn("two");
            Debug.error("three");
            const was = Debug.isEnabled();
            Debug.setEnabled(false);
            Debug.log("hidden");
            Debug.warn("hidden too");
            Debug.error("errors are never silenced");
            Debug.setEnabled(true);
            Debug.exception(new FormatException("bad digits"));
            let stopped = "";
            try { Debug.assert(1 + 1 == 2, "fine"); Debug.assert(false, "it does not hold"); }
            catch (AssertionFailed e) { stopped = e.message(); }
            return was + " " + Debug.isEnabled() + " " + stopped;
            """, new ASLOptions { FileName = "debug.asl", Output = output });
        Assert.Equal("true true it does not hold", answer);
        string[] lines = output.ToString().ReplaceLineEndings("\n").TrimEnd('\n').Split('\n');
        Assert.Equal("[1] one", lines[0]);
        Assert.Equal("[2] two", lines[1]);
        Assert.Equal("[3] three", lines[2]);
        Assert.Equal("[3] errors are never silenced", lines[3]);
        Assert.StartsWith("[3] ", lines[4], StringComparison.Ordinal);
        Assert.Contains("bad digits", lines[4], StringComparison.Ordinal);
        Assert.Equal(5, lines.Length);
    }

    [Fact]
    public void TheDiskIsNotThereUntilTheHostBindsIt()
    {
        string answer = Run("""
            try { File.readAllText("/etc/passwd"); return "read"; }
            catch (Exception e) { return e.message(); }
            """);
        Assert.Equal("'System.IO.File.readAllText' has no body", answer);
    }

    [Fact]
    public void FilesAndDirectoriesGoThroughWhatTheHostBinds()
    {
        var files = new SortedDictionary<string, string>(StringComparer.Ordinal);
        var directories = new SortedSet<string>(StringComparer.Ordinal) { "/data" };
        var calls = new List<string>();
        using ASLScript script = ASLScript.Forge(Prelude + """
            async function main(): Promise<string>
            {
                const wrote = File.writeAllText("/data/a.txt", "one\r\ntwo\n");
                let ok = false;
                const text = File.readAllText("/data/a.txt", out ok);
                const okText = ok;
                const missing = File.readAllText("/data/none.txt", out ok);
                const okMissing = ok;
                const lines = File.readAllLines("/data/a.txt");
                const noLines = File.readAllLines("/data/none.txt");
                const names = new List<string>();
                names.add("x");
                names.add("y");
                File.writeAllLines("/data/b.txt", names);
                File.writeAllLines("/data/empty.txt", new List<string>());
                File.appendAllText("/data/b.txt", "z");
                const refused = File.copy("/data/a.txt", "/data/b.txt");
                const forced = File.copy("/data/a.txt", "/data/c.png", { overwrite: true });
                File.writeAllText("/data/sub/d.PNG", "img");
                const moved = File.move("/data/empty.txt", "/data/gone.txt");
                const pngs = Directory.filesWith("/data", "png");
                const deep = Directory.filesWith("/data", ".PNG", { recursive: true });
                const loaded = await File.readAllTextAsync("/data/b.txt");
                const wroteLater = await File.writeAllTextAsync("/data/later.txt", "!");
                const listing = Directory.files("/data");
                const folders = Directory.directories("/data", { recursive: true });
                const sizes = File.size("/data/a.txt") + "," + File.size("/data/none.txt") + "," + File.modifiedAt("/data/none.txt");
                const kept = Directory.delete("/data/sub");
                const removed = Directory.delete("/data/sub", { recursive: true });
                return wrote + " " + okText + " " + text.length + " " + (missing == null) + " " + okMissing + " "
                    + lines.count() + ":" + lines[0] + "," + lines[1] + " " + noLines.count() + " "
                    + refused + " " + forced + " " + moved + " " + pngs.count() + ":" + pngs[0] + " " + deep.count() + " "
                    + loaded.replace("\n", "|") + " " + wroteLater + " " + listing.count() + " " + folders.count() + " "
                    + sizes + " " + kept + " " + removed + " " + File.exists("/data/gone.txt") + " " + Directory.current()
                    + " " + Directory.temporary() + " " + Directory.exists("/data/sub");
            }
            return main();
            """, new ASLOptions { FileName = "disk.asl" });

        HostFunctions host = script.Host;
        static string Text(Value value) => Foreign.Text(value);
        host.Bind("System.IO.File.exists", (_, a) => Value.Bool(files.ContainsKey(Text(a[0]))));
        host.Bind("System.IO.File.readAllText", (_, a) => files.TryGetValue(Text(a[0]), out string? t) ? Foreign.Of(t) : Value.Null);
        host.Bind("System.IO.File.writeAllText", (_, a) =>
        {
            files[Text(a[0])] = Text(a[1]);
            string parent = Text(a[0])[..Text(a[0]).LastIndexOf('/')];
            directories.Add(parent);
            return Value.Bool(true);
        });
        host.Bind("System.IO.File.appendAllText", (_, a) =>
        {
            files[Text(a[0])] = files.GetValueOrDefault(Text(a[0]), "") + Text(a[1]);
            return Value.Bool(true);
        });
        host.Bind("System.IO.File.delete", (_, a) => Value.Bool(files.Remove(Text(a[0]))));
        host.Bind("System.IO.File.copyFile", (_, a) =>
        {
            calls.Add($"copy {Text(a[0])} {Text(a[1])} {a[2].Bits != 0}");
            if (!files.TryGetValue(Text(a[0]), out string? from) || (files.ContainsKey(Text(a[1])) && a[2].Bits == 0))
            {
                return Value.Bool(false);
            }

            files[Text(a[1])] = from;
            return Value.Bool(true);
        });
        host.Bind("System.IO.File.move", (_, a) =>
        {
            if (!files.Remove(Text(a[0]), out string? moved))
            {
                return Value.Bool(false);
            }

            files[Text(a[1])] = moved;
            return Value.Bool(true);
        });
        host.Bind("System.IO.File.size", (_, a) => Value.Int(files.TryGetValue(Text(a[0]), out string? t) ? Encoding.UTF8.GetByteCount(t) : -1));
        host.Bind("System.IO.File.modifiedAt", (_, a) => Value.Int(files.ContainsKey(Text(a[0])) ? 1700000000000 : -1));
        host.Bind("System.IO.Directory.exists", (_, a) => Value.Bool(directories.Contains(Text(a[0]))));
        host.Bind("System.IO.Directory.create", (_, a) => Value.Bool(directories.Add(Text(a[0])) || true));
        host.Bind("System.IO.Directory.remove", (_, a) =>
        {
            string path = Text(a[0]);
            bool recursive = a[1].Bits != 0;
            calls.Add($"remove {path} {recursive}");
            bool empty = !files.Keys.Any(k => k.StartsWith(path + "/", StringComparison.Ordinal));
            if (!directories.Contains(path) || (!empty && !recursive))
            {
                return Value.Bool(false);
            }

            foreach (string file in files.Keys.Where(k => k.StartsWith(path + "/", StringComparison.Ordinal)).ToList())
            {
                files.Remove(file);
            }

            directories.Remove(path);
            return Value.Bool(true);
        });
        host.Bind("System.IO.Directory.list", (_, a) =>
        {
            string path = Text(a[0]);
            long want = a[1].Bits;
            bool recursive = a[2].Bits != 0;
            calls.Add($"list {path} {want} {recursive}");
            bool Under(string entry) => entry.StartsWith(path + "/", StringComparison.Ordinal)
                && (recursive || !entry[(path.Length + 1)..].Contains('/'));
            var found = new List<string>();
            if (want != 2)
            {
                found.AddRange(files.Keys.Where(Under));
            }

            if (want != 1)
            {
                found.AddRange(directories.Where(Under));
            }

            found.Sort(StringComparer.Ordinal);
            return ScriptContext.Array([.. found.Select(Foreign.Of)]);
        });
        host.Bind("System.IO.Directory.current", (_, _) => Foreign.Of("/data"));
        host.Bind("System.IO.Directory.temporary", (_, _) => Foreign.Of("/tmp"));

        string? answer = script.RunUntilSettled(script.Run())?.ToString();
        Assert.Equal(
            "true true 9 true false 2:one,two 0 false true true 1:/data/c.png 2 x|y|z true 5 1 9,-1,-1 false true true /data /tmp false",
            answer);
        Assert.Equal("x\ny\nz", files["/data/b.txt"]);
        Assert.Equal("", files["/data/gone.txt"]);
        Assert.Equal(
            [
                "copy /data/a.txt /data/b.txt False", "copy /data/a.txt /data/c.png True", "list /data 1 False",
                "list /data 1 True", "list /data 1 False", "list /data 2 True", "remove /data/sub False",
                "remove /data/sub True",
            ],
            calls);
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["double_is_nan"] = ("true false false", """
            return "" + double.isNaN(0.0 / 0.0) + " " + double.isNaN(1.0 / 0.0) + " " + double.isNaN(2.0);
            """),
        ["floor_to_int_accepts_double"] = ("-1 2 -1", """
            return "" + Math.floorToInt(-0.5) + " " + Math.floorToInt(2.9) + " " + Math.floorToInt(-0.5f);
            """),
        // ---- Math -------------------------------------------------------------------------------------------
        ["m01_constants"] = ("3.1415926536 6.2831853072 2.7182818285 true", """
            return Numbers.fixed(Math.PI(), 10) + " " + Numbers.fixed(Math.tau(), 10) + " " + Numbers.fixed(Math.E(), 10)
                + " " + (Math.epsilon() == (float)0.00001);
            """),
        ["m02_abs_sign"] = ("5 7 5 2.5 2.5 true -101 -101-1 0 true", """
            return Math.abs(-5) + " " + Math.abs(7) + " " + Math.abs(-5L) + " " + n(Math.abs(-2.5)) + " " + n(Math.abs(-2.5f))
                + " " + (Math.abs(int.minValue) == int.minValue)
                + " " + Math.sign(-3) + Math.sign(0) + Math.sign(9)
                + " " + Math.sign(-2.5) + Math.sign(0.0) + Math.sign(4.5f) + Math.sign(-7L)
                + " " + Math.sign(double.NaN) + " " + (1.0 / Math.abs(-0.0) > 0.0);
            """),
        ["m03_min_max"] = ("3 5 -4 1.5 0.5 true false false", """
            return Math.min(3, 5) + " " + Math.max(3, 5) + " " + Math.min(-4L, 2L) + " " + n(Math.max(1.5, -1.5))
                + " " + n(Math.min(2.5f, 0.5f))
                + " " + Math.isNaN(Math.min(1.0, double.NaN)) + " " + Math.isNaN(Math.min(double.NaN, 1.0))
                + " " + Math.isNaN(Math.max(double.NaN, 1.0));
            """),
        ["m04_clamp"] = ("3 0 2 1 0.25 1 0 0.75 10", """
            return Math.clamp(5, 0, 3) + " " + Math.clamp(-1, 0, 3) + " " + Math.clamp(2, 0, 3)
                + " " + n(Math.clamp(2.5f, 0.0f, 1.0f)) + " " + n(Math.clamp(0.25, 0.0, 1.0))
                + " " + n(Math.clamp01(1.5)) + " " + n(Math.clamp01(-0.5f)) + " " + n(Math.clamp01(0.75))
                + " " + Math.clamp(5, 10, 0);
            """),
        ["m05_interpolation"] = ("2.5 10 0 20 -5 0.5 | 0.25 1 0 0.75 | 0.5 0.15625 1.5625 1 | 3 10 6 5", """
            return n(Math.lerp(0.0, 10.0, 0.25)) + " " + n(Math.lerp(0.0, 10.0, 2.0)) + " " + n(Math.lerp(0.0, 10.0, -1.0))
                + " " + n(Math.lerpUnclamped(0.0, 10.0, 2.0)) + " " + n(Math.lerpUnclamped(0.0, 10.0, -0.5))
                + " " + n(Math.lerp(0.0f, 1.0f, 0.5f))
                + " | " + n(Math.inverseLerp(0.0, 10.0, 2.5)) + " " + n(Math.inverseLerp(0.0, 10.0, 20.0))
                + " " + n(Math.inverseLerp(5.0, 5.0, 5.0)) + " " + n(Math.inverseLerp(10.0, 0.0, 2.5))
                + " | " + n(Math.smoothStep(0.0, 1.0, 0.5)) + " " + n(Math.smoothStep(0.0, 1.0, 0.25))
                + " " + n(Math.smoothStep(0.0, 10.0, 0.25)) + " " + n(Math.smoothStep(0.0, 1.0, 2.0))
                + " | " + n(Math.moveTowards(0.0, 10.0, 3.0)) + " " + n(Math.moveTowards(9.0, 10.0, 3.0))
                + " " + n(Math.moveTowards(10.0, 0.0, 4.0)) + " " + n(Math.moveTowards(5.0, 5.0, 1.0));
            """),
        ["m06_wrap_and_angles"] = ("1.5 1.5 0 0 0 | 1 1 1 1.5 1 | 180 3.141593 57.29578", """
            return n(Math.repeat(5.5, 2.0)) + " " + n(Math.repeat(-0.5, 2.0)) + " " + n(Math.repeat(3.0, 0.0))
                + " " + n(Math.repeat(4.0, 2.0)) + " " + n(Math.repeat(-4.0, 2.0))
                + " | " + n(Math.pingPong(3.0, 2.0)) + " " + n(Math.pingPong(5.0, 2.0)) + " " + n(Math.pingPong(1.0, 2.0))
                + " " + n(Math.pingPong(2.5, 2.0)) + " " + n(Math.pingPong(-1.0, 2.0))
                + " | " + n(Math.degrees(Math.PI())) + " " + n(Math.radians(180.0)) + " " + n(Math.degrees(1.0));
            """),
        // 100000.05f is 100000.046875 (a float's step there is 1/128): within a millionth of the larger; 100000.1f is
        // 100000.1015625, just outside it
        ["m07_approximately"] = ("true false true true true false false", """
            return Math.approximately(0.1f + 0.2f, 0.3f) + " " + Math.approximately(1.0f, 1.001f) + " " + Math.approximately(0.0f, 0.0f)
                + " " + Math.approximately(0.000001f, 0.0f) + " " + Math.approximately(100000.0f, 100000.05f)
                + " " + Math.approximately(1.0f, 1.0001f) + " " + Math.approximately(100000.0f, 100000.1f);
            """),
        ["m08_libm"] = ("4 1.414214 true 3 -2 1024 1.414214 1 2.718282 1 3 2 10 3 true true", """
            return n(Math.sqrt(16.0)) + " " + n(Math.sqrt(2.0f)) + " " + Math.isNaN(Math.sqrt(-1.0)) + " " + n(Math.cbrt(27.0))
                + " " + n(Math.cbrt(-8.0)) + " " + n(Math.pow(2.0, 10.0)) + " " + n(Math.pow(2.0f, 0.5f)) + " " + n(Math.exp(0.0))
                + " " + n(Math.exp(1.0)) + " " + n(Math.log(Math.E())) + " " + n(Math.log(8.0, 2.0)) + " " + n(Math.log(100.0, 10.0))
                + " " + n(Math.log2(1024.0)) + " " + n(Math.log10(1000.0)) + " " + (Math.log(0.0) < -1.0e308)
                + " " + Math.isNaN(Math.log(-1.0));
            """),
        ["m09_trigonometry"] = ("0 1 0 1 1.570796 0 0.785398 | 0.785398 2.356194 -2.356194 3.141593 0 1.570796 | 0.841471 0.540302 0.546302", """
            return n(Math.sin(0.0)) + " " + n(Math.cos(0.0)) + " " + n(Math.tan(0.0)) + " " + n(Math.sin(Math.PI() / 2))
                + " " + n(Math.asin(1.0)) + " " + n(Math.acos(1.0)) + " " + n(Math.atan(1.0))
                + " | " + n(Math.atan2(1.0, 1.0)) + " " + n(Math.atan2(1.0, -1.0)) + " " + n(Math.atan2(-1.0, -1.0))
                + " " + n(Math.atan2(0.0, -1.0)) + " " + n(Math.atan2(0.0, 1.0)) + " " + n(Math.atan2(1.0f, 0.0f))
                + " | " + n(Math.sin(1.0f)) + " " + n(Math.cos(1.0f)) + " " + n(Math.tan(0.5f));
            """),
        ["m10_rounding"] = ("2 -3 3 -2 2 3 | 3 -3 2 1 -1 2 | -2 2 | -1 0 3 -3 1 7", """
            return n(Math.floor(2.7)) + " " + n(Math.floor(-2.7)) + " " + n(Math.ceil(2.1)) + " " + n(Math.ceil(-2.1))
                + " " + n(Math.floor(2.5f)) + " " + n(Math.ceil(2.5f))
                + " | " + n(Math.round(2.5)) + " " + n(Math.round(-2.5)) + " " + n(Math.round(2.4)) + " " + n(Math.round(0.5f))
                + " " + n(Math.round(-0.5f)) + " " + n(Math.round(1.5))
                + " | " + n(Math.truncate(-2.7)) + " " + n(Math.truncate(2.7))
                + " | " + Math.floorToInt(-0.5f) + " " + Math.ceilToInt(-0.5f) + " " + Math.roundToInt(2.5f)
                + " " + Math.roundToInt(-2.5f) + " " + Math.roundToInt(1.4f) + " " + Math.floorToInt(7.0f);
            """),
        ["m11_mod_and_special_values"] = ("-0.5 1 -1 true | true false false false false true true true true", """
            return n(Math.mod(5.5, 2.0)) + " " + n(Math.mod(7.0, 3.0)) + " " + n(Math.mod(-7.0, 3.0)) + " " + Math.isNaN(Math.mod(5.0, 0.0))
                + " | " + Math.isNaN(0.0 / 0.0) + " " + Math.isNaN(1.0) + " " + Math.isFinite(1.0 / 0.0) + " " + Math.isFinite(-1.0 / 0.0)
                + " " + Math.isFinite(double.NaN) + " " + Math.isFinite(1.0e308) + " " + Math.isNaN(double.NaN)
                + " " + (double.positiveInfinity > double.maxValue) + " " + (double.negativeInfinity < double.minValue);
            """),
        ["m12_externs_as_values"] = ("2 4 5", """
            const floor: Func<double, double> = Math.floor;
            const abs: Func<int, int> = Math.abs;
            const clamp: Func<int, int, int, int> = Math.clamp;
            return n(floor(2.7)) + " " + abs(-4) + " " + clamp(9, 0, 5);
            """),
        ["m13_float_overloads_stay_float"] = ("true true", """
            const f = Math.sqrt(2.0f);
            const g: float = f;
            const d = Math.sqrt(2.0);
            return (g == (float)1.4142135) + " " + (d == 1.4142135623730951);
            """),

        // ---- numbers from text ---------------------------------------------------------------------------------
        ["n01_int_parse"] = ("42 -7 5 2147483647 -2147483648 | true:12 false:0 false false false false false false false false | '12x' is not an int", """
            let v = 0;
            const a = int.parse("42") + " " + int.parse("-7") + " " + int.parse("+5") + " " + int.parse("2147483647")
                + " " + int.parse("-2147483648");
            const b = int.tryParse("12", out v) + ":" + v + " " + int.tryParse("x", out v) + ":" + v
                + " " + int.tryParse(" 5", out v) + " " + int.tryParse("2147483648", out v) + " " + int.tryParse("1e5", out v)
                + " " + int.tryParse("", out v) + " " + int.tryParse("0x10", out v) + " " + int.tryParse("1_000", out v)
                + " " + int.tryParse("5 ", out v) + " " + int.tryParse("--5", out v);
            let failed = "";
            try { int.parse("12x"); } catch (FormatException e) { failed = e.message(); }
            return a + " | " + b + " | " + failed;
            """),
        ["n02_long_double_float_bool_parse"] = ("9223372036854775807 -9223372036854775808 false | 1.5 1000 -0.25 0.5 2 0.01 false false false true true | 0.1 false true false false false | '1.2.3' is not a number | '1' is not true or false", """
            let l: long = 0;
            let d: double = 0;
            let f: float = 0;
            let b = false;
            const a = long.parse("9223372036854775807") + " " + long.parse("-9223372036854775808")
                + " " + long.tryParse("9223372036854775808", out l);
            const c = n(double.parse("1.5")) + " " + n(double.parse("1e3")) + " " + n(double.parse("-0.25")) + " " + n(double.parse(".5"))
                + " " + n(double.parse("2.")) + " " + n(double.parse("1E-2")) + " " + double.tryParse("1,5", out d)
                + " " + double.tryParse(" 1", out d) + " " + double.tryParse("abc", out d) + " " + Math.isNaN(double.parse("NaN"))
                + " " + (double.parse("Infinity") > double.maxValue);
            const e = n(float.parse("0.1")) + " " + float.tryParse("x", out f) + " " + bool.parse("true") + " " + bool.parse("False")
                + " " + bool.tryParse("TRUE", out b) + " " + bool.tryParse("yes", out b);
            let failed = "";
            try { double.parse("1.2.3"); } catch (FormatException x) { failed = x.message(); }
            let failedBool = "";
            try { bool.parse("1"); } catch (FormatException x) { failedBool = x.message(); }
            return a + " | " + c + " | " + e + " | " + failed + " | " + failedBool;
            """),
        ["n03_fixed"] = ("1.000 0.13 -0.13 3 1234.6 -2 0.00 0.00 1000000000000000000000 NaN Infinity -Infinity 2 1.00 9.99 123456789.12 2.00", """
            return Numbers.fixed(1.0, 3) + " " + Numbers.fixed(0.125, 2) + " " + Numbers.fixed(-0.125, 2) + " " + Numbers.fixed(2.5, 0)
                + " " + Numbers.fixed(1234.5678, 1) + " " + Numbers.fixed(-1.5, 0) + " " + Numbers.fixed(0.0, 2)
                + " " + Numbers.fixed(-0.0, 2) + " " + Numbers.fixed(1.0e21, 0) + " " + Numbers.fixed(double.NaN, 2)
                + " " + Numbers.fixed(1.0 / 0.0, 1) + " " + Numbers.fixed(-1.0 / 0.0, 1) + " " + Numbers.fixed(1.5, -1)
                + " " + Numbers.fixed(0.999, 2) + " " + Numbers.fixed(9.995, 2) + " " + Numbers.fixed(123456789.123, 2)
                + " " + Numbers.fixed(1.995, 2);
            """),
        ["n04_padded"] = ("   42|  -42|123456", """
            return Numbers.padded(42, 5) + "|" + Numbers.padded(-42, 5) + "|" + Numbers.padded(123456, 3);
            """),

        // ---- Random ------------------------------------------------------------------------------------------------
        ["r01_splitmix64"] = ("-2152535657050944081 7960286522194355700 487617019471545679 | -4767286540954276203 2949826092126892291 5139283748462763858", """
            const a = new Random(0);
            const b = new Random(42);
            return a.nextLong() + " " + a.nextLong() + " " + a.nextLong() + " | " + b.nextLong() + " " + b.nextLong() + " " + b.nextLong();
            """),
        ["r02_reproducible_from_its_seed"] = ("true true true true", """
            const a = new Random(7);
            const b = new Random(7);
            const c = new Random(8);
            let same = true;
            let differs = false;
            for (let i = 0; i < 50; i++)
            {
                const x = a.range(0, 1000);
                if (x != b.range(0, 1000)) { same = false; }
                if (x != c.range(0, 1000)) { differs = true; }
            }
            return same + " " + differs + " " + (a.nextDouble() == b.nextDouble()) + " " + (a.seed() == b.seed());
            """),
        ["r03_int_ranges"] = ("true true 5 9 true true", """
            const r = new Random(1);
            const seen = new int[6];
            let inside = true;
            for (let i = 0; i < 6000; i++)
            {
                const v = r.range(0, 6);
                if (v < 0 || v >= 6) { inside = false; } else { seen[v]++; }
            }
            let all = true;
            foreach (const s in seen) { if (s < 800) { all = false; } }
            let negatives = 0;
            for (let i = 0; i < 2000; i++) { if (r.range(int.minValue, int.maxValue) < 0) { negatives++; } }
            let around = true;
            for (let i = 0; i < 1000; i++) { const v = r.range(-3, 3); if (v < -3 || v >= 3) { around = false; } }
            return inside + " " + all + " " + r.range(5, 5) + " " + r.range(9, 3) + " " + around + " " + (negatives > 800 && negatives < 1200);
            """),
        ["r04_long_and_real_ranges"] = ("true true true true true true 5 3", """
            const r = new Random(2);
            let ok = true;
            for (let i = 0; i < 2000; i++) { const v = r.range(0L, 10L); if (v < 0L || v >= 10L) { ok = false; } }
            let wide = 0;
            for (let i = 0; i < 2000; i++) { if (r.range(long.minValue, long.maxValue) < 0L) { wide++; } }
            let floats = true;
            let low = false;
            let high = false;
            for (let i = 0; i < 5000; i++)
            {
                const v = r.range(2.0f, 3.0f);
                if (v < 2.0f || v > 3.0f) { floats = false; }
                if (v < 2.1f) { low = true; }
                if (v > 2.9f) { high = true; }
            }
            let doubles = true;
            for (let i = 0; i < 2000; i++) { const v = r.range(-1.0, 1.0); if (v < -1.0 || v > 1.0) { doubles = false; } }
            return ok + " " + (wide > 800 && wide < 1200) + " " + floats + " " + low + " " + high + " " + doubles
                + " " + r.range(5L, 5L) + " " + n(r.range(3.0, 3.0));
            """),
        ["r05_chance_bool_byte"] = ("true true true true true true true", """
            const r = new Random(3);
            let never = true;
            let always = true;
            let quarter = 0;
            let trues = 0;
            let low = false;
            let high = false;
            let bytes = true;
            for (let i = 0; i < 4000; i++)
            {
                if (r.chance(0.0f)) { never = false; }
                if (!r.chance(1.0f)) { always = false; }
                if (r.chance(0.25f)) { quarter++; }
                if (r.nextBool()) { trues++; }
                const b: int = r.nextByte();
                if (b < 0 || b > 255) { bytes = false; }
                if (b < 16) { low = true; }
                if (b > 240) { high = true; }
            }
            return never + " " + always + " " + (quarter > 800 && quarter < 1200) + " " + (trues > 1800 && trues < 2200)
                + " " + bytes + " " + low + " " + high;
            """),
        ["r06_gaussian"] = ("true true true", """
            const r = new Random(4);
            let sum = 0.0;
            let squares = 0.0;
            let shifted = 0.0;
            const count = 20000;
            for (let i = 0; i < count; i++)
            {
                const g = r.gaussian();
                sum += g;
                squares += g * g;
                shifted += r.gaussian({ mean: 10.0f, deviation: 2.0f });
            }
            const mean = sum / count;
            const deviation = Math.sqrt(squares / count - mean * mean);
            return (Math.abs(mean) < 0.05) + " " + (Math.abs(deviation - 1.0) < 0.05) + " " + (Math.abs(shifted / count - 10.0) < 0.1);
            """),
        ["r07_unit_values"] = ("true true true true", """
            const r = new Random(5);
            let doubles = true;
            let floats = true;
            let small = false;
            let big = false;
            for (let i = 0; i < 5000; i++)
            {
                const d = r.nextDouble();
                if (d < 0.0 || d >= 1.0) { doubles = false; }
                if (d < 0.01) { small = true; }
                if (d > 0.99) { big = true; }
                const v = r.value();
                if (v < 0.0f || v > 1.0f) { floats = false; }
            }
            return doubles + " " + floats + " " + small + " " + big;
            """),
        ["r08_characters"] = ("true [ ] 12 true true [] 😀😀😀 3", """
            const r = new Random(6);
            let abc = true;
            for (let i = 0; i < 200; i++) { const c = r.nextChar("abc"); if (c != 'a' && c != 'b' && c != 'c') { abc = false; } }
            const s = r.nextString(12);
            let alphanumeric = true;
            for (let i = 0; i < s.length; i++) { if (!Char.isLetterOrDigit(s[i])) { alphanumeric = false; } }
            const xy = r.nextString(30, { alphabet: "xy" });
            let onlyXy = true;
            for (let i = 0; i < xy.length; i++) { if (xy[i] != 'x' && xy[i] != 'y') { onlyXy = false; } }
            const faces = r.nextString(3, { alphabet: "😀" });
            return abc + " [" + r.nextChar("") + "] " + s.length + " " + alphanumeric + " " + onlyXy + " [" + r.nextString(0) + "] "
                + faces + " " + faces.length;
            """),
        ["r09_fill"] = ("true true true true true", """
            const a = new Random(9);
            const b = new Random(9);
            const x = new byte[16];
            const y = new byte[16];
            a.fill(x);
            b.fill(y);
            let same = true;
            let nonZero = false;
            for (let i = 0; i < 16; i++) { if (x[i] != y[i]) { same = false; } if (x[i] != 0) { nonZero = true; } }
            const after = a.nextLong() == b.nextLong();
            const big = new byte[1000];
            a.fill(big);
            const seen = new bool[256];
            let distinct = 0;
            foreach (const v in big) { if (!seen[v]) { seen[v] = true; distinct++; } }
            const fresh = new Random(9).nextLong();
            const filled = new Random(9);
            filled.fill(new byte[16]);
            return same + " " + nonZero + " " + after + " " + (distinct > 200) + " " + (filled.nextLong() != fresh);
            """),
        ["r10_shapes"] = ("true true true true true true", """
            const r = new Random(10);
            let disc = true;
            let ring = true;
            let ball = true;
            let sphere = true;
            let box = true;
            let cube = true;
            for (let i = 0; i < 1000; i++)
            {
                let x: float = 0;
                let y: float = 0;
                let z: float = 0;
                r.insideUnitCircle(out x, out y);
                if (x * x + y * y > 1.0f) { disc = false; }
                r.onUnitCircle(out x, out y);
                if (Math.abs(x * x + y * y - 1.0f) > 0.0001f) { ring = false; }
                r.insideUnitSphere(out x, out y, out z);
                if (x * x + y * y + z * z > 1.0f) { ball = false; }
                r.onUnitSphere(out x, out y, out z);
                if (Math.abs(x * x + y * y + z * z - 1.0f) > 0.0001f) { sphere = false; }
                r.insideBox(2.0f, 3.0f, 4.0f, out x, out y, out z);
                if (x < 0.0f || x > 2.0f || y < 0.0f || y > 3.0f || z < 0.0f || z > 4.0f) { box = false; }
                r.insideCube(0.5f, out x, out y, out z);
                if (Math.abs(x) > 0.5f || Math.abs(y) > 0.5f || Math.abs(z) > 0.5f) { cube = false; }
            }
            return disc + " " + ring + " " + ball + " " + sphere + " " + box + " " + cube;
            """),
        ["r11_lists"] = ("true true true nothing to pick from 0 true true true", """
            const r = new Random(11);
            const items = new List<int>();
            for (let i = 0; i < 20; i++) { items.add(i); }
            r.shuffle(items);
            let moved = false;
            for (let i = 0; i < 20; i++) { if (items[i] != i) { moved = true; } }
            const sorted = new List<int>();
            foreach (const v in items) { sorted.add(v); }
            sorted.sort();
            let kept = true;
            for (let i = 0; i < 20; i++) { if (sorted[i] != i) { kept = false; } }
            const picked = r.pick(items);
            let empty = "";
            try { r.pick(new List<int>()); } catch (IndexOutOfRange e) { empty = e.message(); }
            const zeros = new List<float> { 0.0f, 0.0f };
            const middle = new List<float> { 0.0f, 1.0f, 0.0f };
            const negative = new List<float> { -5.0f, 1.0f };
            const skew = new List<float> { 1.0f, 3.0f };
            let alwaysMiddle = true;
            let alwaysSecond = true;
            let seconds = 0;
            for (let i = 0; i < 4000; i++)
            {
                if (r.weightedPick(middle) != 1) { alwaysMiddle = false; }
                if (r.weightedPick(negative) != 1) { alwaysSecond = false; }
                if (r.weightedPick(skew) == 1) { seconds++; }
            }
            return moved + " " + kept + " " + (picked >= 0 && picked < 20) + " " + empty + " " + r.weightedPick(zeros)
                + " " + alwaysMiddle + " " + alwaysSecond + " " + (seconds > 2800 && seconds < 3200);
            """),
        ["r12_shared_and_clock_seeded"] = ("true true true", """
            const a = Random.shared;
            const v = a.range(0, 10);
            return (a == Random.shared) + " " + (v >= 0 && v < 10) + " " + (new Random().nextLong() != new Random().nextLong());
            """),

        // ---- Guid --------------------------------------------------------------------------------------------------
        ["g01_v4"] = ("4 36 true 4 true true false false 0", """
            const g = Guid.newV4();
            const h = Guid.newV4();
            const t = g.toString();
            let shaped = true;
            for (let i = 0; i < t.length; i++)
            {
                const c = t[i];
                if (i == 8 || i == 13 || i == 18 || i == 23) { if (c != '-') { shaped = false; } }
                else if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) { shaped = false; }
            }
            return g.version() + " " + t.length + " " + shaped + " " + t[14] + " " + ("89ab".indexOf("" + t[19]) >= 0)
                + " " + g.equals(g) + " " + g.equals(h) + " " + g.isEmpty() + " " + g.timeMilliseconds();
            """),
        ["g02_v7_sorts_by_time"] = ("7 7 true true true true", """
            const before = Platform.unixMilliseconds();
            const a = Guid.newV7();
            const waited = Platform.unixMilliseconds();
            while (Platform.unixMilliseconds() < waited + 2) { }
            const b = Guid.newV7();
            const t = a.toString();
            return a.version() + " " + t[14] + " " + ("89ab".indexOf("" + t[19]) >= 0) + " " + (Math.abs(a.timeMilliseconds() - before) <= 5L)
                + " " + (Strings.compare(a.toString(), b.toString()) < 0) + " " + (b.timeMilliseconds() > a.timeMilliseconds());
            """),
        ["g03_written_from_its_halves"] = ("01234567-89ab-cdef-fedc-ba9876543210 12 0 true 00000000-0000-0000-0000-000000000000 false", """
            let g: Guid;
            g.high = 81985529216486895L;
            g.low = -81985529216486896L;
            let none: Guid;
            return g.toString() + " " + g.version() + " " + g.timeMilliseconds() + " " + none.isEmpty() + " " + none.toString()
                + " " + g.equals(none);
            """),

        // ---- hashes and Bytes ------------------------------------------------------------------------------------
        ["h01_sha256"] = ("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad 4a99557e4033c3539de2eb65472017cad5f9557f7a0625a09f1c3f6e2ba69c4c f0443a342c5ef54783a111b51ba56c938e474c32324d90c3a60c9c8e3a37e2d9 d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592", """
            return SHA256.ofText("") + " " + SHA256.ofText("abc") + " " + SHA256.ofText("é") + " " + SHA256.ofText("😀")
                + " " + SHA256.ofText("The quick brown fox jumps over the lazy dog");
            """),
        ["h02_sha1_md5"] = ("da39a3ee5e6b4b0d3255bfef95601890afd80709 a9993e364706816aba3e25717850c26c9cd0d89d 9c533688a979a858cbd6a43c9f91aba624651f18 | d41d8cd98f00b204e9800998ecf8427e 900150983cd24fb0d6963f7d28e17f72 66ddcd97cfdeabb2f6fb8a999b4bc76f 9e107d9d372bb6826bd81d3542a419d6", """
            return SHA1.ofText("") + " " + SHA1.ofText("abc") + " " + SHA1.ofText("😀")
                + " | " + MD5.ofText("") + " " + MD5.ofText("abc") + " " + MD5.ofText("é") + " " + MD5.ofText("The quick brown fox jumps over the lazy dog");
            """),
        ["h03_words"] = ("8 5 4 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad a9993e36 900150983cd24fb0d6963f7d28e17f72 98500190", """
            const abc = Bytes.utf8("abc");
            const s = SHA256.ofBytes(abc);
            const s1 = SHA1.ofBytes(abc);
            const m = MD5.ofBytes(abc);
            let sha = "";
            foreach (const w in s) { sha = sha + Bytes.hex(w, true); }
            let md = "";
            foreach (const w in m) { md = md + Bytes.hex(w, false); }
            return s.length + " " + s1.length + " " + m.length + " " + sha + " " + Bytes.hex(s1[0], true) + " " + md + " " + Bytes.hex(m[0], true);
            """),
        ["h04_crc32"] = ("-873187034 cbf43926 0 891568578 0e048d3e 352441c2", """
            return CRC32.ofText("123456789") + " " + CRC32.hexOfText("123456789") + " " + CRC32.ofText("")
                + " " + CRC32.ofBytes(Bytes.utf8("abc")) + " " + CRC32.hexOfText("é") + " " + CRC32.hexOfText("abc");
            """),
        ["h05_bytes"] = ("7 97,195,169,240,159,152,128, 000000ff ff000000 ffffffff 15 2147483644 1 2 1 878082066 0 2147483644 3:237,160,128", """
            const b = Bytes.utf8("aé😀");
            let list = "";
            foreach (const v in b) { list = list + v + ","; }
            const lone = Bytes.utf8("\uD800");
            return b.length + " " + list + " " + Bytes.hex(255, true) + " " + Bytes.hex(255, false) + " " + Bytes.hex(-1, true)
                + " " + Bytes.shift(-1, 28) + " " + Bytes.shift(-8, 1) + " " + Bytes.shift(1, 0) + " " + Bytes.rotate(1, 1)
                + " " + Bytes.rotate(int.minValue, 1) + " " + Bytes.rotate(305419896, 8) + " " + Bytes.utf8("").length
                + " " + (-8 >>> 1) + " " + lone.length + ":" + lone[0] + "," + lone[1] + "," + lone[2];
            """),

        // ---- DateTime and TimeSpan ---------------------------------------------------------------------------------
        ["d01_epoch_and_bounds"] = ("1970-01-01T00:00:00Z 1970 4 1969-07-20T20:17:40Z -14182940000 0001-01-01T00:00:00Z 9999-12-31T23:59:59Z 999", """
            const e = DateTime.epoch;
            const moon = DateTime.fromParts(1969, 7, 20, 20, 17, 40);
            return e.toString() + " " + e.year() + " " + e.dayOfWeek() + " " + moon.toString() + " " + moon.unixMilliseconds
                + " " + DateTime.minValue.toString() + " " + DateTime.maxValue.toString() + " " + DateTime.maxValue.millisecond();
            """),
        ["d02_parts"] = ("2024-2-29 13:45:30 0 4 60 2024-02-29T13:45:30Z", """
            const d = DateTime.fromParts(2024, 2, 29, 13, 45, 30);
            return d.year() + "-" + d.month() + "-" + d.day() + " " + d.hour() + ":" + d.minute() + ":" + d.second() + " " + d.millisecond()
                + " " + d.dayOfWeek() + " " + d.dayOfYear() + " " + d.toString();
            """),
        ["d03_before_the_epoch"] = ("1969-12-31T23:59:59Z 23 59 59 999 3 365 1969-01-01T00:00:00Z", """
            const d = DateTime.fromUnixMilliseconds(-1);
            const e = DateTime.fromUnixMilliseconds(-86400000 * 365L);
            return d.toString() + " " + d.hour() + " " + d.minute() + " " + d.second() + " " + d.millisecond() + " " + d.dayOfWeek()
                + " " + d.dayOfYear() + " " + e.toString();
            """),
        ["d04_any_year"] = ("-1 3 -0001-03-01T00:00:00Z 10000 10000-01-01T12:00:00Z 10000-01-01 12:00 29 0000-02-29T00:00:00Z 1 Mar -0001", """
            const old = DateTime.fromParts(-1, 3, 1, 0, 0, 0);
            const far = DateTime.fromParts(10000, 1, 1, 12, 0, 0);
            const zero = DateTime.fromParts(0, 2, 29, 0, 0, 0);
            return old.year() + " " + old.month() + " " + old.toString() + " " + far.year() + " " + far.toString()
                + " " + far.format("yyyy-MM-dd HH:mm") + " " + zero.day() + " " + zero.toString() + " " + old.format("d MMM yyyy");
            """),
        ["d05_leap_years_and_month_lengths"] = ("false true true false false true true | 29 28 30 31 31 28 31", """
            return DateTime.isLeapYear(1900) + " " + DateTime.isLeapYear(2000) + " " + DateTime.isLeapYear(2024) + " " + DateTime.isLeapYear(2023)
                + " " + DateTime.isLeapYear(2100) + " " + DateTime.isLeapYear(0) + " " + DateTime.isLeapYear(-4)
                + " | " + DateTime.daysInMonth(2024, 2) + " " + DateTime.daysInMonth(2023, 2) + " " + DateTime.daysInMonth(2024, 4)
                + " " + DateTime.daysInMonth(2024, 12) + " " + DateTime.daysInMonth(2024, 1) + " " + DateTime.daysInMonth(2024, 14)
                + " " + DateTime.daysInMonth(2024, 0);
            """),
        ["d06_months_and_years"] = ("2024-02-29T10:30:00Z 2024-02-29T00:00:00Z 2024-02-29T00:00:00Z 2025-02-28T08:00:00Z 2020-02-29T08:00:00Z 2022-12-31T10:30:00Z 2024-01-31T10:30:00Z", """
            const jan31 = DateTime.fromParts(2024, 1, 31, 10, 30, 0);
            const feb29 = DateTime.fromParts(2024, 2, 29, 8, 0, 0);
            return jan31.addMonths(1).toString() + " " + DateTime.fromParts(2023, 1, 31, 0, 0, 0).addMonths(13).toString()
                + " " + DateTime.fromParts(2024, 3, 31, 0, 0, 0).addMonths(-1).toString() + " " + feb29.addYears(1).toString()
                + " " + feb29.addYears(-4).toString() + " " + jan31.addMonths(-13).toString() + " " + jan31.addMonths(0).toString();
            """),
        ["d07_spans"] = ("2025-01-01T23:00:00Z 2025-01-01T01:00:00Z 2025-01-01T00:30:00Z 2024-12-30T23:00:00Z 2024-12-30T22:00:00Z 120 -120 5 2023-12-31T23:00:00Z", """
            const d = DateTime.fromParts(2024, 12, 31, 23, 0, 0);
            const later = d.addHours(2);
            return d.addDays(1).toString() + " " + later.toString() + " " + d.addMinutes(90).toString() + " " + d.addSeconds(-3600 * 24).toString()
                + " " + d.addHours(-25).toString() + " " + later.since(d).totalMinutes() + " " + d.since(later).totalMinutes()
                + " " + d.add(TimeSpan.fromMinutes(5)).minute() + " " + d.addDays(-366).toString();
            """),
        ["d08_comparing"] = ("true false true true false -1 1 0 true false false", """
            const a = DateTime.fromParts(2024, 1, 1, 0, 0, 0);
            const b = a.addSeconds(1);
            const c = DateTime.fromUnixMilliseconds(a.unixMilliseconds);
            return a.isBefore(b) + " " + a.isAfter(b) + " " + b.isAfter(a) + " " + a.equals(c) + " " + a.equals(b) + " " + a.compareTo(b)
                + " " + b.compareTo(a) + " " + a.compareTo(c) + " " + a.isSameDay(b) + " " + a.isSameDay(a.addDays(1))
                + " " + a.isSameDay(a.addSeconds(-1));
            """),
        ["d09_day_and_month_bounds"] = ("2024-02-15T00:00:00Z 2024-02-01T00:00:00Z 2024-02-29T23:59:59Z 1969-12-31T00:00:00Z 2023-12-31T23:59:59Z", """
            const d = DateTime.fromParts(2024, 2, 15, 13, 45, 30);
            return d.startOfDay().toString() + " " + d.startOfMonth().toString() + " " + d.endOfMonth().toString()
                + " " + DateTime.fromUnixMilliseconds(-1).startOfDay().toString() + " " + DateTime.fromParts(2023, 12, 5, 1, 2, 3).endOfMonth().toString();
            """),
        ["d10_parse"] = ("true 2024-02-29T12:34:56Z true true 789 false 1970-01-01T00:00:00Z false false true false true 2024-02-29T00:00:00Z true 2024-02-29T10:34:56Z false true", """
            let ok = false;
            const a = DateTime.parse("2024-02-29T12:34:56", out ok);
            const okA = ok;
            DateTime.parse("2024-02-29T12:34:56Z", out ok);
            const okB = ok;
            const c = DateTime.parse("2024-02-29T12:34:56.789Z", out ok);
            const okC = ok;
            const d = DateTime.parse("not a date", out ok);
            const okD = ok;
            DateTime.parse("2024-13-01T00:00:00Z", out ok);
            const okE = ok;
            DateTime.parse("2024-02-30T00:00:00Z", out ok);
            const okF = ok;
            DateTime.parse("2024-02-29 12:34:56", out ok);
            const okG = ok;
            DateTime.parse("2024x02-29T12:34:56Z", out ok);
            const okH = ok;
            const i = DateTime.parse("2024-02-29", out ok);
            const okI = ok;
            const j = DateTime.parse("2024-02-29T12:34:56+02:00", out ok);
            const okJ = ok;
            DateTime.parse("2024-02-29T25:00:00Z", out ok);
            const okK = ok;
            const round = DateTime.parse(DateTime.fromParts(1999, 12, 31, 23, 59, 59).toString(), out ok);
            return okA + " " + a.toString() + " " + okB + " " + okC + " " + c.millisecond() + " " + okD + " " + d.toString() + " " + okE
                + " " + okF + " " + okG + " " + okH + " " + okI + " " + i.toString() + " " + okJ + " " + j.toString() + " " + okK
                + " " + (ok && round.year() == 1999 && round.second() == 59);
            """),
        ["d11_names"] = ("Thursday Thu February Feb Thursday en Sunday", """
            const d = DateTime.fromParts(2024, 2, 29, 13, 45, 30);
            return d.dayName() + " " + d.dayName({ short: true }) + " " + d.monthName() + " " + d.monthName({ short: true })
                + " " + d.dayName({ language: "no-such-language" }) + " " + DateTime.language + " " + DateTime.fromParts(2024, 3, 3, 0, 0, 0).dayName();
            """),
        ["d12_format"] = ("2024-02-29 13:45 | Thursday, 29 February 2024 | 1:45 PM | Thu 29 Feb | Thursday, February 29, 2024 | 13:45 | '%' is not a date format", """
            const d = DateTime.fromParts(2024, 2, 29, 13, 45, 30);
            let bad = "";
            try { d.format("%"); } catch (FormatException e) { bad = e.message(); }
            return d.format("yyyy-MM-dd HH:mm") + " | " + d.format("dddd, d MMMM yyyy") + " | " + d.format("h:mm tt") + " | " + d.format("ddd d MMM")
                + " | " + d.format("D") + " | " + d.format("t", { language: "en-GB" }) + " | " + bad;
            """),
        ["d13_now"] = ("true true", """
            const now = DateTime.now();
            return (now.year() >= 2026) + " " + (Math.abs(now.unixMilliseconds - Platform.unixMilliseconds()) < 5000L);
            """),
        ["d15_language_names"] = ("jeudi jeu. février févr. | joi februarie | Donnerstag Februar", """
            const d = DateTime.fromParts(2024, 2, 29, 13, 45, 30);
            return d.dayName({ language: "fr" }) + " " + d.dayName({ language: "fr", short: true })
                + " " + d.monthName({ language: "fr" }) + " " + d.monthName({ language: "fr", short: true })
                + " | " + d.dayName({ language: "ro-RO" }) + " " + d.monthName({ language: "ro-RO" })
                + " | " + d.dayName({ language: "de" }) + " " + d.monthName({ language: "de" });
            """),
        ["d16_language_formats_and_default"] = ("joi 29 februarie 2024 | jeudi 29 février 2024 | Donnerstag 29 Februar 2024 | février", """
            const before = DateTime.language;
            DateTime.language = "ro";
            const d = DateTime.fromParts(2024, 2, 29, 13, 45, 30);
            const answer = d.format("dddd d MMMM yyyy") + " | " + d.format("dddd d MMMM yyyy", { language: "fr" })
                + " | " + d.format("dddd d MMMM yyyy", { language: "de" })
                + " | " + DateTime.fromParts(10000, 2, 1, 0, 0, 0).monthName({ language: "fr" });
            DateTime.language = before;
            return answer;
            """),
        ["d14_parts_out_of_range_carry_over"] = ("2025-01-01T00:00:00Z 2025-03-01T00:00:00Z 2023-12-01T00:00:00Z 2024-02-01T00:00:00Z 2023-12-31T00:00:00Z 2024-01-02T01:01:00Z 2023-11-01T00:00:00Z", """
            return DateTime.fromParts(2024, 13, 1, 0, 0, 0).toString() + " " + DateTime.fromParts(2024, 15, 1, 0, 0, 0).toString()
                + " " + DateTime.fromParts(2024, 0, 1, 0, 0, 0).toString() + " " + DateTime.fromParts(2024, 1, 32, 0, 0, 0).toString()
                + " " + DateTime.fromParts(2024, 1, 0, 0, 0, 0).toString() + " " + DateTime.fromParts(2024, 1, 1, 24, 60, 60).toString()
                + " " + DateTime.fromParts(2024, -1, 1, 0, 0, 0).toString();
            """),
        ["t01_timespan"] = ("1 1 172800000 -60 1500ms 1 -1 60", """
            return TimeSpan.fromSeconds(90).totalMinutes() + " " + TimeSpan.fromHours(25).totalDays() + " " + TimeSpan.fromDays(2).milliseconds
                + " " + TimeSpan.fromMinutes(-1).totalSeconds() + " " + TimeSpan.fromMilliseconds(1500).toString()
                + " " + TimeSpan.fromMilliseconds(1999).totalSeconds() + " " + TimeSpan.fromMilliseconds(-1999).totalSeconds()
                + " " + TimeSpan.fromHours(1).totalMinutes();
            """),

        // ---- Path ----------------------------------------------------------------------------------------------------
        ["p01_join"] = ("a/b a/b b /b C:/b a\\b a /b /", """
            return Path.join("a", "b") + " " + Path.join("a/", "b") + " " + Path.join("", "b") + " " + Path.join("a", "/b")
                + " " + Path.join("a", "C:/b") + " " + Path.join("a\\", "b") + " " + Path.join("a", "") + " " + Path.join("/", "b")
                + " " + Path.separator();
            """),
        ["p02_absolute"] = ("true true true true false false true false false", """
            return Path.isAbsolute("/a") + " " + Path.isAbsolute("C:/a") + " " + Path.isAbsolute("C:\\a") + " " + Path.isAbsolute("c:/a")
                + " " + Path.isAbsolute("a/b") + " " + Path.isAbsolute("C:a") + " " + Path.isAbsolute("\\a") + " " + Path.isAbsolute("")
                + " " + Path.isAbsolute("1:/a");
            """),
        ["p03_parts"] = ("c.txt [] c.txt b.txt | .gz [] [] [.] .json | a/b.tar .gitignore x/y | a/b [] / a/b a\\b", """
            return Path.fileName("a/b/c.txt") + " [" + Path.fileName("a/b/") + "] " + Path.fileName("c.txt") + " " + Path.fileName("a\\b.txt")
                + " | " + Path.extension("a/b.tar.gz") + " [" + Path.extension(".gitignore") + "] [" + Path.extension("a.b/c") + "] ["
                + Path.extension("file.") + "] " + Path.extension("a/.config.json")
                + " | " + Path.withoutExtension("a/b.tar.gz") + " " + Path.withoutExtension(".gitignore") + " " + Path.withoutExtension("x/y")
                + " | " + Path.directory("a/b/c.txt") + " [" + Path.directory("c.txt") + "] " + Path.directory("/c.txt")
                + " " + Path.directory("a/b/") + " " + Path.directory("a\\b\\c");
            """),
        ["p04_normalise"] = ("a/c a/b ../a /a a/b [.] [.] C:/b .. /b C:/a / []", """
            const none: string = null;
            return Path.normalise("a/./b/../c") + " " + Path.normalise("a//b") + " " + Path.normalise("../a") + " " + Path.normalise("/../a")
                + " " + Path.normalise("a\\b") + " [" + Path.normalise("./") + "] [" + Path.normalise("") + "] " + Path.normalise("C:/a/../b")
                + " " + Path.normalise("a/b/../../..") + " " + Path.normalise("\\a\\..\\b") + " " + Path.normalise("C:/../a")
                + " " + Path.normalise("/") + " [" + Path.normalise(none) + "]";
            """),

        // ---- Regex -----------------------------------------------------------------------------------------------------
        ["x01_find_and_groups"] = ("3 true false true 2 5 10-20 10-20 10 20 2 3-4 false [] 0 3-4", """
            const pair = Regex.compile("(\\d+)-(\\d+)");
            const text = "x 10-20 y 3-4";
            const m = pair.find(text, 0);
            const all = pair.findAll(text);
            const none = pair.find("nothing", 0);
            return pair.groupCount() + " " + pair.isMatch("10-20") + " " + pair.isMatch("ab") + " " + m.success + " " + m.start + " " + m.length
                + " " + m.value(text) + " " + m.groups.get(0) + " " + m.groups.get(1) + " " + m.groups.get(2) + " " + all.count()
                + " " + all.get(1).value(text) + " " + none.success + " [" + none.value("nothing") + "] " + none.groups.count()
                + " " + pair.find(text, 8).value(text);
            """),
        ["x02_patterns_and_replace"] = ("true b a#b#c a$1 none ll true false <a> true", """
            const m = Regex.compile("(a)|(b)").find("b", 0);
            const digits = Regex.compile("\\d+");
            return (m.groups.get(1) == null) + " " + m.groups.get(2) + " " + digits.replace("a1b22c", "#") + " " + digits.replace("a1", "$1")
                + " " + digits.replace("none", "#") + " " + Regex.compile("(\\w)\\1").find("hello", 0).value("hello")
                + " " + Regex.compile("foo(?=bar)").isMatch("foobar") + " " + Regex.compile("foo(?=bar)").isMatch("foobaz")
                + " " + Regex.compile("<.+?>").find("<a><b>", 0).value("<a><b>") + " " + Regex.compile("^\\s*$").isMatch("   ");
            """),
        ["x03_positions_are_code_points"] = ("1 1 b 2 3 3 1 2 éé 2", """
            const b = Regex.compile("b");
            const text = "😀b😀b";
            const first = b.find(text, 0);
            const all = b.findAll(text);
            const word = Regex.compile("(é+)").find("😀éé!", 0);
            return first.start + " " + first.length + " " + first.value(text) + " " + all.count() + " " + all.get(1).start
                + " " + b.find(text, 2).start + " " + word.start + " " + word.length + " " + word.groups.get(1)
                + " " + Regex.compile("😀").findAll(text).count();
            """),

        // ---- Uri -------------------------------------------------------------------------------------------------------
        ["u01_parse"] = ("true https example.com 8080 /a/b x=1&y=two%20words&z=a+b frag 1 two words a b 3 https://example.com:8080/a/b?x=1&y=two%20words&z=a+b#frag", """
            let ok = false;
            const u = Uri.parse("https://example.com:8080/a/b?x=1&y=two%20words&z=a+b#frag", out ok);
            const q = u.queryValues();
            return ok + " " + u.scheme + " " + u.host + " " + u.port + " " + u.pathPart + " " + u.query + " " + u.fragment + " " + q.get("x")
                + " " + q.get("y") + " " + q.get("z") + " " + q.count() + " " + u.toString();
            """),
        ["u02_defaults_and_case"] = ("true 443 / https://example.com/ 80 http://a.b/c https example.com 443 https://example.com/x true 80", """
            let ok = false;
            const a = Uri.parse("https://example.com", out ok);
            const okA = ok;
            const b = Uri.parse("http://a.b/c", out ok);
            const c = Uri.parse("HTTPS://Example.COM/x", out ok);
            const d = Uri.parse("ftp://files.example.com/f.txt", out ok);
            return okA + " " + a.port + " " + a.pathPart + " " + a.toString() + " " + b.port + " " + b.toString() + " " + c.scheme
                + " " + c.host + " " + c.port + " " + c.toString() + " " + ok + " " + d.port;
            """),
        ["u03_what_is_not_a_url"] = ("false false false false false true [::1] 8080 false", """
            let ok = true;
            Uri.parse("not a url", out ok);
            const a = ok;
            Uri.parse("http://", out ok);
            const b = ok;
            Uri.parse("http://host:-1/", out ok);
            const c = ok;
            Uri.parse("http://host:99999/", out ok);
            const d = ok;
            Uri.parse("http://host:abc/", out ok);
            const e = ok;
            const v6 = Uri.parse("http://[::1]:8080/x", out ok);
            const f = ok;
            Uri.parse("", out ok);
            return a + " " + b + " " + c + " " + d + " " + e + " " + f + " " + v6.host + " " + v6.port + " " + ok;
            """),
        ["u04_encode_decode"] = ("a%20b%26c%3Dd%2F%C3%A9 -_.~AZaz09 a b c é 100% %zz x y/ü😀 %F0%9F%98%80", """
            return Uri.encode("a b&c=d/é") + " " + Uri.encode("-_.~AZaz09") + " " + Uri.decode("a%20b+c") + " " + Uri.decode("%C3%A9")
                + " " + Uri.decode("100%") + " " + Uri.decode("%zz") + " " + Uri.decode(Uri.encode("x y/ü😀")) + " " + Uri.encode("😀");
            """),

        // ---- Platform --------------------------------------------------------------------------------------------------
        ["y01_platform"] = ("true true true", """
            const first = Platform.randomBits();
            let positive = true;
            let varied = false;
            for (let i = 0; i < 100; i++)
            {
                const r = Platform.randomBits();
                if (r < 0L) { positive = false; }
                if (r != first) { varied = true; }
            }
            return positive + " " + varied + " " + (Platform.unixMilliseconds() > 1700000000000L);
            """),

        // ---- TOML and XML (read, worked on and written natively) ------------------------------------------------
        ["t01_toml_parse"] = ("Example localhost 8081 false 64 title,server host,port,secure,limits 2", """
            const doc = TOML.parse("# settings\ntitle = \"Example\" # the name\n[server]\nhost = 'localhost'\nport = 8080\nsecure = false\n[server.limits]\nplayers = 64\n");
            const server = doc.getTable("server");
            return doc.getString("title") + " " + server.getString("host") + " " + (server.getInt("port") + 1) + " " + server.getBool("secure", true)
                + " " + doc.getInt("server.limits.players") + " " + string.join(",", doc.keys()) + " " + string.join(",", server.keys()) + " " + doc.count;
            """),
        ["t02_toml_strings"] = ("[C:\\raw\\path] [Roses\nare red] [keep \\n as is] [] 1 true true false\na = \"tab\\there \\\"q\\\" \\\\ é😀\"\nb = \"C:\\\\raw\\\\path\"\nc = \"Roses\\nare red\"\nd = \"keep \\\\n as is\"\ne = \"\"\n\"quoted key\" = 1\n", """
            const q = "\"";
            const doc = TOML.parse("a = \"tab\\there \\\"q\\\" \\\\ \\u00e9\\U0001F600\"\nb = 'C:\\raw\\path'\nc = " + q + q + q + "\nRoses\nare \\\n    red" + q + q + q + "\nd = '''\nkeep \\n as is'''\ne = \"\"\n\"quoted key\" = 1\n");
            const inner = doc["c"];
            return "[" + doc.getString("b") + "] [" + doc.getString("c") + "] [" + doc.getString("d") + "] [" + doc.getString("e") + "] " + doc.getInt("\"quoted key\"")
                + " " + (doc.getString("a") == "tab\there \"q\" \\ é😀") + " " + (inner is string) + " " + (doc.getTable("nothing") is TomlTable) + "\n" + doc;
            """),
        ["t03_toml_numbers"] = ("a:int=17 b:int=0 c:int=1000000 d:long=3735928559 e:int=493 f:int=13 g:long=9000000000 h:double=3.25 i:double=-1000.0 j:double=6.626E-34 k:double=Infinity l:double=-Infinity m:double=NaN n:string=2024-05-01 o:string=07:32:00 p:string=1979-05-27 07:32:00Z \na = 17\nb = 0\nc = 1000000\nd = 3735928559\ne = 493\nf = 13\ng = 9000000000\nh = 3.25\ni = -1000.0\nj = 6.626E-34\nk = inf\nl = -inf\nm = nan\nn = \"2024-05-01\"\no = \"07:32:00\"\np = \"1979-05-27 07:32:00Z\"\n", """
            function kind(v: TomlValue?): string {
              if (v is int) { return "int=" + v; }
              if (v is long) { return "long=" + v; }
              if (v is double) { return "double=" + v; }
              if (v is bool) { return "bool=" + v; }
              if (v is string) { return "string=" + v; }
              return "other";
            }
            const doc = TOML.parse("a = +17\nb = -0\nc = 1_000_000\nd = 0xDEAD_beef\ne = 0o755\nf = 0b1101\ng = 9_000_000_000\nh = 3.25\ni = -1e3\nj = 6.626e-34\nk = inf\nl = -inf\nm = nan\nn = 2024-05-01\no = 07:32:00\np = 1979-05-27 07:32:00Z\n");
            const parts: string[] = [];
            let said = "";
            foreach (const key in doc.keys()) { said = said + key + ":" + kind(doc[key]) + " "; }
            return said + "\n" + doc;
            """),
        ["t04_toml_tables"] = ("3 1 [\"chat\", \"commands\"] 0 1 2 [1, [2, 3]] true\n[a.b.c]\nd = 1\n\n[a.e]\nx = 1\n\n[a.e.y]\nz = [1, [2, 3]]\n\n[a.site]\n\"google.com\" = true\n\n[[mods]]\nname = \"Examples\"\n\n[mods.load]\norder = 1\n\n[[mods]]\nname = \"Console\"\ntags = [\"chat\", \"commands\"]\n\n[[mods]]\n", """
            const doc = TOML.parse("[[mods]]\nname = \"Examples\"\n[mods.load]\norder = 1\n[[mods]]\nname = \"Console\"\ntags = [\"chat\", \"commands\",]\n[[mods]]\n[a.b.c]\nd = 1\n[a]\ne = { x = 1, y = { z = [1, [2, 3]] } }\nsite.\"google.com\" = true\n");
            const mods = doc.getArray("mods");
            let said = mods.length + " " + mods.getTable(0).getInt("load.order") + " " + mods.getTable(1).getArray("tags") + " " + mods.getTable(2).count
                + " " + doc.getInt("a.b.c.d") + " " + doc.getInt("a.e.y.z[1][0]") + " " + doc.getArray("a.e.y.z") + " " + doc.getBool("a.site.\"google.com\"");
            return said + "\n" + doc;
            """),
        ["t05_toml_stringify"] = ("title = \"Ada \\\"the\\\" first\"\nlevel = 3\nratio = 2.0\nsmall = 0.5\non = true\nlist = [1, 2]\nwords = [\"a b\", \"c\"]\n\"odd key\" = \"x\"\n\n[owner]\nname = \"Bo\"\n\n[owner.stats]\nhp = 10\n\n[deep.only]\nleaf = 1\n\n[empty]\n\n[[items]]\nid = 1\n\n[[items]]\nid = 2\n\n[items.tags]\nrare = true\n---\ntrue", """
            const doc = new TomlTable()
                .set("title", "Ada \"the\" first").set("level", 3).set("ratio", 2.0).set("small", 0.5).set("on", true)
                .set("list", new TomlArray().add(1).add(2)).set("words", new TomlArray().add("a b").add("c"))
                .set("owner.name", "Bo").set("owner.stats.hp", 10).set("deep.only.leaf", 1)
                .set("items", new TomlArray().add(new TomlTable().set("id", 1)).add(new TomlTable().set("id", 2).set("tags.rare", true)))
                .set("\"odd key\"", "x").set("empty", new TomlTable());
            const text = TOML.stringify(doc);
            const back = TOML.parse(text);
            return text + "---\n" + (TOML.stringify(back) == text);
            """),
        ["t06_toml_mistakes"] = ("TOML line 1: expected a value at the end\nTOML line 2: 'a' is already defined\nTOML line 2: table 't' is already defined\nTOML line 1: a string is not closed\nTOML line 1: '01' has a leading zero\nTOML line 1: expected the line to end, found 'b'\nTOML line 1: expected ',' or ']' in an array at the end\nTOML line 1: '1_' is not a number\nTOML line 2: table 'a' is already defined\nTOML line 1: unknown escape '\\q'\nTOML line 3: 'x' is already defined\nTOML: 'a' is a string, not an int\nTOML: 'big' is a long, not an int\nTOML: 'a' is a string, not a table\nTOML: item [0] is an int, not a string\nindex 3 is outside the array (its length 1)\nthe path 'a..b': a key is empty\n'a' is not a table\n't.n[0]' is not a table\nTOML.stringify went deeper than 512 (a table holding itself?)\ntrue true false", """
            let said = "";
            foreach (const bad in ["a = ", "a = 1\na = 2", "[t]\n[t]", "a = \"x", "a = 01", "a = 1 b = 2", "x = [1, 2", "x = 1_", "a = 1\n[a]", "x = \"\\q\"", "[x]\ny = 1\n[[x]]"]) {
              try { TOML.parse(bad); said = said + "no error: " + bad + "\n"; } catch (FormatException e) { said = said + e.message() + "\n"; }
            }
            const doc = TOML.parse("a = \"x\"\nbig = 9000000000\n[t]\nn = [1]");
            try { doc.getInt("a"); } catch (InvalidCastException e) { said = said + e.message() + "\n"; }
            try { doc.getInt("big"); } catch (InvalidCastException e) { said = said + e.message() + "\n"; }
            try { doc.getTable("a"); } catch (InvalidCastException e) { said = said + e.message() + "\n"; }
            try { doc.getArray("t.n").getString(0); } catch (InvalidCastException e) { said = said + e.message() + "\n"; }
            try { doc.getArray("t.n").get(3); } catch (OutOfRangeException e) { said = said + e.message() + "\n"; }
            try { doc.get("a..b"); } catch (FormatException e) { said = said + e.message() + "\n"; }
            try { doc.set("a.b", 1); } catch (InvalidOperationException e) { said = said + e.message() + "\n"; }
            try { doc.set("t.n[0].x", 1); } catch (InvalidOperationException e) { said = said + e.message() + "\n"; }
            const loop = new TomlTable();
            loop.set("self", loop);
            try { TOML.stringify(loop); } catch (FormatException e) { said = said + e.message() + "\n"; }
            const t = doc["t"];
            said = said + (t is TomlTable) + " " + (doc["t.n"] is TomlArray) + " " + (doc["a"] is TomlTable);
            return said;
            """),
        ["t07_toml_paths"] = ("8080 Console chat true true true true false true false true 9091 true\n[server]\nport = 9090\nhost = \"localhost\"\nextra = true\n\n[site]\n\n[limits.players]\nmax = 64\n\n[[mods]]\nname = \"Foundation\"\n\n[[mods]]\nname = \"Console\"\ntags = [\"commands\"]\n", """
            const doc = TOML.parse("[server]\nport = 8080\n[[mods]]\nname = \"Examples\"\n[[mods]]\nname = \"Console\"\ntags = [\"chat\", \"cmd\"]\n[site]\n\"example.com\" = true\n");
            let said = doc["server.port"] + " " + doc["mods[1].name"] + " " + doc["mods[1].tags[0]"] + " " + doc["site.\"example.com\""]
                + " " + (doc["server.nothing.deeper"] == null) + " " + (doc["mods[5]"] == null) + " " + doc.has("server.port") + " " + doc.has("server.host");
            doc["server.port"] = 9090;
            doc["server.host"] = "localhost";
            doc["limits.players.max"] = 64;
            doc["mods[0].name"] = "Foundation";
            doc["mods[1].tags[1]"] = "commands";
            said = said + " " + doc.remove("site.\"example.com\"") + " " + doc.remove("site.gone") + " " + doc.remove("mods[1].tags[0]");
            const port = doc.getTable("server").getInt("port");
            const same = doc.getTable("server");
            same.set("extra", true);
            return said + " " + (port + 1) + " " + doc.getBool("server.extra") + "\n" + doc;
            """),
        ["x01_xml_parse"] = ("inventory Ada 12 true 3 1:Torch 2:Rope svg:icon [] 3 3", """
            const root = XML.parse("<?xml version=\"1.0\"?>\n<!DOCTYPE inventory [ <!ELEMENT inventory ANY> ]>\n<!-- saved -->\n<inventory owner=\"Ada\" slots='12'>\n  <item id=\"1\" count=\"3\">Torch</item>\n  <item id=\"2\">Rope</item>\n  <svg:icon/>\n  <?skip me?>\n</inventory>\n<!-- end -->\n");
            let said = root.name + " " + root["owner"] + " " + root["slots"] + " " + (root["missing"] == null) + " " + root.count();
            foreach (const item in root.children("item")) { said = said + " " + item["id"] + ":" + item.text; }
            said = said + " " + root[2].name + " [" + root.text + "] " + root[0]["count"] + " " + root.children().length;
            return said;
            """),
        ["x02_xml_text"] = ("[a & b <] [Fish & chips <3 A😀 after <raw> & ] [bold] [Fish & chips <3 A😀 after <raw> & bold] true", """
            const root = XML.parse("<note lang=\"a &amp; b &#x3C;\">  Fish &amp; chips &lt;3 &#65;&#x1F600;  <b>bold</b> after <![CDATA[<raw> & ]]><!-- no --></note>");
            return "[" + root["lang"] + "] [" + root.text + "] [" + root[0].text + "] [" + root.innerText() + "] " + (XML.parse("<a>  spaced  </a>").text == "  spaced  ");
            """),
        ["x03_xml_build"] = ("<save version=\"2\" name=\"A &quot;q&quot; &amp; &lt;b&gt;\">\n  <player x=\"1.5\" alive=\"true\" big=\"9000000000\">\n    <health/>\n  </player>\n  <note>1 &lt; 2 &amp; 3</note>\n</save>\n<save version=\"2\" name=\"A &quot;q&quot; &amp; &lt;b&gt;\"><player x=\"1.5\" alive=\"true\" big=\"9000000000\"><health/></player><note>1 &lt; 2 &amp; 3</note></save>\ntrue A \"q\" & <b> &lt;&apos;&amp;&apos;&gt; x,alive,big 2 <player x=\"1.5\" alive=\"true\" big=\"9000000000\">\n  <health/>\n</player>", """
            const save = new XmlElement("save").set("version", 2).set("name", "A \"q\" & <b>");
            const player = new XmlElement("player").set("x", 1.5).set("alive", true).set("big", 9000000000);
            player.add(new XmlElement("health"));
            save.add(player).add(new XmlElement("note", "1 < 2 & 3"));
            save["gone"] = "soon";
            save["gone"] = null;
            const text = XML.stringify(save);
            const back = XML.parse(text);
            return text + "\n" + XML.stringify(save, "") + "\n" + (XML.stringify(back) == text) + " " + back["name"] + " " + XML.escape("<'&'>")
                + " " + string.join(",", player.attributes()) + " " + save.count + " " + player.toString();
            """),
        ["x04_xml_mistakes"] = ("XML line 1: expected the root element at the end\nXML line 1: <a> is not closed\nXML line 1: <a> is closed by </b>\nXML line 1: expected a quoted value for 'x', found '1'\nXML line 1: only one root element is allowed, found '<'\nXML line 1: unknown entity '&nope;'\nXML line 1: 'x' is given twice\nXML line 1: a comment is not closed\nXML line 1: expected the root element, found 't'\nXML line 1: '<' in the value of 'x'\nan element without a name cannot be written\nan element cannot hold itself or one it is inside\nOutOfRangeException: <a> has no child [0] (it has 0)", """
            let said = "";
            foreach (const bad in ["", "<a>", "<a></b>", "<a x=1/>", "<a/><b/>", "<a>&nope;</a>", "<a x=\"1\" x=\"2\"/>", "<a><!-- open</a>", "text", "<a x=\"<\"/>"]) {
              try { XML.parse(bad); said = said + "no error: " + bad + "\n"; } catch (FormatException e) { said = said + e.message() + "\n"; }
            }
            try { XML.stringify(new XmlElement("")); } catch (FormatException e) { said = said + e.message() + "\n"; }
            const a = new XmlElement("a");
            const b = new XmlElement("b");
            a.add(b);
            try { b.add(a); } catch (InvalidOperationException e) { said = said + e.message() + "\n"; }
            try { const none = XML.parse("<a/>")[0]; said = said + none.name; } catch (Exception e) { said = said + e.getType().name + ": " + e.message(); }
            return said;
            """),
        ["x05_xml_work"] = ("Ash true hi Ash Birch Cedar .town .town .town true false 1 false true true\n<world><region><town name=\"Ash\"/><town name=\"Dune\"/></region><region name=\"south\">warm<town name=\"Cedar\"/></region><note>hi</note></world>", """
            const root = XML.parse("<world><region name=\"north\"><town name=\"Ash\"/><town name=\"Birch\"/></region><region name=\"south\"><town name=\"Cedar\"/></region><note>hi</note></world>");
            let said = root.find("region/town")["name"] + " " + (root.find("region/castle") == null) + " " + root.find("note").text;
            foreach (const town in root.findAll("region/town")) { said = said + " " + town["name"]; }
            foreach (const any_ in root.findAll("*/*")) { said = said + " ." + any_.name; }
            const north = root[0];
            const birch = north[1];
            said = said + " " + north.remove(birch) + " " + north.remove(birch) + " " + north.count();
            north.add(new XmlElement("town").set("name", "Dune"));
            root[1].text = "warm";
            said = said + " " + root.removeAttribute("none") + " " + north.removeAttribute("name") + " " + (north["name"] == null);
            return said + "\n" + XML.stringify(root, "");
            """),
    };
}
