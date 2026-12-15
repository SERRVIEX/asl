#nullable enable
namespace ASL.Forge;

using System.Runtime.InteropServices;

/// <summary>One lowered instruction: the code that runs it, where it goes next, and its operands.</summary>
/// <remarks>
/// <para>
/// Laid out in native memory, one after another in the order the blocks run, so the instruction that
/// follows is the next one in memory and a jump is a pointer. The handler is a function pointer: the
/// loop calls it, and it answers with the instruction to run next — the one after it, a branch target,
/// or null to stop. Nothing is decoded while running: the operands are already where they are read
/// from, frame offsets of eight-byte words.
/// </para>
/// <para>
/// Every operand is a frame word: parameters, locals, registers and the function's constants alike, so
/// a handler never asks what kind of operand it has. Constants are copied into the frame once, when a
/// call starts, which is what lets one handler serve a register, a local and a literal.
/// </para>
/// </remarks>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct ForgeInstruction
{
    /// <summary>What runs it; answers with the next instruction, or null at a return.</summary>
    public delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> Handler;

    /// <summary>Where a branch goes when taken (or the only target of an unconditional one).</summary>
    public ForgeInstruction* Taken;

    /// <summary>Where a conditional branch goes when not taken.</summary>
    public ForgeInstruction* NotTaken;

    /// <summary>The destination word (or the tested one, for a branch on a flag).</summary>
    public int A;

    /// <summary>The first source word.</summary>
    public int B;

    /// <summary>The second source word.</summary>
    public int C;

    /// <summary>The third source word, for a fused pair of operations.</summary>
    public int D;

    /// <summary>A switch's table (native memory, freed with the function), or null.</summary>
    public long* Table;
}
