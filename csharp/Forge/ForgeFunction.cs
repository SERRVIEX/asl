#nullable enable
using System;

namespace ASL.Forge;

using System.Runtime.InteropServices;

/// <summary>A function lowered for Forge, ready to be called from the host.</summary>
/// <remarks>
/// <para>
/// Made by <see cref="ForgeModule.Compile"/> (or <see cref="ForgeCompiler.Compile"/> for one that calls
/// nothing). Its code, and the code of everything it calls, is native memory its module owns; it runs
/// on the thread's native stack, its frame first and each callee's right after its caller's.
/// </para>
/// <para>
/// A frame is word 0 for the result, word 1 the exception it throws out (if any), word 2 the run's shared
/// context, word 3 the function (for the collector), word 4 the exception a catch in it caught, then the
/// parameters, the locals, the registers, the constants, and one word results
/// nobody reads go to.
/// </para>
/// </remarks>
public sealed unsafe class ForgeFunction : IDisposable
{
    private readonly ForgeModule _module;
    private readonly ForgeCallee* _callee;
    private readonly bool _numbersOnly;
    private readonly bool _takesNumbers;

    /// <summary>How many lowered instructions it has (its own, not its callees').</summary>
    public int InstructionCount { get; }

    /// <summary>Eight-byte words reserved for each invocation, including locals and GC roots.</summary>
    public int FrameWordCount { get; }

    /// <summary>The lowered instructions, one a line: handler, frame words, branch targets.</summary>
    public string Listing { get; init; } = string.Empty;

    /// <summary>The exception the last run ended with, uncaught: its class and message (null when it
    /// returned). A message starting <see cref="ForgeExceptions.Unsupported"/> is something Forge
    /// does not run yet, not the program's own failure.</summary>
    public (string Type, string Message)? Failure { get; private set; }

    /// <summary>Whether disposing it disposes its module (it was lowered on its own).</summary>
    internal bool OwnsModule { get; set; }

    internal ForgeFunction(ForgeModule module, ForgeCallee* callee, int instructions, bool numbersOnly, bool takesNumbers)
    {
        _takesNumbers = takesNumbers;
        _module = module;
        _callee = callee;
        _numbersOnly = numbersOnly;
        InstructionCount = instructions;
        FrameWordCount = callee->FrameWords;
    }

    /// <summary>Runs it.</summary>
    /// <param name="arguments">Its arguments: integers as they are, reals as their bits.</param>
    /// <returns>What it returned: an integer, or a real's bits.</returns>
    /// <exception cref="InvalidOperationException">It ended with an exception nothing caught.</exception>
    public long Run(params long[] arguments)
        => TryRun(arguments, out long result)
            ? result
            : throw new InvalidOperationException($"{Failure?.Type}: {Failure?.Message}");

    /// <summary>Runs it, unless it faults.</summary>
    /// <param name="arguments">Its arguments: integers as they are, reals as their bits.</param>
    /// <param name="result">What it returned: an integer, or a real's bits.</param>
    /// <returns>False when it ended with an exception nothing caught (<see cref="Failure"/>), or takes or
    /// returns something other than numbers.</returns>
    public bool TryRun(ReadOnlySpan<long> arguments, out long result)
    {
        result = 0;
        return _numbersOnly && _callee->FrameWords <= ForgeStack.Words && Run(arguments, out result);
    }

    /// <summary>Runs a function that returns a string, and reads the string out.</summary>
    /// <param name="arguments">Its arguments: integers as they are, reals as their bits.</param>
    /// <param name="text">What it returned (null for none).</param>
    /// <returns>False when it faulted.</returns>
    public bool TryRunToText(ReadOnlySpan<long> arguments, out string? text)
    {
        text = null;
        if (!_takesNumbers || _callee->FrameWords > ForgeStack.Words)
        {
            return false;
        }

        if (!Run(arguments, out long result))
        {
            return false;
        }

        var made = (ulong*)result;
        text = made == null ? null : ForgeStrings.Span(made).ToString();
        return true;
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        if (OwnsModule)
        {
            _module.Dispose();
        }
    }

    private bool Run(ReadOnlySpan<long> arguments, out long result)
    {
        ulong* thrown = ForgeCalls.Invoke(_callee, MemoryMarshal.Cast<long, ulong>(arguments), out ulong produced);
        result = (long)produced;
        if (thrown != null)
        {
            Failure = ForgeExceptions.Describe(thrown);
            return false;
        }

        Failure = null;
        return true;
    }
}
