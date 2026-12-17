namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;

public class ForgeRegisterTests
{
    [Fact]
    public void LongExpressionUsesAConstantSizeFrameAndPreservesEveryIntermediate()
    {
        var function = new BytecodeFunction(null, "registerChain") { ReturnType = BytecodeType.Long };
        function.ParameterTypes.Add(BytecodeType.Long);
        BytecodeBlock block = function.AddBlock("entry");
        BytecodeOperand value = BytecodeOperand.Parameter(0);
        for (int i = 0; i < 200; i++)
        {
            var instruction = new BytecodeInstruction
            {
                Op = i % 2 == 0 ? Op.Xor : Op.Shl,
                Type = BytecodeType.Long,
                Result = function.NextRegister(),
            };
            instruction.Operands.Add(value);
            instruction.Operands.Add(BytecodeOperand.Immediate(i % 2 == 0 ? 127 : 1));
            block.Instructions.Add(instruction);
            value = BytecodeOperand.Register(instruction.Result);
        }
        var ret = new BytecodeInstruction { Op = Op.Ret, Type = BytecodeType.Long };
        ret.Operands.Add(value);
        block.Instructions.Add(ret);
        block.Freeze();

        using ForgeFunction forge = ForgeCompiler.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException(reason);
        Assert.True(forge.FrameWordCount < 24, $"frame uses {forge.FrameWordCount} words for 200 temporaries");
        foreach (long input in new[] { 0L, 1L, -1L, long.MinValue, long.MaxValue })
        {
            long expected = input;
            for (int i = 0; i < 200; i++) expected = i % 2 == 0 ? expected ^ 127 : expected << 1;
            Assert.Equal(expected, forge.Run(input));
        }
    }

    [Fact]
    public void CrossBlockValuesAndAddressesKeepDedicatedWords()
    {
        var function = new BytecodeFunction(null, "liveAcrossBlocks");
        BytecodeBlock first = function.AddBlock("entry");
        BytecodeBlock next = function.AddBlock("next");
        var types = new Dictionary<int, BytecodeType>();
        int Add(BytecodeBlock block, Op op, BytecodeType type, params int[] inputs)
        {
            int register = function.NextRegister();
            var instruction = new BytecodeInstruction { Op = op, Type = type, Result = register };
            foreach (int input in inputs) instruction.Operands.Add(BytecodeOperand.Register(input));
            block.Instructions.Add(instruction);
            types.Add(register, type);
            return register;
        }

        int address = Add(first, Op.ArrayAddr, BytecodeType.Int);
        int reference = Add(first, Op.Load, BytecodeType.Pointer);
        int across = Add(first, Op.Add, BytecodeType.Int);
        int local = Add(first, Op.Add, BytecodeType.Int);
        int other = Add(first, Op.Add, BytecodeType.Int, local);
        int after = Add(next, Op.Add, BytecodeType.Int, across);
        int real = Add(next, Op.Load, new BytecodeType(BytecodeTypeKind.F32));
        (int[] words, int count, int floatsAt, int floats) = ForgeRegisters.Allocate(function, types);

        Assert.NotEqual(words[local], words[other]); // simultaneous input and result
        Assert.Equal(words[local], words[after]); // dead at the block boundary
        foreach (int pinned in new[] { address, reference, across })
        {
            Assert.Single(words, word => word == words[pinned]);
        }

        Assert.Equal((words[real], 1), (floatsAt, floats)); // a float shares no word with a whole number
        Assert.Equal(6, count);
    }
}
