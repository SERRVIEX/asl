namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

/// <summary>Cross-block value reuse and comparison fusion, including the paths where reuse is unsafe.</summary>
public class ExpressionOptimisationTests
{
    [Fact]
    public void ACalculationDominatingBothBranchesIsComputedOnce()
    {
        const string source = """
            function calculate(a: int, b: int, choose: bool): int
            {
                const original = a * b;
                if (choose) { return a * b + original; }
                return a * b - original;
            }
            return calculate(5, 7, true) + calculate(5, 7, false);
            """;
        var (_, module, _) = ASLScript.Compile(source, new ASLOptions { StandardLibrary = false });
        BytecodeFunction function = Assert.Single(module.Functions, f => f.Symbol?.Name == "calculate");
        Assert.Single(Code(function), ip => ip.Op == Op.Mul);
        Assert.DoesNotContain(Code(function), ip => ip.Op == Op.Load || ip.Op == Op.Store);
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(70, script.Run());
        byte[] image = ASLX.Compile(source, new ASLOptions { StandardLibrary = false }).Bytes;
        using ASLScript loaded = ASLScript.Load(image);
        Assert.Equal(70, loaded.Run());
    }

    [Fact]
    public void ForwardedParameterLocalsKeepSmallHelpersInlineable()
    {
        const string source = """
            function square(value: int): int { return value * value; }
            return square(7);
            """;
        var (_, module, _) = ASLScript.Compile(source, new ASLOptions { StandardLibrary = false });
        Assert.DoesNotContain(module.Functions.SelectMany(Code), ip => ip.Op == Op.Call && ip.Symbol?.Name == "square");
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(49, script.Run());
    }

    [Fact]
    public void InliningRefreshesACachedPlanAfterOptimisingItsCallee()
    {
        // early caches combine's plan, then combine is optimised before later uses that plan.
        // Inlining offset makes two equal products; reusing one changes the returned add's operands.
        const string source = """
            function early(value: int): int { return combine(value); }
            function combine(value: int): int { return offset(value) + 3 * value; }
            function later(value: int): int { return combine(value); }
            function offset(value: int): int { return 3 * value + 1; }
            return early(3) + later(4);
            """;
        byte[] image = ASLX.Compile(source, new ASLOptions { StandardLibrary = false }).Bytes;
        using ASLScript loaded = ASLScript.Load(image);
        Assert.Equal(44, loaded.Run());
    }

