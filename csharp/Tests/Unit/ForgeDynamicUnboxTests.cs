namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeDynamicUnboxTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void PrimitiveFieldReadsDoNotAllocatePerIteration(bool image)
    {
        const string source = """
            class First { public value = 3; }
            class Second { public padding = 99; public value = 7; }
            function work(n: int): long
            {
                const values: any[] = [new First(), new Second()];
                let sum = 0L;
                for (let i = 0; i < n; i++)
                {
                    const item = values[i % 2];
                    const value: int = item.value;
                    sum += value;
                }
                return sum;
            }
            """;
        var options = new ASLOptions { FileName = "dynamic-unbox-allocation.asl", Listings = true };
        using ASLScript script = Create(source, options, image);
        script.Call<long>("work", 2); // warm the field cache and any lazy runtime setup
        long before = ForgeStats.Allocations;
        Assert.Equal(0, script.Call<long>("work", 0));
        long fixedAllocations = ForgeStats.Allocations - before;
        before = ForgeStats.Allocations;
        Assert.Equal(50000, script.Call<long>("work", 10000));
        Assert.Equal(fixedAllocations, ForgeStats.Allocations - before);
        Assert.Contains("dynamic field unboxed", Listing(script), StringComparison.Ordinal);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void PolymorphicSitesPreservePropertiesMissingFieldsAddedFieldsAndFaults(bool image)
    {
        const string source = """
            class First { public value = 3; }
            class Second { public padding = 99; public value = 7L; }
            class Fraction { public value = -1.75; }
            class Large { public value = 2147483648L; }
            class Flag { public value = true; }
            class Counter
            {
                public hits = 0;
                public value: int { public get { self.hits++; return 10 + self.hits; } }
            }
            class Broken
            {
                public value: int { public get { throw new InvalidOperationException("getter"); } }
            }
            function read(target: any): int { return target.value; }
            function length(target: any): int { return target.length; }
            const first: any = new First();
            const second: any = new Second();
            const added: any = {};
            added.value = 23;
            const counter = new Counter();
            const text = "a😀";
            let sum = 0;
            for (let i = 0; i < 20; i++) { sum += read(first) + read(second); }
            first.value = 9;
            let faults = "";
            try { read(null); } catch (NullReferenceException e) { faults += "n"; }
            try { read(new Large()); } catch (InvalidCastException e) { faults += "l"; }
            try { read(new Flag()); } catch (InvalidCastException e) { faults += "b"; }
            try { read(new Broken()); } catch (InvalidOperationException e) { faults += e.message(); }
            return $"{sum} {read(first)} {read(second)} {read(new Fraction())} {read(added)} {read({})} {read(counter)} {read(counter)} {counter.hits} {length([1, 2, 3])} {length(text)} {faults}";
            """;
        var options = new ASLOptions { FileName = "dynamic-unbox-fallback.asl", Listings = true };
        using ASLScript script = Create(source, options, image);
        Sweeper.ForcedThreshold = 256;
        try { Assert.Equal("200 9 7 -1 23 0 11 12 2 3 2 nlbgetter", script.Run()); }
        finally { Sweeper.ForcedThreshold = null; }
        Assert.Contains("dynamic field unboxed", Listing(script), StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("bool", "true", "bool", "true")]
    [InlineData("byte", "(byte)255", "int", "255")]
    [InlineData("char", "'😀'", "char", "😀")]
    [InlineData("long", "-9223372036854775807L", "long", "-9223372036854775807")]
    [InlineData("double", "-2147483649.75", "int", "2147483647")]
    [InlineData("double", "1.234567890123", "float", "1.2345679")]
    [InlineData("float", "(float)-1.25", "double", "-1.25")]
    public void PrimitiveConversionsUseTheSameUnboxingRules(string fieldType, string value, string resultType, string expected)
    {
        string source = $$"""
            class Item { public value: {{fieldType}} = {{value}}; }
            function read(target: any): {{resultType}} { return target.value; }
            return $"{read(new Item())}";
            """;
        foreach (bool image in new[] { false, true })
        {
            using ASLScript script = Create(source, new ASLOptions { FileName = "dynamic-unbox-widths.asl" }, image);
            Assert.Equal(expected, script.Run());
        }
    }

    [Fact]
    public void FloatingEdgeCasesAndEnumsKeepTheirExistingSemantics()
    {
        using ASLScript script = ASLScript.Forge("""
            enum Mark { Value = 37 }
            class Item { public value: double; }
            class Marked { public value = Mark.Value; }
            function number(target: any): double { return target.value; }
            function integer(target: any): int { return target.value; }
            const item = new Item();
            item.value = 0.0 / 0.0;
            const nan = double.isNaN(number(item));
            item.value = -0.0;
            const zero = 1.0 / number(item);
            item.value = 1.0 / 0.0;
            return $"{nan} {zero} {number(item)} {integer(item)} {integer(new Marked())}";
            """);
        Assert.Equal("true -Infinity Infinity 0 37", script.Run());
    }

    private static ASLScript Create(string source, ASLOptions options, bool image)
        => image ? ASLScript.Load(ASLX.Compile(source, options).Bytes, options) : ASLScript.Forge(source, options);

    private static string Listing(ASLScript script) => string.Join("\n", ForgeListing.Of(script).Select(item => item.Listing));
}
