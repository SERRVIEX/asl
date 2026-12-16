namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class BranchShortcutTests
{
    [Fact]
    public void NestedJoinsReachTheSharedBodyDirectly()
    {
        var function = new BytecodeFunction(null, "nested") { ReturnType = BytecodeType.Int };
        function.ParameterTypes.AddRange([BytecodeType.Bool, BytecodeType.Bool, BytecodeType.Bool]);
        var entry = function.AddBlock("entry");
        var inner = function.AddBlock("inner");
        var outer = function.AddBlock("outer");
        var second = function.AddBlock("second");
        var third = function.AddBlock("third");
        var done = function.AddBlock("done");
        var other = function.AddBlock("other");

        Branch(entry, 0, inner, second);
        Jump(inner, outer);
        Jump(outer, done);
        Branch(second, 1, outer, third);
        Branch(third, 2, done, other);
        done.Instructions.Add(new() { Op = Op.Ret, Operands = { BytecodeOperand.Immediate(4) } });
        other.Instructions.Add(new() { Op = Op.Ret, Operands = { BytecodeOperand.Immediate(5) } });

        Optimise.Run(function);

        Assert.Equal(new[] { entry, second, third, done, other }, function.Blocks);
        Assert.Equal(3, done.Index);
        foreach (var block in new[] { entry, second, third })
            Assert.Same(done, Assert.Single(block.Code).Args[1].Block);
        Assert.Same(other, third.Code[0].Args[2].Block);
    }

    [Fact]
    public void CyclicJumpsKeepTheirBackEdge()
    {
        var function = new BytecodeFunction(null, "cycle");
        function.ParameterTypes.Add(BytecodeType.Bool);
        var entry = function.AddBlock("entry");
        var left = function.AddBlock("left");
        var right = function.AddBlock("right");
        Branch(entry, 0, left, right);
        Jump(left, right);
        Jump(right, left);

        Optimise.Run(function);

        Assert.Same(right, Assert.Single(left.Code).Args[0].Block);
        Assert.Same(left, Assert.Single(right.Code).Args[0].Block);
    }

    [Fact]
    public void ContinueAndUnwindBothRunFinally()
    {
        const string source = """
            let total = 0;
            for (let i = 0; i < 5; i++)
            {
                try
                {
                    if (i == 0) total += 1;
                    else if (i == 1) total += 2;
                    else if (i == 2) continue;
                    else total += 6 / (i - 3);
                }
                catch (DivideByZeroException error) { total += 3; }
                finally { total += 10; }
            }
            return total;
            """;
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(62, script.Run());
        using ASLScript loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(62, loaded.Run());
    }

    private static void Jump(BytecodeBlock block, BytecodeBlock target)
        => block.Instructions.Add(new() { Op = Op.Br, Operands = { BytecodeOperand.ForBlock(target) } });

    private static void Branch(BytecodeBlock block, int condition, BytecodeBlock yes, BytecodeBlock no)
        => block.Instructions.Add(new()
        {
            Op = Op.BrIf,
            Operands = { BytecodeOperand.Parameter(condition), BytecodeOperand.ForBlock(yes), BytecodeOperand.ForBlock(no) },
        });
}
