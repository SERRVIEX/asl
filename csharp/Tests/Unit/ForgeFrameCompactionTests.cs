namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Image;

[Collection("Limits")]
public class ForgeFrameCompactionTests
{
    [Fact]
    public void DeletedRegisterNumbersDoNotReserveFrameWords()
    {
        var function = new BytecodeFunction(null, "holes") { ReturnType = BytecodeType.Long };
        function.ParameterTypes.Add(BytecodeType.Long);
        BytecodeBlock block = function.AddBlock("entry");
        for (int i = 0; i < 1000; i++) function.NextRegister();
        int result = function.NextRegister();
        Add(block, new BytecodeInstruction { Op = Op.Xor, Type = BytecodeType.Long, Result = result },
            BytecodeOperand.Parameter(0), BytecodeOperand.Immediate(17));
        Add(block, new BytecodeInstruction { Op = Op.Ret, Type = BytecodeType.Long }, BytecodeOperand.Register(result));
        using ForgeFunction forge = Compile(function);
        Assert.True(forge.FrameWordCount < 16, $"deleted register IDs reserved {forge.FrameWordCount} words");
        Assert.Equal(37L ^ 17L, forge.Run(37));
    }

    [Fact]
    public void AnUnusedNumericSlotInTheMiddleDoesNotShiftLiveValuesOrRoots()
    {
        using ForgeFunction dense = Compile(WithGap(0));
        using ForgeFunction sparse = Compile(WithGap(1));
        using ForgeFunction multiword = Compile(WithGap(2));
        Assert.Equal(dense.FrameWordCount, sparse.FrameWordCount);
        Assert.Equal(dense.FrameWordCount + 2, multiword.FrameWordCount);
        foreach (ForgeFunction forge in new[] { dense, sparse, multiword }) Assert.Equal(46, forge.Run(35));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ReferenceStructAndRefOutLocalsRemainLiveAcrossCallsCollectionsAndUnwind(bool image)
    {
        const string source = """
            struct Leaf { public number: int; public text: string; }
            function churn(): void
            {
                for (let i = 0; i < 40; i++) { const values = new int[100]; values[0] = i; }
            }
            function change(ref number: int, out text: string, ref leaf: Leaf): void
            {
                churn();
                number += 5;
                text = "out " + number;
                leaf.number += 7;
                leaf.text += "!";
            }
            function work(n: int): string
            {
                const first = "kept " + n;
                const unused = n + 1;
                let number = n;
                let text = "before";
                let leaf = new Leaf();
                leaf.number = 3;
                leaf.text = first;
                change(ref number, out text, ref leaf);
                try
                {
                    const missing: int[] = null;
                    number += missing.length;
                }
                catch { number += 2; }
                churn();
                return $"{first}|{number}|{text}|{leaf.number}|{leaf.text}";
            }
            """;
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
        Sweeper.ForcedThreshold = 512;
        try { Assert.Equal("kept 4|11|out 9|10|kept 4!", script.Call<string>("work", 4)); }
        finally { Sweeper.ForcedThreshold = null; }
    }

    private static BytecodeFunction WithGap(int gap)
    {
        var function = new BytecodeFunction(null, "slotGap") { ReturnType = BytecodeType.Long };
        function.ParameterTypes.Add(BytecodeType.Long);
        BytecodeBlock block = function.AddBlock("entry");
        int first = function.NextRegister();
        Add(block, new BytecodeInstruction { Op = Op.Alloca, Type = BytecodeType.Long, Result = first, IntConstant = 1 });
        if (gap > 0)
            Add(block, new BytecodeInstruction { Op = Op.Alloca, Type = BytecodeType.Long, Result = function.NextRegister(), IntConstant = gap });
        Add(block, new BytecodeInstruction { Op = Op.Alloca, Type = BytecodeType.Pointer, Result = function.NextRegister(), IntConstant = 1 });
        Add(block, new BytecodeInstruction { Op = Op.Alloca, Type = BytecodeType.Long, Result = function.NextRegister(), IntConstant = 1 });
        int textSlot = 1 + gap, numberSlot = 2 + gap;
        Add(block, new BytecodeInstruction { Op = Op.Store, Type = BytecodeType.Long }, BytecodeOperand.Parameter(0), BytecodeOperand.Register(first));
        Add(block, new BytecodeInstruction { Op = Op.ConstString, Type = BytecodeType.Pointer, ResultIsSlot = true, Result = textSlot, TextConstant = "text" });
        Add(block, new BytecodeInstruction { Op = Op.Add, Type = BytecodeType.Long, ResultIsSlot = true, Result = numberSlot },
            BytecodeOperand.Slot(0, 8), BytecodeOperand.Immediate(7));
        int length = function.NextRegister(), answer = function.NextRegister();
        Add(block, new BytecodeInstruction { Op = Op.StringLen, Type = BytecodeType.Long, Result = length }, BytecodeOperand.Slot(textSlot, 8));
        Add(block, new BytecodeInstruction { Op = Op.Add, Type = BytecodeType.Long, Result = answer },
            BytecodeOperand.Slot(numberSlot, 8), BytecodeOperand.Register(length));
        Add(block, new BytecodeInstruction { Op = Op.Ret, Type = BytecodeType.Long }, BytecodeOperand.Register(answer));
        return function;
    }

    private static void Add(BytecodeBlock block, BytecodeInstruction instruction, params BytecodeOperand[] operands)
    {
        instruction.Operands.AddRange(operands);
        block.Instructions.Add(instruction);
    }

    private static ForgeFunction Compile(BytecodeFunction function)
    {
        foreach (BytecodeBlock block in function.Blocks) block.Freeze();
        return ForgeCompiler.Compile(function, out string? reason) ?? throw new Xunit.Sdk.XunitException(reason);
    }
}
