namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;
using ASL.Semantics;

[Collection("Limits")]
public class StructStorageTests
{
    private const string Types = """
        struct Leaf { public number: int; public text: string; }
        struct Branch { public left: Leaf; public right: Leaf; }
        class Holder { public branch: Branch; }
        function count(n: int): int { const cells = new Branch[n]; return cells.length; }
        """;

    [Theory]
    [InlineData(0)]
    [InlineData(1)]
    [InlineData(1000)]
    public void AStructArrayUsesOneAllocationIncludingItsNestedFields(int count)
    {
        using ASLScript script = ASLScript.Forge(Types, new ASLOptions { FileName = "storage.asl" });
        long before = ForgeStats.Allocations;
        Assert.Equal(count, script.Call("count", count));
        Assert.Equal(1, ForgeStats.Allocations - before);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void CopiesBoxingAndRefParametersKeepValueSemanticsWhileCollecting(bool image)
    {
        string source = Types + """
            function churn(): int
            {
                let sum = 0;
                for (let i = 0; i < 100; i++) { const junk = new int[80]; junk[0] = i; sum += junk[0]; }
                return sum;
            }
            function bump(ref leaf: Leaf): void { churn(); leaf.number += 10; leaf.text += "!"; }
            function work(): string
            {
                const cells = new Branch[2];
                cells[0].left.number = 7;
                cells[0].left.text = "kept " + 7;
                cells[1] = cells[0];
                const boxed: any = cells[0];
                bump(ref cells[1].left);
                cells[0].left.number = 9;
                const holder = new Holder();
                holder.branch = cells[1];
                cells[1].left.number = 21;
                churn();
                return $"{cells[0].left.number}|{cells[1].left.number}|{holder.branch.left.number}|{holder.branch.left.text}|{boxed.left.number}";
            }
            """;
        var options = new ASLOptions { FileName = "values.asl" };
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source, options).Bytes) : ASLScript.Forge(source, options);
        int collections = ForgeStats.Collections;
        Sweeper.ForcedThreshold = 512;
        try
        {
            Assert.Equal("9|21|17|kept 7!|7", script.Call("work"));
            Assert.True(ForgeStats.Collections > collections);
        }
        finally { Sweeper.ForcedThreshold = null; }
    }

    [Fact]
    public unsafe void AnInteriorRootKeepsItsArrayAndNestedReferencesAcrossCollections()
    {
        using ASLScript script = ASLScript.Forge(Types, new ASLOptions { FileName = "roots.asl" });
        using ForgeGate.Hold gate = ForgeGate.Enter();
        TypeSymbol type = script.Compilation.FindType("Branch")!;
        ulong info = ForgeArrays.Info(script.Compilation.Types.Aggregate(type));
        ulong* array = ForgeStructs.MakeArray(null, 40, info, type);
        var branch = (ulong*)array[2 + 17];
        var leaf = (ulong*)branch[1];
        Assert.Equal((ulong)array, branch[-1]);
        Assert.Equal((ulong)array, leaf[-1]);
        Assert.Equal(Sweeper.KindObject, Sweeper.KindOf(*leaf));
        int root = ForgeRoots.Hold(leaf);
        try
        {
            leaf[1] = 42;
            leaf[2] = (ulong)ForgeStrings.Make(null, "held by an interior reference");
            ForgeProperties.Set(null, leaf, "extra", ForgeStrings.Make(null, "also held"));
            for (int i = 0; i < 4; i++)
            {
                Sweeper.Collect(null);
                Assert.Equal(42UL, leaf[1]);
                Assert.Equal("held by an interior reference", ForgeStrings.Span((ulong*)leaf[2]).ToString());
                Assert.True(ForgeProperties.Get(leaf, "extra", out ulong extra));
                Assert.Equal("also held", ForgeStrings.Span((ulong*)extra).ToString());
                Assert.Equal(40UL, array[1]);
            }
        }
        finally
        {
            ForgeRoots.Release(root);
            Sweeper.Collect(null);
            Sweeper.Collect(null);
        }
    }

    [Fact]
    public unsafe void AClassAndItsNestedStructsShareOneAllocation()
    {
        using ASLScript script = ASLScript.Forge(Types, new ASLOptions { FileName = "nested.asl" });
        using ForgeGate.Hold gate = ForgeGate.Enter();
        TypeSymbol type = script.Compilation.FindType("Holder")!;
        long before = ForgeStats.Allocations;
        ulong* holder = ForgeStructs.Make(null, type);
        Assert.Equal(1, ForgeStats.Allocations - before);
        var branch = (ulong*)holder[1];
        var left = (ulong*)branch[1];
        var right = (ulong*)branch[2];
        Assert.Equal((ulong)holder, branch[-1]);
        Assert.Equal((ulong)holder, left[-1]);
        Assert.Equal((ulong)holder, right[-1]);
        Assert.True(holder < branch && branch < left && left < right);
    }
}
