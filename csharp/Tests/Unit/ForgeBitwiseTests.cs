namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Image;

public class ForgeBitwiseTests
{
    private static readonly (Op First, Op Second)[] Pairs =
    [
        (Op.Or, Op.Or), (Op.Or, Op.Shl), (Op.Or, Op.Shr), (Op.Or, Op.Ushr),
        (Op.Shr, Op.Xor), (Op.Ushr, Op.Xor), (Op.Neg, Op.And), (Op.Not, Op.And),
    ];

    public static IEnumerable<object[]> Chains()
    {
        foreach ((Op first, Op second) in Pairs)
        foreach (bool wide in new[] { false, true })
        foreach (bool left in new[] { false, true })
            yield return [first, second, wide, left];
    }

    [Theory]
    [MemberData(nameof(Chains))]
    public void SelectedPairsUseOneHandlerAndMatchIntegerSemantics(Op first, Op second, bool wide, bool left)
    {
        BytecodeType type = wide ? BytecodeType.Long : BytecodeType.Int;
        using ForgeFunction forge = Compile(Chain(first, second, type, type, left));
        Assert.Equal(2, forge.InstructionCount); // one fused pair followed by the return

        long[] boundaries = wide
            ? [long.MinValue, long.MinValue + 1, int.MinValue, -65, -33, -1, 0, 1, 31, 32, 63, 64, int.MaxValue, long.MaxValue]
            : [int.MinValue, int.MinValue + 1, -65, -33, -1, 0, 1, 31, 32, 63, 64, int.MaxValue];
        int[] shifts = [-65, -33, -1, 0, 31, 32, 63, 64];
        foreach (long value in boundaries)
        foreach (int shift in shifts)
        {
            Check(value, shift, shift);
            Check(shift, 0, value); // first result is also tested as the second shift's count
            Check(value, value, ~value);
        }

        var random = new Random(0x5A17);
        for (int i = 0; i < 256; i++)
            Check(Fit(random.NextInt64(long.MinValue, long.MaxValue), wide),
                Fit(random.NextInt64(long.MinValue, long.MaxValue), wide),
                Fit(random.NextInt64(long.MinValue, long.MaxValue), wide));

        void Check(long a, long b, long c)
        {
            long intermediate = Evaluate(first, a, b, wide);
            long expected = left ? Evaluate(second, intermediate, c, wide) : Evaluate(second, c, intermediate, wide);
            Assert.Equal(expected, forge.Run(a, b, c));
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void AResultReadTwiceIsNotFused(bool wide)
    {
        BytecodeType type = wide ? BytecodeType.Long : BytecodeType.Int;
        BytecodeFunction function = Chain(Op.Or, Op.Or, type, type, left: true);
        BytecodeInstruction second = function.Blocks[0].Instructions[1];
        second.Operands[1] = second.Operands[0];
        using ForgeFunction forge = Compile(function);
        Assert.Equal(3, forge.InstructionCount);
        Assert.Equal(Fit(-37 | 18, wide), forge.Run(-37, 18, 0));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void DifferentIntermediateWidthsAreNotFused(bool left)
    {
        using ForgeFunction forge = Compile(Chain(Op.Neg, Op.And, BytecodeType.Int, BytecodeType.Long, left));
        Assert.Equal(3, forge.InstructionCount);
        // Negating int.MinValue wraps before the value is used by the long operation.
        Assert.Equal((long)int.MinValue, forge.Run(int.MinValue, 0, -1));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void SourceAndImagesPreserveMaskAndShiftResults(bool image)
    {
        const string source = """
            function narrow(a: int, b: int, count: int): int
            {
                const shifted = (a | b) >>> count;
                const mask = (-a) & b;
                return shifted ^ mask;
            }
            function wide(a: long, b: long, count: int): long
            {
                const shifted = (a | b) >> count;
                const mask = (~a) & b;
                return shifted ^ mask;
            }
            """;
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
        foreach (int shift in new[] { -65, -33, -1, 0, 31, 32, 63, 64 })
        {
            const int a = int.MinValue, b = 0x12345678;
            Assert.Equal(unchecked(((a | b) >>> shift) ^ (-a & b)), script.Call<int>("narrow", a, b, shift));
            const long x = long.MinValue, y = 0x123456789ABCDEF;
            Assert.Equal(((x | y) >> shift) ^ (~x & y), script.Call<long>("wide", x, y, shift));
        }
    }

    private static BytecodeFunction Chain(Op first, Op second, BytecodeType input, BytecodeType output, bool left)
    {
        var function = new BytecodeFunction(null, "bitwisePair") { ReturnType = output };
        function.ParameterTypes.AddRange([input, input, output]);
        BytecodeBlock block = function.AddBlock("entry");
        int temporary = function.NextRegister(), result = function.NextRegister();
        var before = new BytecodeInstruction { Op = first, Type = input, Result = temporary };
        before.Operands.Add(BytecodeOperand.Parameter(0));
        if (first is not (Op.Neg or Op.Not)) before.Operands.Add(BytecodeOperand.Parameter(1));
        block.Instructions.Add(before);
        var after = new BytecodeInstruction { Op = second, Type = output, Result = result };
        BytecodeOperand value = BytecodeOperand.Register(temporary), other = BytecodeOperand.Parameter(2);
        after.Operands.Add(left ? value : other);
        after.Operands.Add(left ? other : value);
        block.Instructions.Add(after);
        var ret = new BytecodeInstruction { Op = Op.Ret, Type = output };
        ret.Operands.Add(BytecodeOperand.Register(result));
        block.Instructions.Add(ret);
        return function;
    }

    private static ForgeFunction Compile(BytecodeFunction function)
    {
        foreach (BytecodeBlock block in function.Blocks) block.Freeze();
        return ForgeCompiler.Compile(function, out string? reason) ?? throw new Xunit.Sdk.XunitException(reason);
    }

    private static long Fit(long value, bool wide) => wide ? value : unchecked((int)value);

    private static long Evaluate(Op op, long a, long b, bool wide)
    {
        if (!wide)
        {
            int x = unchecked((int)a), y = unchecked((int)b);
            return op switch
            {
                Op.Or => x | y, Op.And => x & y, Op.Xor => x ^ y,
                Op.Shl => x << y, Op.Shr => x >> y, Op.Ushr => x >>> y,
                Op.Neg => unchecked(-x), Op.Not => ~x,
                _ => throw new ArgumentOutOfRangeException(nameof(op)),
            };
        }
        return op switch
        {
            Op.Or => a | b, Op.And => a & b, Op.Xor => a ^ b,
            Op.Shl => a << (int)b, Op.Shr => a >> (int)b, Op.Ushr => a >>> (int)b,
            Op.Neg => unchecked(-a), Op.Not => ~a,
            _ => throw new ArgumentOutOfRangeException(nameof(op)),
        };
    }
}
