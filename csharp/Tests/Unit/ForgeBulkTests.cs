namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeBulkTests
{
    [Theory]
    [InlineData("byte", "(byte)255", "255", "i8")]
    [InlineData("bool", "true", "true", "i1")]
    [InlineData("int", "-1234567", "-1234567", "i32")]
    [InlineData("long", "(long)-9876543210", "-9876543210", "i64")]
    [InlineData("float", "(float)-1.25", "-1.25", "f32")]
    [InlineData("double", "-1.25", "-1.25", "f64")]
    public void FillPreservesValuesAcrossChunkBoundariesAndImageLoading(string type, string value, string expected, string shape)
    {
        string source = $$"""
            module Bulk;
            public function run(): string
            {
                const a = new {{type}}[8193];
                const same = a.fill({{value}});
                const empty = new {{type}}[0];
                empty.fill({{value}});
                return $"{a == same} {a[0]} {a[4095]} {a[4096]} {a[8192]} {empty.length}";
            }
            return run();
            """;
        var options = new ASLOptions { FileName = "bulk.asl", Listings = true };
        byte[] bytes = ASLX.Compile(source, options).Bytes;
        foreach (bool fromImage in new[] { false, true })
        {
            using ASLScript script = fromImage ? ASLScript.Load(bytes, options) : ASLScript.Forge(source, options);
            Assert.Equal($"true {expected} {expected} {expected} {expected} 0", script.Run());
            Assert.True(ForgeListing.Of(script).Any(item => item.Listing.Contains("fill " + shape, StringComparison.Ordinal)),
                string.Join("\n", script.Module.Functions.Where(f => f.Name.Contains("fill", StringComparison.Ordinal)).Select(f =>
                    $"{f.Name}: symbol={f.Symbol?.QualifiedName}, from={f.Symbol?.InstantiatedFrom?.QualifiedName}, parameters={string.Join(",", f.Symbol?.Parameters.Select(p => p.Type.ToString()) ?? [])}")));
        }
    }

    [Fact]
    public void NullStillThrowsAndReferenceAndStructFillsKeepLanguageSemantics()
    {
        using ASLScript script = ASLScript.Forge("""
            struct Pair { public n: int; }
            function fillNull(a: int[]): int[] { return a.fill(7); }
            let caught = false;
            try { fillNull(null); } catch (NullReferenceException e) { caught = true; }
            const p = new Pair(); p.n = 3;
            const a = new Pair[2]; a.fill(p); a[0].n = 9;
            const words = new string[2]; words.fill("ok");
            return $"{caught} {p.n} {a[0].n} {a[1].n} {words[1]}";
            """, new ASLOptions { FileName = "bulk-values.asl" });
        Assert.Equal("true 3 9 3 ok", script.Run());
    }

    [Fact]
    public void AUserFunctionWithTheSameNameRetainsItsBody()
    {
        const string arrays = """
            module System
            {
                public static class Arrays
                {
                    public static function fill(array: int[], value: int): int[]
                    {
                        if (value < 0) { array[0] = -5; }
                        else { array[0] = value + 1; }
                        return array;
                    }
                }
            }
            """;
        using ASLScript script = ASLScript.Forge("""
            module Example;
            const a = new int[2];
            System.Arrays.fill(a, 7);
            return a[0] + a[1];
            """, new ASLOptions
            {
                FileName = "custom-fill.asl", StandardLibrary = false,
                Sources = [new SourceFile("custom-arrays.asl", arrays)],
            });
        Assert.Equal(8, script.Run());
    }

    [Fact]
    public void BulkFillObservesCancellationAndTheScriptCanRunAgain()
    {
        using ASLScript script = ASLScript.Forge("""
            const a = new int[16384];
            public function fill(): int { a.fill(7); return a[16383]; }
            return 0;
            """, new ASLOptions { FileName = "bulk-cancel.asl" });
        script.Run();
        script.Cancel();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("fill"));
        Assert.Equal(ASLLimit.Cancelled, stopped.Limit);
        Assert.Equal(7, script.Call<int>("fill"));
    }
}
