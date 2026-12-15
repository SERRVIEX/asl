#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

using ASL.Forge;

/// <summary>An exception a script threw and did not catch, arriving in the host.</summary>
public class ASLException : Exception
{
    /// <summary>The exception's class, qualified.</summary>
    public string ScriptType { get; }

    /// <summary>Its number, as compile errors have theirs: the 800s, one per fault the runtime raises
    /// (ASL801 a null, ASL802 an index out of range…), ASL800 for any other exception a script threw,
    /// ASL810–812 for a script stopped by a limit.</summary>
    public string Code => ScriptType switch
    {
        "System.NullReferenceException" => "ASL801",
        "System.OutOfRangeException" or "System.Collections.IndexOutOfRange" => "ASL802",
        "System.InvalidCastException" => "ASL803",
        "System.DivideByZeroException" => "ASL804",
        "System.StackOverflowException" => "ASL805",
        "System.NotImplementedException" => "ASL806",
        "System.InvalidOperationException" or "System.Collections.KeyNotFound" => "ASL807",
        "System.ArgumentException" => "ASL808",
        "System.TimeoutException" => "ASL810",
        "System.OutOfMemoryException" => "ASL811",
        "System.OperationCanceledException" => "ASL812",
        _ => "ASL800",
    };

    /// <summary>The exception's message.</summary>
    public string ScriptMessage { get; }

    /// <summary>The exception object, to read more from (<c>Get("_message")</c>), when there is one.</summary>
    public ASLInstance? Thrown { get; }

    /// <summary>An exception of the script's.</summary>
    /// <param name="scriptType">Its class, qualified (<c>System.InvalidOperationException</c>).</param>
    /// <param name="scriptMessage">Its message.</param>
    /// <param name="thrown">The exception object itself, when there is one.</param>
    public ASLException(string scriptType, string scriptMessage, ASLInstance? thrown = null)
        : base($"{scriptType}: {scriptMessage}")
    {
        ScriptType = scriptType;
        ScriptMessage = scriptMessage;
        Thrown = thrown;
    }

    /// <summary>What Forge threw.</summary>
    internal static unsafe ASLException Of(ulong* thrown, ForgeScript? script = null, int owner = 0)
    {
        (string type, string message) = ForgeExceptions.Describe(thrown);
        return new ASLException(type, message, new ForgeInstance(thrown, script, owner));
    }
}

/// <summary>Which limit stopped a script.</summary>
public enum ASLLimit
{
    /// <summary>It ran longer than its time limit allows (<see cref="ASLOptions.TimeLimit"/>).</summary>
    Time,

    /// <summary>It held more memory than its limit (<see cref="ASLOptions.MemoryLimit"/>), or every script
    /// together more than the runtime's (<see cref="ASLRuntime.MemoryLimit"/>).</summary>
    Memory,

    /// <summary>The host asked it to stop (<see cref="ASLScript.Cancel"/>).</summary>
    Cancelled,
}

/// <summary>A script stopped by a limit: too long, too much memory, or cancelled by the host.</summary>
/// <remarks>
/// Not something the script can catch: a script that loops forever, or keeps everything it ever made,
/// would otherwise catch its own stop and carry on. It goes straight to the host, through every frame,
/// with no <c>catch</c> or <c>finally</c> of the script's on the way; the script stays usable for the
/// next call.
/// </remarks>
public sealed class ASLLimitException : ASLException
{
    /// <summary>Which limit stopped it.</summary>
    public ASLLimit Limit { get; }

    /// <summary>A script stopped by a limit.</summary>
    /// <param name="limit">Which limit.</param>
    /// <param name="message">What happened.</param>
    public ASLLimitException(ASLLimit limit, string message)
        : base(limit switch
        {
            ASLLimit.Time => "System.TimeoutException",
            ASLLimit.Memory => "System.OutOfMemoryException",
            _ => "System.OperationCanceledException",
        }, message)
        => Limit = limit;
}

/// <summary>A script that does not compile.</summary>
public sealed class ASLCompileException : Exception
{
    /// <summary>Every error, where it is and what is wrong.</summary>
    public IReadOnlyList<Diagnostic> Errors { get; }

    /// <summary>The errors.</summary>
    /// <param name="errors">What the compiler reported.</param>
    public ASLCompileException(IReadOnlyList<Diagnostic> errors)
        : base("the script does not compile:" + Environment.NewLine
            + string.Join(Environment.NewLine, errors.Take(10).Select(d => "  " + d.Format())))
    {
        Errors = errors;
    }
}
