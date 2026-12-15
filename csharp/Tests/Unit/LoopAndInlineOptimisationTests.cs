namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Image;

/// <summary>Inlining, numeric evaluation and loop motion preserve checked operations and number rules.</summary>
public class LoopAndInlineOptimisationTests
{
    [Fact]
    public void CheckedArraySwapsInlineAndStillSwapAliasedIndices()
    {
        const string source = """
            function swap(values: int[], a: int, b: int)
            {
                const held = values[a];
                values[a] = values[b];
                values[b] = held;
            }
            const values = [4, 7, 9];
            swap(values, 0, 2);
            swap(values, 1, 1);
            return values[0] * 100 + values[1] * 10 + values[2];
            """;
        var (_, module, _) = ASLScript.Compile(source, new ASLOptions { StandardLibrary = false });
        Assert.DoesNotContain(module.Functions.SelectMany(Code), ip => ip.Op == Op.Call && ip.Symbol?.Name == "swap");
        Assert.Contains(module.Functions.SelectMany(Code), ip => ip.Op == Op.ArrayLoad);
        Assert.Contains(module.Functions.SelectMany(Code), ip => ip.Op == Op.ArrayStore);
        CheckImage(source, 974, standardLibrary: false);
    }

    [Fact]
    public void NumericIdentityAndConstantReturnsInlineAndFoldTheCaller()
    {
        const string source = """
            function identity(value: int): int { return value; }
            function answer(): int { return 21; }
            return identity(answer()) * 2;
            """;
        var (_, module, _) = ASLScript.Compile(source, new ASLOptions { StandardLibrary = false });
        Assert.DoesNotContain(module.Functions.SelectMany(Code), ip => ip.Op == Op.Call);
        Assert.DoesNotContain(module.Functions.SelectMany(Code), ip => ip.Op == Op.Mul);
        CheckImage(source, 42, standardLibrary: false);
    }

    [Fact]
    public void InliningAssignsTheReturnAfterTheCalleesSideEffects()
    {
        const string source = """
            class Observation { public static seen: int; }
            function observe(ref value: int) { Observation.seen = value; }
            function helper(value: int, ref original: int): int
            {
                const result = value + 5;
                observe(ref original);
                return result;
            }
            let value = 9;
            value = helper(value, ref value);
            return Observation.seen + " " + value;
            """;
        var (_, module, _) = ASLScript.Compile(source);
        Assert.DoesNotContain(module.Functions.SelectMany(Code), ip => ip.Op == Op.Call && ip.Symbol?.Name == "helper");
        CheckImage(source, "9 14");
    }

    [Theory]
    [InlineData("9", """
        function beforeFault(values: int[], index: int): int
        {
            const answer = index + 5;
            values[index] = 17;
            return answer;
        }
        let answer = 9;
        try { answer = beforeFault([1], 5); }
        catch (OutOfRangeException error) { }
        return "" + answer;
        """)]
    [InlineData("index null 4", """
        function swap(values: int[], a: int, b: int)
        {
            const held = values[a];
            values[a] = values[b];
            values[b] = held;
        }
        function checkedSwap(values: int[], a: int, b: int) { swap(values, a, b); }
        let answer = "";
        const values = [4];
        try { checkedSwap(values, 0, 4); } catch (OutOfRangeException error) { answer += "index "; }
        const absent: int[] = null;
        try { checkedSwap(absent, 0, 0); } catch (NullReferenceException error) { answer += "null "; }
        return answer + values[0];
        """)]
    [InlineData("0.0 -Infinity false", """
        function addOne(value: float): float { return value + 1.0f; }
        function negative(value: double): double { return -value; }
        function equalSelf(value: double): bool { return value == value; }
        return (addOne(16777216.0f) - 16777216.0f) + " "
            + (1.0 / negative(0.0)) + " " + equalSelf(0.0 / 0.0);
        """)]
    [InlineData("-2147483648 -9223372036854775808 0", """
        function increment(value: int): int { return value + 1; }
        function quotient(value: long): long { return value / -1L; }
        function remainder(value: long): long { return value % -1L; }
        return increment(int.maxValue) + " " + quotient(long.minValue) + " " + remainder(long.minValue);
        """)]
    [InlineData("caught", """
        function divide(value: int): int { return 12 / value; }
        try { return "" + divide(0); }
        catch (DivideByZeroException error) { return "caught"; }
        """)]
    [InlineData("65537 1", """
        function conversions(value: double): string
        {
            const whole = (int)value;
            const character = (char)value;
            return whole + " " + (int)character;
        }
        return conversions(65537.0);
        """)]
    [InlineData("0 70 18", """
        function total(count: int, scale: int): int
        {
            let result = 0;
            for (let i = 0; i < count; i++) { result += scale * 3 + i; }
            return result;
        }
        function mutated(count: int): int
        {
            let scale = 1;
            let result = 0;
            for (let i = 0; i < count; i++) { result += scale * 3; scale++; }
            return result;
        }
        return total(0, 4) + " " + total(5, 4) + " " + mutated(3);
        """)]
    public void RuntimeAndImageKeepFaultsOverflowRoundingAndLoopMutation(string expected, string source)
        => CheckImage(source, expected);

