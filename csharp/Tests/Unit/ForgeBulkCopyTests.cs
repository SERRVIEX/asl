namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeBulkCopyTests
{
    [Theory]
    [InlineData("byte", "(byte)255", "255", "i8")]
    [InlineData("bool", "true", "true", "i1")]
    [InlineData("char", "'😀'", "😀", "i32")]
    [InlineData("int", "-1234567", "-1234567", "i32")]
    [InlineData("long", "(long)-9876543210", "-9876543210", "i64")]
    [InlineData("float", "(float)-1.25", "-1.25", "f32")]
    [InlineData("double", "-1.25", "-1.25", "f64")]
    public void PrimitiveCopiesKeepTheirTypeValuesAndIndependentStorageAcrossChunksAndImages(
        string type, string value, string expected, string shape)
    {
        string source = $$"""
            module Bulk;
            public function run(): string
            {
                const a = new {{type}}[8193];
                a.fill({{value}});
                const sliced = a.slice(1);
                const joined = sliced.concat(sliced);
                const typeKept = a.getType() == sliced.getType() && sliced.getType() == joined.getType();
                const separate = a != sliced && sliced != joined;
                return $"{typeKept} {separate} {sliced.length} {joined.length} {sliced[0]} {sliced[4095]} {sliced[4096]} {sliced[8191]} {joined[8192]} {joined[16383]}";
            }
            return run();
            """;
        var options = new ASLOptions { FileName = "bulk-copy.asl", Listings = true, KeepBytecode = false };
        byte[] bytes = ASLX.Compile(source, options).Bytes;
        foreach (bool fromImage in new[] { false, true })
        {
            using ASLScript script = fromImage ? ASLScript.Load(bytes, options) : ASLScript.Forge(source, options);
            Assert.Equal($"true true 8192 16384 {expected} {expected} {expected} {expected} {expected} {expected}", script.Run());
            string listing = string.Join("\n", ForgeListing.Of(script).Select(item => item.Listing));
            Assert.Contains("slice " + shape, listing, StringComparison.Ordinal);
            Assert.Contains("concat " + shape, listing, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void SliceClampsEndpointsAndCopiesTheRequestedRange()
    {
        using ASLScript script = ASLScript.Forge("""
            const a = [10, 20, 30, 40];
            const copied = a.slice();
            copied[0] = 99;
            const empty = new int[0];
            return $"{a[0]} {copied[0]}|{a.slice(1, 3).join()}|{a.slice(-3, -1).join()}|{a.slice(int.minValue, int.maxValue).join()}|{a.slice(3, 1).length} {a.slice(8).length} {a.slice(0, -8).length} {empty.slice().length}|{empty.concat(a).join()}|{a.concat(empty).join()}|{empty.concat(empty).length}";
            """, new ASLOptions { FileName = "bulk-copy-ranges.asl" });
        Assert.Equal("10 99|20,30|20,30|10,20,30,40|0 0 0 0|10,20,30,40|10,20,30,40|0", script.Run());
    }

    [Fact]
    public void ConcatPreservesOrderAndSelfAliasingWithoutSharingTheResult()
    {
        using ASLScript script = ASLScript.Forge("""
            const a = new int[5001];
            for (let i = 0; i < a.length; i++) { a[i] = i * 3 - 7; }
            const b = a.concat(a);
            b[0] = 100;
            return $"{a[0]} {b[0]} {b[4095]} {b[4096]} {b[5000]} {b[5001]} {b[9096]} {b[9097]} {b[10001]}";
            """, new ASLOptions { FileName = "bulk-concat-order.asl" });
        Assert.Equal("-7 100 12278 12281 14993 -7 12278 12281 14993", script.Run());
    }

    [Theory]
    [InlineData("float")]
    [InlineData("double")]
    public void FloatingCopiesKeepNaNInfinityAndNegativeZero(string type)
    {
        using ASLScript script = ASLScript.Forge($$"""
            const a = new {{type}}[4];
            a[0] = ({{type}})(0.0 / 0.0);
            a[1] = ({{type}})(1.0 / 0.0);
            a[2] = ({{type}})(-1.0 / 0.0);
            a[3] = ({{type}})-0.0;
            const b = a.slice().concat(a);
            return $"{double.isNaN(b[0])} {b[1]} {b[2]} {1.0 / b[3]} {double.isNaN(b[4])} {1.0 / b[7]}";
            """, new ASLOptions { FileName = "bulk-copy-float.asl" });
        Assert.Equal("true Infinity -Infinity -Infinity true -Infinity", script.Run());
    }

    [Fact]
    public void EnumMetadataAndReferenceAndStructCopySemanticsRemainIntact()
    {
        using ASLScript script = ASLScript.Forge("""
            enum Mark { First = 5, Second = 7 }
            struct Pair { public n: int; }
            class Item { public n = 3; }
            const marks = [Mark.First, Mark.Second];
            const marked = marks.slice().concat(marks);
            const p = new Pair(); p.n = 4;
            const pairs = [p];
            const copy = pairs.slice().concat(pairs);
            copy[0].n = 8;
            copy[1].n = 9;
            const item = new Item();
            const items = [item];
            const refs = items.slice().concat(items);
            refs[0].n = 12;
            return $"{marked.getType() == marks.getType()} {marked[0]} {marked[3]} {p.n} {pairs[0].n} {copy[0].n} {copy[1].n} {item.n} {refs[1].n}";
            """, new ASLOptions { FileName = "bulk-copy-values.asl" });
        Assert.Equal("true First Second 4 4 8 9 12 12", script.Run());
    }

    [Fact]
    public void NullInputsStillThrowInsideTheCallAndEvaluateArgumentsOnceInOrder()
    {
        using ASLScript script = ASLScript.Forge("""
            let order = "";
            function source(): int[] { order += "a"; return null; }
            function bound(n: int): int { order += n; return n; }
            function more(): int[] { order += "b"; return [1]; }
            function slice(): int[] { return source().slice(bound(1), bound(2)); }
            function concat(): int[] { return source().concat(more()); }
            function rightNull(): int[] { const a = [1]; return a.concat(null); }
            let caught = 0;
            try { slice(); } catch (NullReferenceException e) { caught++; }
            try { concat(); } catch (NullReferenceException e) { caught++; }
            try { rightNull(); } catch (NullReferenceException e) { caught++; }
            return $"{caught} {order}";
            """, new ASLOptions { FileName = "bulk-copy-null.asl" });
        Assert.Equal("3 a12ab", script.Run());
    }

    [Fact]
    public void SliceConvertsItsAnyEndParameterAndKeepsTheOriginalErrorOrder()
    {
        using ASLScript script = ASLScript.Forge("""
            function copy(a: int[], end: any): string { return a.slice(0, end).join(); }
            const a = [10, 20, 30, 40];
            let errors = "";
            try { copy(null, "bad"); } catch (NullReferenceException e) { errors += "n"; }
            try { copy(a, "2"); } catch (InvalidCastException e) { errors += "s"; }
            try { copy(a, true); } catch (InvalidCastException e) { errors += "b"; }
            try { copy(a, 2147483648L); } catch (InvalidCastException e) { errors += "l"; }
            return $"{copy(a, null)}|{copy(a, 2.9)}|{copy(a, 3L)}|{errors}";
            """, new ASLOptions { FileName = "bulk-slice-end.asl" });
        Assert.Equal("|10,20|10,20,30|nsbl", script.Run());
    }

    [Fact]
    public void AllocatingTheResultKeepsTemporarySourcesAliveAcrossCollection()
    {
        using ASLScript script = ASLScript.Forge("""
            public function run(): int
            {
                const result = new int[8193].fill(7).slice(1).concat(new int[8193].fill(3));
                return result.length + result[0] + result[8191] + result[8192] + result[16384];
            }
            return run();
            """, new ASLOptions { FileName = "bulk-copy-gc.asl" });
        Sweeper.ForcedThreshold = 128;
        try
        {
            Assert.Equal(16405, script.Run());
            Assert.Equal(16405, script.Run());
        }
        finally { Sweeper.ForcedThreshold = null; }
    }

    [Theory]
    [InlineData("a.slice()")]
    [InlineData("a.concat(a)")]
    public void BulkCopiesObserveCancellationAndCanRunAgain(string expression)
    {
        using ASLScript script = ASLScript.Forge($$"""
            const a = new int[16384].fill(7);
            public function copy(): int { const b = {{expression}}; return b[b.length - 1]; }
            return 0;
            """, new ASLOptions { FileName = "bulk-copy-cancel.asl" });
        script.Run();
        script.Cancel();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("copy"));
        Assert.Equal(ASLLimit.Cancelled, stopped.Limit);
        Assert.Equal(7, script.Call<int>("copy"));
    }

    [Fact]
    public void UserFunctionsWithTheSameNamesAreNotReplaced()
    {
        const string arrays = """
            module System
            {
                public static class Arrays
                {
                    public static function slice(array: int[], start: int, end: int): int[] { return [start, end]; }
                    public static function concat(array: int[], more: int[]): int[] { return [array[0] + more[0]]; }
                }
            }
            """;
        using ASLScript script = ASLScript.Forge("""
            const a = System.Arrays.slice([10], 3, 7);
            const b = System.Arrays.concat(a, [20]);
            return a[1] + b[0];
            """, new ASLOptions
            {
                FileName = "custom-copy.asl", StandardLibrary = false,
                Sources = [new SourceFile("custom-arrays.asl", arrays)],
            });
        Assert.Equal(30, script.Run());
    }
}
