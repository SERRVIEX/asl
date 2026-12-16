namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

public class DeadCodeTests
{
    private const string Prune = """
        function prune(x: int, up: bool): int
        {
            const ignored = (x + 1) * 37;
            let result = x * 90;
            if (up) result = x + 1;
            else result = x - 1;
            let leftover = x * 9;
            for (let i = 0; i < x; i++) leftover = leftover * 3 + i;
            return result;
        }
        return prune(7, true) + prune(5, false);
        """;

    [Fact]
    public void DeadArithmeticIncludesOverwrittenStoresAndUnusedRecurrences()
    {
        var (_, module, _) = ASLScript.Compile(Prune);
        var body = Assert.Single(module.Functions, f => f.Symbol?.Name == "prune");
        Assert.DoesNotContain(body.Blocks.SelectMany(b => b.Instructions), ip => ip.Op == Op.Mul);
        CheckImage("12", Prune);
    }

    [Fact]
    public void PromotedWriteCanDieBeforeAnotherWriteButKeepsItsInputsWhenRead()
    {
        var function = new BytecodeFunction(null, "promoted") { ReturnType = BytecodeType.Int };
        function.ParameterTypes.Add(BytecodeType.Int);
        BytecodeBlock block = function.AddBlock("entry");
        block.Instructions.Add(new BytecodeInstruction
        {
            Op = Op.Alloca, Result = function.NextRegister(), Type = BytecodeType.Int, IntConstant = 1,
        });
        BytecodeOperand slot = BytecodeOperand.Slot(0, 4, false);
        foreach (Op op in new[] { Op.Mul, Op.Sub, Op.Add })
            block.Instructions.Add(new BytecodeInstruction
            {
                Op = op, Type = BytecodeType.Int, Result = 0, ResultIsSlot = true, ResultSlotWidth = 4,
                Operands = { op == Op.Add ? slot : BytecodeOperand.Parameter(0), BytecodeOperand.Immediate(5) },
            });
        block.Instructions.Add(new BytecodeInstruction { Op = Op.Ret, Type = BytecodeType.Int, Operands = { slot } });

        Optimise.Run(function);
        Assert.Equal(new[] { Op.Alloca, Op.Sub, Op.Add, Op.Ret }, block.Code.Select(ip => ip.Op));
    }

    [Theory]
    [InlineData("24", """
        function adjust(x: int, up: bool): int
        {
            let value = x * 2;
            if (up) value += 4;
            return value;
        }
        return adjust(5, false) + adjust(5, true);
        """)]
    [InlineData("28", """
        function sum(n: int): int
        {
            let total = 4;
            for (let i = 0; i < n; i++)
            {
                if (i == 2) continue;
                total += i * 2 + 1;
            }
            return total;
        }
        return sum(0) + sum(5);
        """)]
    [InlineData("12", """
        function capture(ref value: int): int { return value; }
        function change(x: int): int
        {
            let value = x * 2;
            const first = capture(ref value);
            value = 2;
            return first + value;
        }
        return change(5);
        """)]
    [InlineData("11", """
        let calls = 0;
        function tick(): int { calls++; return 99; }
        function change(): int
        {
            let value = tick();
            value = 10;
            return value;
        }
        return change() + calls;
        """)]
    [InlineData("17", """
        function divide(x: int, divisor: int): int
        {
            let value = x + 1;
            try
            {
                const ignored = 9 / divisor;
                value = 1;
            }
            catch { return value; }
            return value;
        }
        return divide(15, 0) + divide(15, 3);
        """)]
    [InlineData("21", """
        function read(i: int): int
        {
            const values = [2, 3];
            try
            {
                const ignored = values[i];
                return 1;
            }
            catch { return 20; }
        }
        return read(0) + read(5);
        """)]
    [InlineData("43", """
        function run(n: int): int
        {
            let value = 1;
            switch (n)
            {
                case 1: value = 9; break;
                case 2: value = 33; break;
            }
            return value;
        }
        return run(0) + run(1) + run(2);
        """)]
    public void PathsAliasesAndObservableEffectsSurvive(string expected, string source) => CheckImage(expected, source);

    private static void CheckImage(string expected, string source)
    {
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run()?.ToString());
        using ASLScript loaded = ASLScript.Load(ASLX.Compile(source).Bytes);
        Assert.Equal(expected, loaded.Run()?.ToString());
    }
}