    [Fact]
    public void AnInvariantChainMovesBeforeTheLoopButLoadsAndDivisionStayInside()
    {
        var (function, entry, body) = Loop();
        BytecodeInstruction first = Value(function, body, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(1), BytecodeOperand.Immediate(3));
        BytecodeInstruction next = Value(function, body, Op.Add, BytecodeType.Int, BytecodeOperand.Register(first.Result), BytecodeOperand.Immediate(2));
        BytecodeInstruction changing = Value(function, body, Op.Mul, BytecodeType.Int, BytecodeOperand.Slot(0, 4), BytecodeOperand.Immediate(3));
        BytecodeInstruction divides = Value(function, body, Op.Div, BytecodeType.Int, BytecodeOperand.Immediate(10), BytecodeOperand.Parameter(1));
        FinishLoop(function, body);

        Assert.Equal(2, Optimise.HoistLoopInvariants(function));
        Assert.Contains(first, entry.Instructions);
        Assert.Contains(next, entry.Instructions);
        Assert.Contains(changing, body.Instructions);
        Assert.Contains(divides, body.Instructions);
        Assert.Equal(Op.Br, entry.Instructions[^1].Op);
        Assert.True(entry.Instructions.IndexOf(first) < entry.Instructions.IndexOf(next));
    }

    [Fact]
    public void LoopsWithExceptionEntriesOrCallsAreLeftInPlace()
    {
        foreach (bool exception in new[] { false, true })
        {
            var (function, _, body) = Loop();
            BytecodeInstruction value = Value(function, body, Op.Mul, BytecodeType.Int, BytecodeOperand.Parameter(1), BytecodeOperand.Immediate(3));
            if (exception) value.Unwind = function.Blocks[^1];
            else body.Instructions.Add(new BytecodeInstruction { Op = Op.Call });
            FinishLoop(function, body);
            Assert.Equal(0, Optimise.HoistLoopInvariants(function));
            Assert.Contains(value, body.Instructions);
        }
    }

    [Fact]
    public void FoldingRoundsEveryFloatOperationAndKeepsIntegerDivideByZero()
    {
        var function = new BytecodeFunction(null, "numbers");
        BytecodeBlock entry = function.AddBlock("entry");
        var single = new BytecodeType(BytecodeTypeKind.F32);
        BytecodeInstruction sum = Value(function, entry, Op.AddReal, single,
            BytecodeOperand.ImmediateReal(16777216), BytecodeOperand.ImmediateReal(1));
        BytecodeInstruction difference = Value(function, entry, Op.SubReal, single,
            BytecodeOperand.Register(sum.Result), BytecodeOperand.ImmediateReal(16777216));
        BytecodeInstruction fault = Value(function, entry, Op.Div, BytecodeType.Int, BytecodeOperand.Immediate(3), BytecodeOperand.Immediate(0));
        Void(entry, Op.Ret, BytecodeOperand.Register(difference.Result));

        Assert.True(Optimise.FoldNumericConstants(function) > 0);
        Assert.Equal(0, entry.Instructions[^1].Operands[0].RealValue);
        Assert.Contains(fault, entry.Instructions);
        Assert.Equal(Op.Div, fault.Op);
        Assert.DoesNotContain(entry.Instructions, ip => ip.Op is Op.AddReal or Op.SubReal);
    }

    [Fact]
    public void ConstantsExposedByInliningAlsoFoldFusedBranches()
    {
        var function = new BytecodeFunction(null, "branch");
        BytecodeBlock entry = function.AddBlock("entry"), yes = function.AddBlock("yes"), no = function.AddBlock("no");
        BytecodeInstruction value = Value(function, entry, Op.Mul, BytecodeType.Int, BytecodeOperand.Immediate(6), BytecodeOperand.Immediate(7));
        var branch = new BytecodeInstruction { Op = Op.BrEq, Type = BytecodeType.Int };
        branch.Operands.AddRange([BytecodeOperand.Register(value.Result), BytecodeOperand.Immediate(42), BytecodeOperand.ForBlock(yes), BytecodeOperand.ForBlock(no)]);
        entry.Instructions.Add(branch);
        Void(yes, Op.Ret, BytecodeOperand.Immediate(1));
        Void(no, Op.Ret, BytecodeOperand.Immediate(0));

        Assert.True(Optimise.FoldNumericConstants(function) > 0);
        Assert.Equal(Op.Br, branch.Op);
        Assert.Equal(yes, Assert.Single(branch.Operands).Block);
    }