    [Fact]
    public void SiblingBranchesDoNotShareTheirCalculations()
    {
        var function = Function();
        BytecodeBlock entry = function.AddBlock("entry"), left = function.AddBlock("left"), right = function.AddBlock("right");
        Void(entry, Op.BrIf, BytecodeOperand.Parameter(2), BytecodeOperand.ForBlock(left), BytecodeOperand.ForBlock(right));
        BytecodeInstruction a = Value(function, left, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        Void(left, Op.Ret, BytecodeOperand.Register(a.Result));
        BytecodeInstruction b = Value(function, right, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        Void(right, Op.Ret, BytecodeOperand.Register(b.Result));

        Assert.Equal(0, Optimise.ReuseExpressions(function));
        Assert.Equal(2, Code(function).Count(ip => ip.Op == Op.Mul));
    }

    [Fact]
    public void AHandlerDoesNotReuseWorkAfterTheThrowingInstruction()
    {
        var function = Function();
        BytecodeBlock entry = function.AddBlock("entry"), handler = function.AddBlock("handler");
        BytecodeInstruction fault = Value(function, entry, Op.Div, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        fault.Unwind = handler;
        BytecodeInstruction normal = Value(function, entry, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        Void(entry, Op.Ret, BytecodeOperand.Register(normal.Result));
        BytecodeInstruction caught = Value(function, handler, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        Void(handler, Op.Ret, BytecodeOperand.Register(caught.Result));

        Assert.Equal(0, Optimise.ReuseExpressions(function));
        Assert.Equal(2, Code(function).Count(ip => ip.Op == Op.Mul));
    }

    [Theory]
    [InlineData(Op.CmpLt, Op.BrLt)]
    [InlineData(Op.CmpLtReal, Op.BrLtReal)]
    public void AComparisonFusesAcrossIndependentWork(Op comparison, Op fused)
    {
        var function = Function();
        BytecodeBlock entry = function.AddBlock("entry"), yes = function.AddBlock("yes"), no = function.AddBlock("no");
        BytecodeType type = comparison == Op.CmpLtReal ? BytecodeType.Double : BytecodeType.Int;
        BytecodeInstruction compare = Value(function, entry, comparison, type, BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1));
        BytecodeInstruction independent = Value(function, entry, Op.Add, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Immediate(3));
        Void(entry, Op.BrIf, BytecodeOperand.Register(compare.Result), BytecodeOperand.ForBlock(yes), BytecodeOperand.ForBlock(no));
        Void(yes, Op.Ret, BytecodeOperand.Register(independent.Result));
        Void(no, Op.Ret, BytecodeOperand.Immediate(0));

        Assert.Equal(1, Optimise.FuseCompareBranches(function));
        Assert.Equal(fused, entry.Instructions[^1].Op);
        Assert.DoesNotContain(Code(function), ip => ip.Op == comparison);
        Assert.Contains(independent, entry.Instructions);
    }

    [Fact]
    public void AComparisonOfASlotStaysBeforeItsWrite()
    {
        var function = Function();
        BytecodeBlock entry = function.AddBlock("entry"), yes = function.AddBlock("yes"), no = function.AddBlock("no");
        BytecodeInstruction compare = Value(function, entry, Op.CmpLt, BytecodeType.Int, BytecodeOperand.Slot(0, 4), BytecodeOperand.Immediate(10));
        BytecodeInstruction write = Value(function, entry, Op.Add, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Immediate(3));
        write.Result = 0;
        write.ResultIsSlot = true;
        write.ResultSlotWidth = 4;
        Void(entry, Op.BrIf, BytecodeOperand.Register(compare.Result), BytecodeOperand.ForBlock(yes), BytecodeOperand.ForBlock(no));
        Void(yes, Op.Ret, BytecodeOperand.Immediate(1));
        Void(no, Op.Ret, BytecodeOperand.Immediate(0));

        Assert.Equal(0, Optimise.FuseCompareBranches(function));
        Assert.Equal(Op.BrIf, entry.Instructions[^1].Op);
    }

    [Fact]
    public void NarrowingStoresAreNotForwardedAsWideValues()
    {
        var function = Function();
        BytecodeBlock entry = function.AddBlock("entry");
        var narrow = new BytecodeType(BytecodeTypeKind.I8);
        BytecodeInstruction address = Value(function, entry, Op.Alloca, narrow);
        BytecodeInstruction wide = Value(function, entry, Op.Add, BytecodeType.Int, BytecodeOperand.Parameter(0), BytecodeOperand.Immediate(10));
        var store = new BytecodeInstruction { Op = Op.Store, Type = narrow };
        store.Operands.AddRange([BytecodeOperand.Register(wide.Result), BytecodeOperand.Register(address.Result)]);
        entry.Instructions.Add(store);
        BytecodeInstruction load = Value(function, entry, Op.Load, narrow, BytecodeOperand.Register(address.Result));
        Void(entry, Op.Ret, BytecodeOperand.Register(load.Result));

        Assert.Equal(0, Optimise.ReuseExpressions(function));
        Assert.Contains(load, entry.Instructions);
        Assert.Contains(store, entry.Instructions);
    }

    [Theory]
    [InlineData("58", """
        function change(ref value: int) { value = 9; }
        function calculate(value: int): int
        {
            const first = value * 2;
            change(ref value);
            return first + value * 2;
        }
        return "" + calculate(20);
        """)]
    [InlineData("40", """
        function total(count: int): int
        {
            let answer = 0;
            for (let i = 0; i < count; i++)
            {
                const twice = i * 2;
                answer += twice + i * 2;
            }
            return answer;
        }
        return "" + total(5);
        """)]
    [InlineData("15", """
        class Box { public value: int; }
        function calculate(box: Box): int
        {
            const first = box.value * 3;
            box.value++;
            return first + box.value * 3;
        }
        const box = new Box();
        box.value = 2;
        return "" + calculate(box);
        """)]
    [InlineData("-2 true", """
        function calculate(value: int): string
        {
            const first = value * 2;
            return first + " " + (first == value * 2);
        }
        return calculate(int.maxValue);
        """)]
    [InlineData("0.0", """
        function calculate(value: float): float
        {
            const first = value + 1.0f;
            return first + (value + 1.0f) - value * 2.0f;
        }
        return "" + calculate(16777216.0f);
        """)]
    [InlineData("false -Infinity", """
        function compare(value: double): bool
        {
            const first = value + value;
            return first == value + value;
        }
        function negativeZero(value: double): double
        {
            const first = value * 2.0;
            return 1.0 / (first + value * 2.0);
        }
        return compare(0.0 / 0.0) + " " + negativeZero(-0.0);
        """)]
    [InlineData("0", """
        import { DivideByZeroException } from System;
        function calculate(value: int, divisor: int): int
        {
            try
            {
                const answer = value / divisor;
                return answer + value * divisor;
            }
            catch (DivideByZeroException error) { return value * divisor; }
        }
        return "" + calculate(7, 0);
        """)]
    public void ReuseKeepsMutationLoopsExceptionsAndNumberRules(string expected, string source)
    {
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run()?.ToString());
    }

    private static BytecodeFunction Function()
    {
        var function = new BytecodeFunction(null, "test") { ReturnType = BytecodeType.Int };
        function.ParameterTypes.AddRange([BytecodeType.Int, BytecodeType.Int, BytecodeType.Bool]);
        return function;
    }

    private static IEnumerable<BytecodeInstruction> Code(BytecodeFunction function) => function.Blocks.SelectMany(block => block.Instructions);

    private static BytecodeInstruction Value(BytecodeFunction function, BytecodeBlock block, Op op, BytecodeType type, params BytecodeOperand[] operands)
    {
        var instruction = new BytecodeInstruction { Op = op, Type = type, Result = function.NextRegister() };
        instruction.Operands.AddRange(operands);
        block.Instructions.Add(instruction);
        return instruction;
    }

    private static void Void(BytecodeBlock block, Op op, params BytecodeOperand[] operands)
    {
        var instruction = new BytecodeInstruction { Op = op };
        instruction.Operands.AddRange(operands);
        block.Instructions.Add(instruction);
    }
}
