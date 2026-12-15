namespace ASL.Tests.Language;

/// <summary>Text every way it is written and asked: the string's own methods, `Strings`, `Char`, `StringBuilder`,
/// `Format` and interpolation holes, literals (escapes, raw strings), concatenation, and how numbers print. Positions
/// and lengths are code points throughout ("😀".length is 1). Each case returns what it computed; it has to be exactly
/// this.</summary>
public class TextTests
{
    private const string Prelude = """
        import { List } from System.Collections;
        import { Strings, Numbers, StringBuilder } from System.Text;
        import { Exception, FormatException, OutOfRangeException } from System;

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

    private static string Run(string source)
    {
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = "case.asl" });
        return script.RunUntilSettled(script.Run())?.ToString() ?? "";
    }

    [Fact]
    public void TextTooLongToMakeIsAnExceptionNotAProcessOutOfMemory()
    {
        Assert.Equal("caught caught", Run("""
            let a = "";
            try { Strings.repeat("ab", 2000000000); a = "made"; } catch (OutOfRangeException e) { a = "caught"; }
            let b = "";
            try { Strings.padLeft("x", 2000000000, "ab"); b = "made"; } catch (OutOfRangeException e) { b = "caught"; }
            return a + " " + b;
            """));
    }

    [Fact]
    public void NumbersAreFormattedAsAmericanEnglishEverywhere()
    {
        Assert.Equal("1,234.500 12.345% -$3.50 0.25", Run("""
            return Format.of(1234.5, "N") + " " + Format.of(0.12345, "P") + " " + Format.of(-3.5, "C") + " " + $"{0.251:0.00}";
            """));
    }

    [Fact]
    public void ABadNumberFormatIsAFormatException()
    {
        Assert.Equal("'Q' is not a number format", Run("""
            try { Format.of(1.5, "Q"); return "formatted"; } catch (FormatException e) { return e.message(); }
            """));
    }

    [Fact]
    public void AnIndexOutsideAStringIsAnExceptionThatSaysWhere()
    {
        string answer = Run("""
            const text = "abc";
            try { const c = text[3]; return "read"; } catch (OutOfRangeException e) { return e.message(); }
            """);
        Assert.Contains("3", answer, StringComparison.Ordinal);
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["type_handle_prints_name"] = ("Dog Dog int", """
            class Dog { } return "" + typeof(Dog) + " " + new Dog().getType() + " " + typeof(int);
            """),
        ["percent_uses_english_pattern"] = ("25% -25% 25.00%", """
            return $"{0.25:P0} {-0.25:P0} {0.25:P2}";
            """),
        ["join_arrays_and_lists_of_values"] = ("1,2|a,z|3,4|x,5", """
            return string.join(",", [1, 2]) + "|" + string.join(",", ['a', 'z'])
            + "|" + string.join(",", new List<int> { 3, 4 }) + "|" + string.join(",", new any[] { "x", 5 });
            """),
        ["substring_to_end"] = ("world 😀b []", """
            return "hello world".substring(6) + " " + "a😀b".substring(1) + " [" + "abc".substring(7) + "]";
            """),
        ["join_reads_each_list_item_once"] = ("1,2 2 1", """
            class Counted extends List<int>
            {
                public reads: int;
                public lengths: int;
                public Counted() { super(); }
                public function get(index: int): int { self.reads++; return super.get(index); }
                public function count(): int { self.lengths++; return super.count(); }
            }
            const items = new Counted(); items.add(1); items.add(2);
            return string.join(",", items) + " " + items.reads + " " + items.lengths;
            """),
        ["string_builder_appends_values"] = ("1cz", """
            const b = new StringBuilder(); const c: any = 'z';
            b.append(1).append('c').append(c).append(null); return "" + b;
            """),
        // ---- the string's own methods ---------------------------------------------------------------------------
        ["s01_methods"] = ("HELLO hello [x] ell 2 -1 true false true heLLo a, b 3 b c 3 -1 0 1", """
            return "Hello".toUpper() + " " + "Hello".toLower() + " [" + "  x  ".trim() + "] " + "hello".substring(1, 3)
                + " " + "hello".indexOf("l") + " " + "hello".indexOf("z") + " " + "hello".contains("ell") + " " + "hello".startsWith("He")
                + " " + "hello".endsWith("lo") + " " + "hello".replace("l", "L") + " " + ", ".join(["a", "b"]) + " " + "a,b,c".split(",").length
                + " " + "abc".charAt(1) + " " + "abc"[2] + " " + "abc".length + " " + "abc".compareTo("abd") + " " + "abc".compareTo("abc")
                + " " + "b".compareTo("a");
            """),
        ["s02_unicode"] = ("2 é 😀 2 É àé x STRAßE 1 😀", """
            return "😀é".length + " " + "😀é".charAt(1) + " " + "a😀b".substring(1, 1) + " " + "a😀b".indexOf("b") + " " + "é".toUpper()
                + " " + "ÀÉ".toLower() + " " + "😀x"[1] + " " + "straße".toUpper() + " " + "😀".length + " " + "x😀".substring(1, 5);
            """),
        ["s03_bounds_are_clamped"] = ("[c] [] [] [] 0 [] 0", """
            return "[" + "abc".substring(2, 5) + "] [" + "abc".substring(5, 1) + "] [" + "abc".substring(-1, 2) + "] [" + "abc".substring(1, 0)
                + "] " + (int)"abc".charAt(5) + " [" + "".trim() + "] " + "".length;
            """),
        ["s04_split_join_replace"] = ("4:a|b||c 1:abc 1:[] x--y a.b.c xx ba", """
            const parts = "a,b,,c".split(",");
            const whole = "abc".split("");
            const empty = "".split(",");
            return parts.length + ":" + "|".join(parts) + " " + whole.length + ":" + whole[0] + " " + empty.length + ":[" + empty[0] + "] "
                + "-".join(["x", "", "y"]) + " " + "a b c".replace(" ", ".") + " " + "abab".replace("ab", "x") + " " + "aaa".replace("aa", "b");
            """),

        // ---- Strings --------------------------------------------------------------------------------------------
        ["s05_empty_join_repeat"] = ("true true false | a, b, c | x-y | [] | ababab [] [] 😀😀", """
            const parts = new List<string>();
            parts.add("x");
            parts.add("y");
            return Strings.isEmpty("") + " " + Strings.isEmpty(null) + " " + Strings.isEmpty(" ")
                + " | " + Strings.join(", ", ["a", "b", "c"]) + " | " + Strings.join("-", parts) + " | [" + Strings.join("-", new string[0])
                + "] | " + Strings.repeat("ab", 3) + " [" + Strings.repeat("x", 0) + "] [" + Strings.repeat("x", -2) + "] " + Strings.repeat("😀", 2);
            """),
        ["s06_pad_to_exactly_the_width"] = ("007|ab...|abc|xyxa|axyx|  é|0😀|a|😀😀a|-7", """
            return Strings.padLeft("7", 3, "0") + "|" + Strings.padRight("ab", 5, ".") + "|" + Strings.padLeft("abc", 2, "*")
                + "|" + Strings.padLeft("a", 4, "xy") + "|" + Strings.padRight("a", 4, "xy") + "|" + Strings.padLeft("é", 3, " ")
                + "|" + Strings.padLeft("😀", 2, "0") + "|" + Strings.padLeft("a", 3, "") + "|" + Strings.padLeft("a", 3, "😀")
                + "|" + Strings.padLeft("-7", -5, "0");
            """),
        ["s07_last_index_of"] = ("3 -1 1 3 3 -1", """
            return Strings.lastIndexOf("a/b/c", "/") + " " + Strings.lastIndexOf("abc", "x") + " " + Strings.lastIndexOf("aaa", "aa")
                + " " + Strings.lastIndexOf("😀a😀a", "a") + " " + Strings.lastIndexOf("abc", "") + " " + Strings.lastIndexOf(null, "a");
            """),
        ["s08_white_space_is_unicodes"] = ("[a b  ] [  a b] [x] [] [x] [x] [x] true true false", """
            return "[" + Strings.trimStart("  a b  ") + "] [" + Strings.trimEnd("  a b  ") + "] [" + Strings.trimStart("\t\n x") + "] ["
                + Strings.trimStart("") + "] [" + " x ".trim() + "] [" + Strings.trimStart(" x") + "] [" + Strings.trimEnd("x ")
                + "] " + Strings.isBlankText("  \r\n") + " " + Strings.isBlankText(null) + " " + Strings.isBlankText(" a ");
            """),
        ["s09_slice"] = ("ell llo he lo [] 😀 [] []", """
            const none: string = null;
            return Strings.slice("hello", 1, 3) + " " + Strings.slice("hello", -3, 3) + " " + Strings.slice("hello", -10, 2)
                + " " + Strings.slice("hello", 3, 10) + " [" + Strings.slice("hello", 10, 2) + "] " + Strings.slice("😀ab", 0, 1)
                + " [" + Strings.slice("hello", 1, -1) + "] [" + Strings.slice(none, 0, 1) + "]";
            """),
        ["s10_reverse_and_compare"] = ("cba b😀a [] | true true 0 true true 0 true true true", """
            return Strings.reverse("abc") + " " + Strings.reverse("a😀b") + " [" + Strings.reverse("") + "] | " + (Strings.compare("a", "b") < 0)
                + " " + (Strings.compare("b", "a") > 0) + " " + Strings.compare("a", "a") + " " + (Strings.compare(null, "a") < 0)
                + " " + (Strings.compare("a", null) > 0) + " " + Strings.compare(null, null) + " " + (Strings.compare("Z", "a") < 0)
                + " " + (Strings.compare("�", "😀") < 0) + " " + (Strings.compare("ab", "abc") < 0);
            """),
        ["s11_lines_and_split_into"] = ("3:abc 1 0 2 2:[][] | 4 1", """
            const a = Strings.lines("a\nb\r\nc");
            const e = Strings.lines("\n\n");
            return a.length + ":" + a[0] + a[1] + a[2] + " " + Strings.lines("a\n").length + " " + Strings.lines("").length
                + " " + Strings.lines("a\rb").length + " " + e.length + ":[" + e[0] + "][" + e[1] + "] | "
                + Strings.splitInto(",", "a,b,,c").count() + " " + Strings.splitInto(",", "").count();
            """),

        // ---- Char ---------------------------------------------------------------------------------------------
        ["c01_char"] = ("true false true false true false false true true true false true false true true false | AÉж1 true Z 😀 1", """
            return Char.isDigit('5') + " " + Char.isDigit('a') + " " + Char.isLetter('é') + " " + Char.isLetter('1') + " " + Char.isLetter('ж')
                + " " + Char.isLetter('😀') + " " + Char.isLetterOrDigit('_') + " " + Char.isLetterOrDigit('7') + " " + Char.isWhiteSpace(' ')
                + " " + Char.isWhiteSpace('\t') + " " + Char.isWhiteSpace('x') + " " + Char.isUpper('A') + " " + Char.isUpper('a')
                + " " + Char.isLower('a') + " " + Char.isPunctuation('!') + " " + Char.isPunctuation('a')
                + " | " + Char.toUpper('a') + Char.toUpper('é') + Char.toLower('Ж') + Char.toUpper('1') + " " + char.isLetter('q')
                + " " + char.toUpper('z') + " " + '😀' + " " + ("" + '😀').length;
            """),

        // ---- StringBuilder ------------------------------------------------------------------------------------
        ["b01_string_builder"] = ("abc\n😀|5 []0 x", """
            const b = new StringBuilder();
            b.append("a").append("b").appendLine("c").append(null).append("😀");
            const first = b.toString() + "|" + b.length();
            b.clear();
            const second = "[" + b.toString() + "]" + b.length();
            b.append("x");
            return first + " " + second + " " + b.toString();
            """),

        // ---- Format and holes ---------------------------------------------------------------------------------
        ["f01_format_of"] = ("1234.57 1,235 25.6% 000000FF 007 -007 1.23E+004 1.5 text ff 1,234,567 50% 3.00 |    ab|ab   |abcdef|  é", """
            return Format.of(1234.5678, "0.00") + " " + Format.of(1234.6, "N0") + " " + Format.of(0.256, "P1") + " " + Format.of(255, "X8")
                + " " + Format.of(7, "D3") + " " + Format.of(-7, "D3") + " " + Format.of(12345.678, "E2") + " " + Format.of(1.5f, "0.0")
                + " " + Format.of("text", "Q") + " " + Format.of(255L, "x") + " " + Format.of(1234567, "N0") + " " + Format.of(0.5, "P0")
                + " " + Format.of(3, "0.00") + " | " + Format.aligned("ab", 5) + "|" + Format.aligned("ab", -5) + "|" + Format.aligned("abcdef", 3)
                + "|" + Format.aligned("é", 3);
            """),
        ["f02_interpolation_holes"] = ("[  12,345] [26%] [3.14] [007] [ann   ] [  ann] [12345] [3.14159] [2 + 3 = 5] [b] {x} [1,2] q", """
            const gold = 12345;
            const ratio = 0.256;
            const x = 3.14159;
            const id = 7;
            const name = "ann";
            const a = 2;
            const b = 3;
            const items = [1, 2];
            return $"[{gold,8:N0}] [{ratio:P0}] [{x:0.00}] [{id:D3}] [{name,-6}] [{name,5}] [{gold}] [{x}] [{a} + {b} = {a + b}] [{(a > b ? "a" : "b")}] {{x}} {items} {"q"}";
            """),

        ["f03_string_format"] = ("Ada hehe 42|[    7] [7    ] 3.14 {x}|Ada!|a, b|007|'{2}' wants argument 2, and 1 were given|'}' at 1 closes no hole; write '}}' for a brace", """
            const name = "Ada";
            let caught = "";
            try { string.format("{2}", 1); } catch (FormatException e) { caught = e.message(); }
            let stray = "";
            try { String.format("a}b"); } catch (FormatException e) { stray = e.message(); }
            return string.format("{0} hehe {1}", name, 42) + "|" + String.format("[{0,5}] [{0,-5}] {1:0.00} {{x}}", 7, 3.14159)
                + "|" + string.format("{0}!", name) + "|" + String.join(", ", ["a", "b"]) + "|" + String.padLeft("7", 3, "0")
                + "|" + caught + "|" + stray;
            """),

        // ---- literals and joining -----------------------------------------------------------------------------
        ["l01_escapes"] = ("3 1 \"q\" true 1 ' true 2 😀 true", """
            return "a\tb".length + " " + "\\".length + " " + "\"q\"" + " " + ("é" == "é") + " " + "\n".length + " " + '\''
                + " " + ("\U0001F600" == "😀") + " " + "😀x".length + " " + "😀" + " " + ("😀" == "😀");
            """),
        ["l02_raw_strings"] = ("a \"quoted\" b|12 one\n  two|9 [x\\n]", """"
            const single = """a "quoted" b""";
            const block = """
                one
                  two
                """;
            const escaped = """x\n""";
            return single + "|" + single.length + " " + block + "|" + block.length + " [" + escaped + "]";
            """"),
        ["l04_verbatim_strings"] = ("C:\\saves\\new|say \"hi\"|45|Ada at C:\\3.50 \"q\" {b}|Ada\\n", """"
            const name = "Ada";
            const hp = 3.5;
            const two = @"two
            lines";
            return @"C:\saves\new" + "|" + @"say ""hi""" + "|" + two.substring(0, 4).length + two.substring(4).trim().length + "|"
                + $@"{name} at C:\{hp:0.00} ""q"" {{b}}" + "|" + @$"{name}\n";
            """"),
        ["l03_joining_values"] = ("12 3 1.5 3.0 true c 10000000000 [] [null] [x]", """
            const none: string = null;
            let maybe: any = null;
            return "" + 1 + 2 + " " + (1 + 2) + " " + ("" + 1.5) + " " + ("" + 3.0) + " " + ("" + true) + " " + ("" + 'c')
                + " " + ("" + 10000000000L) + " [" + none + "] [" + maybe + "] [" + (none ?? "x") + "]";
            """),

        ["concat_integer_limits"] = ("-2147483648/-9223372036854775808:0,-7|42/0:-2147483648,9223372036854775807", """
            function row(a: int, b: long, c: int, d: long): string
            {
                return "" + a + "/" + b + $":{c},{d}";
            }
            return row(int.minValue, long.minValue, 0, -7L) + "|" + row(42, 0L, int.minValue, long.maxValue);
            """),
        ["concat_typed_nulls"] = ("[][null][null]|-2:0", """
            function show(text: string, boxed: any, number: int?): string
            {
                return "[" + text + "][" + boxed + "][" + number + "]|" + -2 + ":" + 0;
            }
            return show(null, null, null);
            """),
        ["concat_split_surrogate"] = ("é😀🚀-7|5|😀|2", """
            function join(high: string, gap: string, low: string, n: int): string
            {
                const text = "é" + high + gap + low + $"🚀{n}";
                return $"{text}|{text.length}|{text[1]}|{text.indexOf("🚀")}";
            }
            return join("\uD83D", null, "\uDE00", -7);
            """),
        ["concat_operand_snapshots"] = ("n=1,1,2|2:3:3|3", """
            let n = 1;
            const before = "n=" + n + "," + n++ + "," + n;
            const after = $"{n}:{++n}:{n}";
            return before + "|" + after + "|" + n;
            """),
        ["concat_conversion_before_call"] = ("[1,2]|2|[8,3]", """
            function update(items: int[]): int
            {
                items[0] = 8;
                return items[1]++;
            }
            const items = [1, 2];
            return "" + items + "|" + update(items) + "|" + items;
            """),
        ["concat_conditional_operands"] = ("#3:L3/4|#3:R4/4", """
            function label(left: bool, n: int): string
            {
                return "#" + n + ":" + (left ? "L" + n++ : "R" + ++n) + "/" + n;
            }
            return label(true, 3) + "|" + label(false, 3);
            """),
        ["concat_reuse_prefix"] = ("item-1/item-2/item-3|item-1/item-2", """
            let text = "item-1";
            let saved = "";
            for (let i = 2; i <= 3; i++)
            {
                text = text + "/item-" + i;
                if (i == 2) saved = text;
            }
            return text + "|" + saved;
            """),

        // ---- how numbers print ----------------------------------------------------------------------------------
        ["n01_reals"] = ("3.0 1.5 0.30000000000000004 -0.0 123456789.0 1E+21 1E-07 1.7976931348623157E+308 Infinity -Infinity NaN", """
            return "" + 3.0 + " " + 1.5 + " " + (0.1 + 0.2) + " " + (-0.0) + " " + 123456789.0 + " " + 1.0e21 + " " + 1.0e-7
                + " " + double.maxValue + " " + (1.0 / 0.0) + " " + (-1.0 / 0.0) + " " + (0.0 / 0.0);
            """),
        ["n02_floats_and_wholes"] = ("1.5 0.1 0.33333334 1.0 3.4028235E+38 Infinity | -2147483648 9223372036854775807 255 -7", """
            const third = 1.0f / 3.0f;
            const tiny: byte = 255;
            return "" + 1.5f + " " + 0.1f + " " + third + " " + 1.0f + " " + float.maxValue + " " + (1.0f / 0.0f) + " | " + int.minValue
                + " " + long.maxValue + " " + tiny + " " + (-7);
            """),
        ["n03_printed_reals_read_back"] = ("true true true true true", """
            let d: double = 0;
            const values = [0.1, 1.0 / 3.0, 1.0e21, 1.0e-7, double.maxValue];
            let all = true;
            foreach (const v in values) { if (!double.tryParse("" + v, out d) || d != v) { all = false; } }
            const inf = double.parse("" + (1.0 / 0.0));
            const nan = double.parse("" + (0.0 / 0.0));
            return all + " " + (inf > double.maxValue) + " " + Math.isNaN(nan) + " " + (double.parse("" + (-1.0 / 0.0)) < double.minValue)
                + " " + (float.parse("" + 0.33333334f) == 1.0f / 3.0f);
            """),
    };
}
