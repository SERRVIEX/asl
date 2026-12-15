namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;

public class ForgeInstructionTests
{
    [Fact]
    public unsafe void TargetsHaveIndependentStorageAndSupportBothDirectionsSelfAndNull()
    {
        Assert.Equal(48, sizeof(ForgeInstruction));
        ForgeInstruction* code = stackalloc ForgeInstruction[5];
        long* table = stackalloc long[2];
        code[2] = new ForgeInstruction { A = 11, B = 22, C = 33, D = 44, Table = table };
        Assert.True(code[2].Taken == null && code[2].NotTaken == null);

        code[2].Taken = code + 4;
        code[2].NotTaken = code;
        Assert.True(code[2].Taken == code + 4);
        Assert.True(code[2].NotTaken == code);
        Assert.True(code[2].Table == table);
        Assert.Equal((11, 22, 33, 44), (code[2].A, code[2].B, code[2].C, code[2].D));

        code[2].Taken = code + 2;
        code[2].NotTaken = code + 2;
        Assert.True(code[2].Taken == code + 2 && code[2].NotTaken == code + 2);
        code[2].Taken = null;
        code[2].NotTaken = null;
        Assert.True(code[2].Taken == null && code[2].NotTaken == null);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void FinalizedCodePreservesLoopsInvokeContinuationsAndExceptionTargets(bool image)
    {
        const string source = """
            function divide(n: int): int
            {
                let answer = 0;
                for (let i = 0; i < 2; i++) answer += 20 / n;
                return answer;
            }
            function work(n: int): int
            {
                try
                {
                    const result = divide(n);
                    if (result > 0) return result;
                    return -result;
                }
                catch { return 777; }
            }
            """;
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
        Assert.Equal(20, script.Call<int>("work", 2));
        Assert.Equal(20, script.Call<int>("work", -2));
        Assert.Equal(777, script.Call<int>("work", 0));
    }
}
