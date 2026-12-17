namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;
using ASL.Runtime;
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
        foreach (int length in new[] { 40, 4000 })
        {
            ulong* array = ForgeStructs.MakeArray(null, length, info, ForgeTypes.Id(type));

            // One element after another, its four values and nothing else: a struct's pointer is to the word before them
            ulong* branch = ForgeArrays.Place(array, 17);
            Assert.Equal((nint)(array + 1 + (17 * 4)), (nint)branch);
            ulong* right = branch + 2;
            int root = ForgeRoots.Hold(right);
            try
            {
                right[1] = 42;
                right[2] = (ulong)ForgeStrings.Make(null, "held by an interior reference");
                for (int i = 0; i < 4; i++)
                {
                    Sweeper.Collect(null);
                    Assert.Equal(42UL, right[1]);
                    Assert.Equal("held by an interior reference", ForgeStrings.Span((ulong*)right[2]).ToString());
                    Assert.Equal((ulong)length, array[1]);
                }
            }
            finally
            {
                ForgeRoots.Release(root);
                Sweeper.Collect(null);
                Sweeper.Collect(null);
            }
        }
    }

    [Fact]
    public unsafe void AClassHoldsTheValuesOfItsStructsInItsOwnWords()
    {
        using ASLScript script = ASLScript.Forge(Types + "class After extends Holder { public last: int; }", new ASLOptions { FileName = "nested.asl" });
        using ForgeGate.Hold gate = ForgeGate.Enter();
        TypeSymbol type = script.Compilation.FindType("After")!;
        long before = ForgeStats.Allocations;
        ulong* after = ForgeStructs.Make(null, type);
        Assert.Equal(1, ForgeStats.Allocations - before);

        // The header, the two leaves of two values each, and the field of the class that derives from it
        ForgeTypeInfo info = ForgeTypes.Infos[ForgeTypes.Id(type)];
        Assert.Equal(5 * sizeof(ulong), info.Bytes);
        Assert.Equal([2, 4], new ReadOnlySpan<int>(info.ReferenceWords, info.ReferenceCount).ToArray());
        Assert.Equal(0, info.Plan->NestedCount);
        for (int word = 1; word <= 5; word++) Assert.Equal(0UL, after[word]);
    }

    // As C# lays them out: in order, each where a multiple of its own size is, and the whole a multiple of the largest
    [Theory]
    [InlineData("Vec", 12, new[] { 0, 4, 8 })]
    [InlineData("Flags", 3, new[] { 0, 1, 2 })]
    [InlineData("Mixed", 32, new[] { 0, 4, 8, 16, 24 })]
    [InlineData("Outer", 20, new[] { 0, 1, 4, 16 })]
    [InlineData("Owner", 32, new[] { 0, 8, 24 })]
    public void AStructsValuesTakeWhatTheirTypesDo(string name, int bytes, int[] offsets)
    {
        using ASLScript script = ASLScript.Forge("""
            struct Vec { x: float; y: float; z: float; }
            struct Flags { a: bool; b: byte; c: bool; }
            struct Mixed { on: bool; count: int; wide: double; text: string; last: byte; }
            struct Outer { on: bool; flags: Flags; at: Vec; mark: char; }
            class Owner { on: bool; at: Vec; count: int; }
            """, new ASLOptions { FileName = "layout.asl" });
        using ForgeGate.Hold gate = ForgeGate.Enter();
        RuntimeLayout layout = RuntimeLayout.Of(script.Compilation.FindType(name)!);
        Assert.Equal(bytes, layout.Bytes);
        Assert.Equal(offsets, layout.Places.Select(place => ForgeCells.OffsetOf(place) - sizeof(ulong)));
    }

    // Of a generic type a field's struct may be one kind or another: those stay objects of their own inside their owner
    [Fact]
    public unsafe void AGenericStructStaysAnObjectInItsOwner()
    {
        using ASLScript script = ASLScript.Forge("""
            struct Leaf { public number: int; public text: string; }
            struct Pair<T> { public first: T; public second: T; }
            class Holder { public pair: Pair<Leaf>; public own: Leaf; }
            function work(): string
            {
                const holder = new Holder();
                holder.pair.second.number = 3;
                holder.own = holder.pair.second;
                holder.own.text = "own";
                const cells = new Pair<Leaf>[3];
                cells[1] = holder.pair;
                cells[1].second.number++;
                return $"{holder.pair.second.number}|{cells[1].second.number}|{cells[2].second.number}|{holder.own.number}{holder.own.text}";
            }
            """, new ASLOptions { FileName = "generic.asl" });
        Sweeper.ForcedThreshold = 512;
        try { Assert.Equal("3|4|0|3own", script.Call("work")); }
        finally { Sweeper.ForcedThreshold = null; }
    }
}
