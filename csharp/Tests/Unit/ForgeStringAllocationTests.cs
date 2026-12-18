namespace ASL.Tests.Unit;

using System.Globalization;
using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeStringAllocationTests
{
    [Fact]
    public void TypedAndBoxedRealsKeepTheirPrecisionAndInvariantSpelling()
    {
        using ASLScript script = ASLScript.Forge("""
            function format(value: double): string
            {
                const narrow = (float)value;
                const boxed: object = value;
                const boxedNarrow: object = narrow;
                return value.toString() + "|" + narrow.toString() + "|" + boxed.toString() + "|" + boxedNarrow.toString();
            }
            """);
        CultureInfo previous = CultureInfo.CurrentCulture;
        var custom = (CultureInfo)CultureInfo.InvariantCulture.Clone();
        custom.NumberFormat.NumberDecimalSeparator = ",";
        custom.NumberFormat.NegativeSign = "~";
        custom.NumberFormat.PositiveInfinitySymbol = "inf";
        CultureInfo.CurrentCulture = custom;
        try
        {
            (double Value, string Wide, string Narrow)[] cases =
            [
                (0.0, "0.0", "0.0"),
                (-0.0, "-0.0", "-0.0"),
                (-42.0, "-42.0", "-42.0"),
                (1.0 / 3, "0.3333333333333333", "0.33333334"),
                (1e-5, "1E-05", "1E-05"),
                (1e16, "10000000000000000.0", "1E+16"),
                (double.Epsilon, "5E-324", "0.0"),
                (double.MinValue, "-1.7976931348623157E+308", "-Infinity"),
                (double.PositiveInfinity, "Infinity", "Infinity"),
                (double.NegativeInfinity, "-Infinity", "-Infinity"),
                (double.NaN, "NaN", "NaN"),
            ];
            foreach ((double value, string wide, string narrow) in cases)
            {
                Assert.Equal($"{wide}|{narrow}|{wide}|{narrow}", script.Call<string>("format", value));
            }
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    [Fact]
    public void BoxedEnumsKeepTheMemberNameOrTheNumericFallback()
    {
        using ASLScript script = ASLScript.Forge("""
            enum Team { Red = 4, Blue = 5 }
            function label(value: int): string
            {
                const team: object = (Team)value;
                return team.toString();
            }
            """);
        Assert.Equal("Blue", script.Call<string>("label", 5));
        Assert.Equal("-1", script.Call<string>("label", -1));
    }

    [Fact]
    public void SplitKeepsEveryPieceAcrossCollection()
    {
        using ASLScript script = ASLScript.Forge("""
            function parts(text: string, separator: string): string
            {
                const pieces = text.split(separator);
                return pieces.length + ":" + "|".join(pieces);
            }
            """);
        Sweeper.ForcedThreshold = 128;
        try
        {
            Assert.Equal("1:", script.Call<string>("parts", "", ","));
            Assert.Equal("1:abc", script.Call<string>("parts", "abc", ""));
            Assert.Equal("1:abc", script.Call<string>("parts", "abc", "z"));
            Assert.Equal("3:||a", script.Call<string>("parts", "aaaaa", "aa"));
            Assert.Equal("3:a|b|", script.Call<string>("parts", "a\0b\0", "\0"));
            Assert.Equal("5:|é||🦊|", script.Call<string>("parts", "😀é😀😀🦊😀", "😀"));
            string[] items = Enumerable.Range(0, 256).Select(i => $"🦊{i}").ToArray();
            Assert.Equal("256:" + string.Join("|", items), script.Call<string>("parts", string.Join("::", items), "::"));
        }
        finally { Sweeper.ForcedThreshold = null; }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void FormattingAndSplittingDoNotAllocateManagedTemporaries(bool image)
    {
        const string source = """
            function work(n: int): int
            {
                let total = 0;
                for (let i = 0; i < n; i++)
                {
                    const boxed: object = (float)i;
                    const text = ((double)i).toString() + "::" + ((float)i).toString() + "::" + boxed.toString();
                    const parts = text.split("::");
                    total += parts[0].length + parts[1].length + parts[2].length;
                }
                return total + 1000000;
            }
            """;
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
        // Warm the handlers and let the measured loop use already allocated Forge pages.
        script.Call<int>("work", 512);
        ASLRuntime.Collect();

        // Subtract the fixed cost of entering the script and returning its integer result (past the small ints kept
        // boxed, so both calls box theirs).
        long start = GC.GetAllocatedBytesForCurrentThread();
        int empty = script.Call<int>("work", 0);
        long fixedBytes = GC.GetAllocatedBytesForCurrentThread() - start;
        start = GC.GetAllocatedBytesForCurrentThread();
        int total = script.Call<int>("work", 256);
        long bytes = GC.GetAllocatedBytesForCurrentThread() - start;

        Assert.Equal(1000000, empty);
        Assert.Equal(1000000 + 3 * (10 * 3 + 90 * 4 + 156 * 5), total);
        Assert.Equal(fixedBytes, bytes);
    }
}