    [Fact]
    public void FoldingLeavesBooleanRealConversionsAndSlotNarrowingToTheBackend()
    {
        var function = new BytecodeFunction(null, "conversions");
        BytecodeBlock entry = function.AddBlock("entry");
        BytecodeInstruction boolean = Value(function, entry, Op.Conv, BytecodeType.Bool, BytecodeOperand.ImmediateReal(257.0));
        boolean.SecondType = BytecodeType.Double;
        BytecodeInstruction narrow = Value(function, entry, Op.Conv, BytecodeType.Int, BytecodeOperand.Immediate(257));
        narrow.SecondType = BytecodeType.Int;
        narrow.Result = 0;
        narrow.ResultIsSlot = true;
        narrow.ResultSlotWidth = 1;

        Assert.Equal(0, Optimise.FoldNumericConstants(function));
        Assert.Equal(Op.Conv, boolean.Op);
        Assert.Equal(Op.Conv, narrow.Op);
    }

    [Fact]
    public void NarrowIntegerShiftsUseTheSameFiveBitCountAsTheBackend()
    {
        var function = new BytecodeFunction(null, "shift");
        BytecodeBlock entry = function.AddBlock("entry");
        BytecodeInstruction shift = Value(function, entry, Op.Shl, new BytecodeType(BytecodeTypeKind.I8),
            BytecodeOperand.Immediate(1), BytecodeOperand.Immediate(32));
        Void(entry, Op.Ret, BytecodeOperand.Register(shift.Result));

        Assert.True(Optimise.FoldNumericConstants(function) > 0);
        Assert.Equal(1, entry.Instructions[^1].Operands[0].Constant);
    }

    [Fact]
    public void BranchCleanupRemovesAnUnreachableExceptionRegionTogether()
    {
        var function = new BytecodeFunction(null, "cleanup");
        function.ParameterTypes.Add(BytecodeType.Bool);
        BytecodeBlock entry = function.AddBlock("entry"), orphan = function.AddBlock("orphan"),
            left = function.AddBlock("left"), right = function.AddBlock("right");
        Void(entry, Op.Ret, BytecodeOperand.Immediate(0));
        BytecodeInstruction exception = Value(function, orphan, Op.LandingPad, BytecodeType.Pointer);
        Void(orphan, Op.BrIf, BytecodeOperand.Parameter(0), BytecodeOperand.ForBlock(left), BytecodeOperand.ForBlock(right));
        Void(left, Op.ThrowTo, BytecodeOperand.Register(exception.Result), BytecodeOperand.ForBlock(entry));
        Void(right, Op.ThrowTo, BytecodeOperand.Register(exception.Result), BytecodeOperand.ForBlock(entry));

        Assert.Equal(3, Optimise.MergeBlocks(function));
        Assert.Equal(entry, Assert.Single(function.Blocks));
    }

    private static void CheckImage(string source, object expected, bool standardLibrary = true)
    {
        var options = new ASLOptions { StandardLibrary = standardLibrary };
        using ASLScript script = ASLScript.Forge(source, options);
        Assert.Equal(expected, script.Run());
        byte[] image = ASLX.Compile(source, options).Bytes;
        using ASLScript loaded = ASLScript.Load(image);
        Assert.Equal(expected, loaded.Run());
    }

    private static (BytecodeFunction Function, BytecodeBlock Entry, BytecodeBlock Body) Loop()
    {
        var function = new BytecodeFunction(null, "loop") { ReturnType = BytecodeType.Int };
        function.ParameterTypes.AddRange([BytecodeType.Bool, BytecodeType.Int]);
        BytecodeBlock entry = function.AddBlock("entry"), header = function.AddBlock("header"),
            body = function.AddBlock("body"), done = function.AddBlock("done");
        Value(function, entry, Op.Alloca, BytecodeType.Int);
        Void(entry, Op.Br, BytecodeOperand.ForBlock(header));
        Void(header, Op.BrIf, BytecodeOperand.Parameter(0), BytecodeOperand.ForBlock(body), BytecodeOperand.ForBlock(done));
        Void(done, Op.Ret, BytecodeOperand.Immediate(0));
        return (function, entry, body);
    }

    private static void FinishLoop(BytecodeFunction function, BytecodeBlock body)
        => Void(body, Op.Br, BytecodeOperand.ForBlock(function.Blocks[1]));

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
