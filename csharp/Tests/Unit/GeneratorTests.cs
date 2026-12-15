namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Semantics;

/// <summary>Generating bytecode for the whole corpus.</summary>
/// <remarks>
/// It cannot check what the code <em>means</em> — that needs the runtime — but it checks the two
/// things a generator can be wrong about on its own: that every block ends in exactly one terminator,
/// and that no instruction reads a register nothing defined. Both are what a verifier would catch,
/// and both are far cheaper to find here than as a crash in the interpreter.
/// </remarks>
public class GeneratorTests
{
    private static BytecodeModule Generate(out Compilation compilation)
    {
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        compilation = new Compilation();

        foreach (string path in Directory.GetFiles(
            Path.Combine(corpus, "lib"), "*.asl", SearchOption.AllDirectories))
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.Declare();
        compilation.BindBodies();

        var module = new BytecodeModule("System");
        new BytecodeGenerator(compilation, module).GenerateAll();
        return module;
    }

    [Fact]
    public void ASmallMethodReadsAsExpected()
    {
        var compilation = new Compilation();
        compilation.AddSource("m.asl", """
            module M
            {
                public class Counter
                {
                    private m_count: int = 0;

                    public function bump(by: int): int
                    {
                        for (let i = 0; i < by; i = i + 1) { self.m_count = self.m_count + 1; }
                        return self.m_count;
                    }
                }
            }
            """);

        compilation.Declare();
        compilation.BindBodies();

        var module = new BytecodeModule("M");
        new BytecodeGenerator(compilation, module).GenerateAll();

        string text = BytecodePrinter.Print(module);
        Assert.False(compilation.Diagnostics.HasErrors, text);
        Assert.Contains("func M.Counter.bump(ptr Counter self, i32 by) -> i32", text, StringComparison.Ordinal);
        // Fused: the comparison and the branch that read it are one instruction by the time anything
        // runs, which is what the optimiser is for.
        Assert.Contains("br.lt", text, StringComparison.Ordinal);
        Assert.DoesNotContain("cmp.lt", text, StringComparison.Ordinal);
        Assert.Contains("field.load", text, StringComparison.Ordinal);
        Assert.Contains("field.store", text, StringComparison.Ordinal);
        Assert.Contains("ret", text, StringComparison.Ordinal);
    }

    [Fact]
    public void TheStandardLibraryGenerates()
    {
        BytecodeModule module = Generate(out Compilation compilation);

        Assert.False(compilation.Diagnostics.HasErrors, "the library did not bind");
        Assert.True(module.Functions.Count > 300, $"only {module.Functions.Count} functions generated");
    }

    [Fact]
    public void EveryBlockEndsInExactlyOneTerminator()
    {
        BytecodeModule module = Generate(out _);
        var broken = new List<string>();

        foreach (BytecodeFunction function in module.Functions)
        {
            foreach (BytecodeBlock block in function.Blocks)
            {
                int terminators = block.Instructions.Count(i => Ops.IsTerminator(i.Op));
                bool endsWithOne = block.Instructions.Count > 0
                    && Ops.IsTerminator(block.Instructions[^1].Op);

                if (terminators != 1 || !endsWithOne)
                {
                    broken.Add($"{function.Name} {block.Name}: {terminators} terminator(s), "
                        + $"{block.Instructions.Count} instruction(s)");
                }
            }
        }

        Assert.True(
            broken.Count == 0,
            $"{broken.Count} malformed block(s):" + Environment.NewLine
                + string.Join(Environment.NewLine, broken.Take(20)));
    }

    [Fact]
    public void NoInstructionReadsARegisterNothingDefined()
    {
        BytecodeModule module = Generate(out _);
        var broken = new List<string>();

        foreach (BytecodeFunction function in module.Functions)
        {
            var defined = new HashSet<int>();
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction instruction in block.Instructions)
                {
                    if (instruction.HasResult && !instruction.ResultIsSlot)
                    {
                        defined.Add(instruction.Result);
                    }
                }
            }

            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction instruction in block.Instructions)
                {
                    foreach (BytecodeOperand operand in instruction.Operands)
                    {
                        if (operand.Kind == OperandKind.Register && !defined.Contains(operand.Index))
                        {
                            broken.Add($"{function.Name} {block.Name}: "
                                + $"{Ops.NameOf(instruction.Op)} reads %{operand.Index}");
                        }
                    }
                }
            }
        }

        Assert.True(
            broken.Count == 0,
            $"{broken.Count} undefined read(s):" + Environment.NewLine
                + string.Join(Environment.NewLine, broken.Take(20)));
    }
}
