namespace ASL.Tests.Language;

/// <summary>Numbers: overflow, division by zero, shifts, mixing kinds, conversions at the edges, compound assignment on narrow types. Each case returns what it computed; it has to be exactly this.</summary>
public class NumberTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("sbyte", "44 -44 0 0 0 0 0 0")]
    [InlineData("byte", "44 212 0 0 0 0 0 0")]
    [InlineData("short", "300 -300 -21504 0 0 0 0 0")]
    [InlineData("ushort", "300 65236 44032 0 0 0 0 0")]
    [InlineData("char", "300 65236 44032 0 0 0 0 0")]
    [InlineData("int", "300 -300 -64771072 -1981284352 0 0 0 0")]
    [InlineData("uint", "300 4294966996 4230196224 2313682944 0 0 0 0")]
    [InlineData("long", "300 -300 30000000000 -8446744073709551616 0 0 0 0")]
    [InlineData("ulong", "300 18446744073709551316 30000000000 10000000000000000000 0 0 0 0")]
    public void WrappedRealBitsFitEveryHostIntegerWidth(string type, string expected)
    {
        double[] values = [300.7, -300.7, 3e10, 1e19, double.NaN, double.PositiveInfinity, double.NegativeInfinity, -1e300];
        string[] answers = values.Select(value =>
        {
            long bits = Runtime.IntegerConversion.FromReal(value);
            return type switch
            {
                "sbyte" => ((sbyte)bits).ToString(),
                "byte" => ((byte)bits).ToString(),
                "short" => ((short)bits).ToString(),
                "ushort" or "char" => ((ushort)bits).ToString(),
                "int" => ((int)bits).ToString(),
                "uint" => ((uint)bits).ToString(),
                "ulong" => ((ulong)bits).ToString(),
                _ => bits.ToString(),
            };
        }).ToArray();
        Assert.Equal(expected, string.Join(" ", answers));
    }

    [Fact]
    public void RealIntegerWrappingMatchesExactArithmeticAtEveryExponent()
    {
        var random = new Random(41);
        System.Numerics.BigInteger modulus = System.Numerics.BigInteger.One << 64;
        for (int exponent = 0; exponent < 2048; exponent++)
        {
            foreach (ulong sign in new[] { 0UL, 1UL << 63 })
            {
                ulong bits = sign | ((ulong)exponent << 52) | ((ulong)random.NextInt64() & 0xFFFFFFFFFFFFFUL);
                double value = BitConverter.UInt64BitsToDouble(bits);
                System.Numerics.BigInteger expected = double.IsFinite(value) ? new System.Numerics.BigInteger(value) % modulus : 0;
                if (expected < 0) expected += modulus;
                Assert.Equal((ulong)expected, unchecked((ulong)Runtime.IntegerConversion.FromReal(value)));
            }
        }
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["n13_json_indent_nonfinite_and_fractional_numbers"] = ("true true true true", """
            const value = { a: 1 };
            return (JSON.stringify(value, null, double.NaN) == "{\"a\":1}") + " "
                + (JSON.stringify(value, null, -double.positiveInfinity) == "{\"a\":1}") + " "
                + (JSON.stringify(value, null, 2.9) == "{\n  \"a\": 1\n}") + " "
                + (JSON.stringify(value, null, double.positiveInfinity) == "{\n          \"a\": 1\n}");
            """),
        ["n01_arithmetic_at_the_edges"] = ("""-2147483648 2147483647 -9223372036854775808 -2|div0 mod0 ldiv0 -2147483648 0|3 -3 -1 1 1.5 Infinity NaN|2 8589934592 -4 15 15 -6 6 -2147483648|2 -2 -64771072 0 30000000000 0|98 b 25 true|4 260 3 3.5 2.5 0.30000000000000004|2147483648 2.0 3.0 -0.0 3.3333333333333335""", """
            import { Exception, DivideByZeroException } from System;
            let out = "";
            const max = int.maxValue;
            const lmax = long.maxValue;
            out += (max + 1) + " " + (int.minValue - 1) + " " + (lmax + 1L) + " " + (max * 2) + "|";
            let q = "";
            try { const z = 0; q = "" + (5 / z); } catch (DivideByZeroException e) { q = "div0"; }
            let r = "";
            try { const z = 0; r = "" + (5 % z); } catch (DivideByZeroException e) { r = "mod0"; }
            let lq = "";
            try { const z = 0L; lq = "" + (5L / z); } catch (DivideByZeroException e) { lq = "ldiv0"; }
            out += q + " " + r + " " + lq + " " + (int.minValue / -1) + " " + (int.minValue % -1) + "|";
            out += (7 / 2) + " " + (-7 / 2) + " " + (-7 % 2) + " " + (7 % -2) + " " + (7.5 % 2.0) + " " + (1.0 / 0.0) + " " + (0.0 / 0.0) + "|";
            out += (1 << 33) + " " + (1L << 33) + " " + (-8 >> 1) + " " + (-8 >>> 28) + " " + (-8L >>> 60) + " " + (~5) + " " + (5 ^ 3) + " " + (1 << -1) + "|";
            const big = 3e10;
            const nan = 0.0 / 0.0;
            out += ((int)2.9) + " " + ((int)-2.9) + " " + ((int)big) + " " + ((int)nan) + " " + ((long)big) + " " + ((int)(1.0 / 0.0)) + "|";
            const c = 'a';
            out += ((int)c + 1) + " " + ((char)((int)c + 1)) + " " + ((int)'z' - (int)'a') + " " + (c < 'b') + "|";
            const b: byte = 250;
            out += ((byte)(b + 10)) + " " + (b + 10) + " " + (1 + 2L) + " " + (1 + 2.5) + " " + (1.5f + 1) + " " + (0.1 + 0.2) + "|";
            out += (int.maxValue + 1L) + " " + (3 / 2 * 2.0) + " " + (2.0 * 3 / 2) + " " + (-0.0) + " " + (10 / 3.0);
            return out;
            """),
        ["n02_compound_assignment_on_narrow_types"] = ("""4 0 -2147483648 0.3 4611686018427387904 2.0 3 257 44 255 2000000000000 -8446744073709551616 Infinity 0.10000000149011612""", """
            let b: byte = 250;
            b += 10;
            let b2: byte = 255;
            b2++;
            let i = int.maxValue;
            i++;
            let f: float = 0.1f;
            f *= 3;
            let l = 5L;
            l <<= 62;
            let d = 7.0;
            d %= 2.5;
            let s: int = 7;
            s /= 2;
            let x = 10;
            x -= 3;
            x *= x;
            x >>= 2;
            x |= 256;
            x &= 0x1F0;
            x ^= 1;
            const arr = new byte[2];
            arr[0] = 200;
            arr[0] += 100;
            arr[1]--;
            const longs = [1L, 2L];
            longs[1] *= 1000000000000L;
            return b + " " + b2 + " " + i + " " + f + " " + l + " " + d + " " + s + " " + x + " " + arr[0] + " " + arr[1] + " " + longs[1] + " " + (long)1e19 + " " + (float)1e40 + " " + (double)(float)0.1;
            """),

        ["n03_real_to_byte_wraps_typed_and_any"] = ("0 0 0 44 212 0 0 0 0 0 0|0 0 0 44 212 0 0 0 0 0 0", """
            function typed(value: double): string { return "" + ((byte)value); }
            function boxed(value: any): string { return "" + ((byte)value); }
            const values = [double.NaN, (1.0 / 0.0), (-1.0 / 0.0), 300.7, -300.7,
                3e10, 9.3e18, 1e19, 1e300, -1e300, -0.75];
            let a = "";
            let b = "";
            foreach (const value in values)
            {
                if (a != "") { a += " "; b += " "; }
                a += typed(value);
                b += boxed(value);
            }
            return a + "|" + b;
            """),
        ["n04_real_to_char_wraps_typed_and_any"] = ("0 0 0 300 65236 44032 0 0 0 0 0|0 0 0 300 65236 44032 0 0 0 0 0", """
            function typed(value: double): string { return "" + ((int)((char)value)); }
            function boxed(value: any): string { return "" + ((int)((char)value)); }
            const values = [double.NaN, (1.0 / 0.0), (-1.0 / 0.0), 300.7, -300.7,
                3e10, 9.3e18, 1e19, 1e300, -1e300, -0.75];
            let a = "";
            let b = "";
            foreach (const value in values)
            {
                if (a != "") { a += " "; b += " "; }
                a += typed(value);
                b += boxed(value);
            }
            return a + "|" + b;
            """),
        ["n05_real_to_int_wraps_typed_and_any"] = ("0 0 0 300 -300 -64771072 -81657856 -1981284352 0 0 0|0 0 0 300 -300 -64771072 -81657856 -1981284352 0 0 0", """
            function typed(value: double): string { return "" + ((int)value); }
            function boxed(value: any): string { return "" + ((int)value); }
            const values = [double.NaN, (1.0 / 0.0), (-1.0 / 0.0), 300.7, -300.7,
                3e10, 9.3e18, 1e19, 1e300, -1e300, -0.75];
            let a = "";
            let b = "";
            foreach (const value in values)
            {
                if (a != "") { a += " "; b += " "; }
                a += typed(value);
                b += boxed(value);
            }
            return a + "|" + b;
            """),
        ["n06_real_to_long_wraps_typed_and_any"] = ("0 0 0 300 -300 30000000000 -9146744073709551616 -8446744073709551616 0 0 0|0 0 0 300 -300 30000000000 -9146744073709551616 -8446744073709551616 0 0 0", """
            function typed(value: double): string { return "" + ((long)value); }
            function boxed(value: any): string { return "" + ((long)value); }
            const values = [double.NaN, (1.0 / 0.0), (-1.0 / 0.0), 300.7, -300.7,
                3e10, 9.3e18, 1e19, 1e300, -1e300, -0.75];
            let a = "";
            let b = "";
            foreach (const value in values)
            {
                if (a != "") { a += " "; b += " "; }
                a += typed(value);
                b += boxed(value);
            }
            return a + "|" + b;
            """),
        ["n07_real_integer_constants_keep_the_low_bits"] = ("44 212 65236 -64771072 0 0 -9146744073709551616 -8446744073709551616 0 0 9223372036854775807 -1", """
            return (byte)300.7 + " " + (byte)-300.7 + " " + (int)(char)-300.7 + " " + (int)3e10
                + " " + (int)(1.0 / 0.0) + " " + (long)(0.0 / 0.0) + " " + (long)9.3e18 + " " + (long)1e19
                + " " + (long)1e300 + " " + (int)-1e300 + " " + (long)9223372036854775807L + " " + (int)9223372036854775807L;
            """),
        ["n08_single_to_integer_and_compound_assignment"] = ("44 212 65236 -64770048 0|44 212 65236 -64770048 0|44 -64771072 0", """
            function typed(value: float): string
            {
                return (byte)value + " " + (byte)-value + " " + (int)(char)-value;
            }
            function boxed(value: any, big: any, infinite: any): string
            {
                return (byte)value + " " + (byte)(-value) + " " + (int)(char)(-value) + " " + (int)big + " " + (long)infinite;
            }
            const big = 3e10f;
            const infinite = (float)(1.0 / 0.0);
            let b: byte = 0;
            b += (byte)300.7;
            let i = 0;
            i += (int)3e10;
            let l = 0L;
            l += (long)(1.0 / 0.0);
            return typed(300.7f) + " " + (int)big + " " + (long)infinite + "|" + boxed(300.7f, big, infinite)
                + "|" + b + " " + i + " " + l;
            """),
        ["n09_math_integer_results_round_then_wrap"] = ("-1 0 -1 1 0 0 -64771072", """
            import { Math } from System;
            return Math.floorToInt(-0.5) + " " + Math.ceilToInt(-0.5f) + " " + Math.roundToInt(-0.5f)
                + " " + Math.roundToInt(0.5f) + " " + Math.floorToInt((1.0 / 0.0))
                + " " + Math.roundToInt((float)(double.NaN)) + " " + Math.floorToInt(3e10);
            """),
        ["n10_real_any_assignments_calls_and_fields_wrap"] = ("44 65236 -64771072 -8446744073709551616|44 65236 -64771072 -8446744073709551616|44 65236 -64771072 -8446744073709551616", """
            type Numbers = { b: byte, c: char, i: int, l: long };
            function show(b: byte, c: char, i: int, l: long): string
            {
                return b + " " + (int)c + " " + i + " " + l;
            }
            const b: any = 300.7;
            const c: any = -300.7;
            const i: any = 3e10;
            const l: any = 1e19;
            const call: any = show;
            const record: Numbers = { b: 0, c: 'x', i: 0, l: 0L };
            const dynamic: any = record;
            dynamic.b = b;
            dynamic.c = c;
            dynamic.i = i;
            dynamic.l = l;
            return show(b, c, i, l) + "|" + call(b, c, i, l) + "|" + show(record.b, record.c, record.i, record.l);
            """),
        ["n11_real_object_fields_and_optional_values_wrap"] = ("44 65236 -64771072 -8446744073709551616 65236", """
            type Target = { b: byte, c: char, i: int, l: long, optional?: char };
            const source: any = { b: 300.7, c: -300.7, i: 3e10, l: 1e19, optional: -300.7 };
            const target: Target = source;
            return target.b + " " + (int)target.c + " " + target.i + " " + target.l + " " + (int)target.optional!;
            """),
        ["n12_real_dynamic_array_items_wrap_to_the_element"] = ("44 65236 -64771072 -8446744073709551616 65236", """
            const bytes = new byte[1];
            const chars = new char[1];
            const ints = new int[1];
            const longs = new long[1];
            const text = (char[])"a";
            function put(array: any, value: any) { array[0] = value; }
            put(bytes, 300.7);
            put(chars, -300.7);
            put(ints, 3e10);
            put(longs, 1e19);
            put(text, -300.7);
            return bytes[0] + " " + (int)chars[0] + " " + ints[0] + " " + longs[0] + " " + (int)text[0];
            """),
        ["n13_double_overloads_of_rounding_and_approximately"] = ("1 3 -3 true false", """
            return Math.ceilToInt(0.2) + " " + Math.roundToInt(2.5) + " " + Math.roundToInt(-2.5) + " " + Math.approximately(0.1 + 0.2, 0.3) + " " + Math.approximately(1.0, 1.001);
            """),
    };
}
