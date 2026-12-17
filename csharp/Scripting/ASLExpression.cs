#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL;

using System.Text.RegularExpressions;
using ASL.Bytecode;
using ASL.Forge;
using ASL.Lexing;

/// <summary>One expression over named numbers, compiled once and evaluated as often as needed: what a
/// game asks of a condition, a curve, a blend weight.</summary>
/// <remarks>
/// <para>
/// <code>
/// using var hot = ASLExpression.Compile("clamp((temp - 0.3) * 2, 0, 1) &gt; 0.5 and y &gt; 40", "temp", "y");
/// bool isHot = hot.IsTrue(0.9, 50);
/// double weight = ASLExpression.Compile("smoothstep(0, 1, t)", "t").Evaluate(0.25);
/// </code>
/// </para>
/// <para>
/// The expression is ASL — every operator, <c>?:</c>, <c>Math</c> — with the short forms an expression
/// language has: <c>clamp</c>, <c>lerp</c>, <c>smoothstep</c>, <c>sin</c>, <c>cos</c>, <c>tan</c>,
/// <c>abs</c>, <c>min</c>, <c>max</c>, <c>floor</c>, <c>ceil</c>, <c>round</c>, <c>sqrt</c>, <c>pow</c>,
/// <c>exp</c>, <c>log</c>, <c>sign</c>, <c>atan2</c>, <c>rad</c>, <c>deg</c>, and <c>and</c>, <c>or</c>,
/// <c>not</c> beside <c>&amp;&amp;</c>, <c>||</c>, <c>!</c>. Every variable and every number is a
/// <c>double</c> (<c>10 / 4</c> is 2.5); a condition answers 1 or 0.
/// </para>
/// <para>
/// Each short form is a one-line function the compiler copies into the expression, and the math under
/// them runs as single native instructions, so an evaluation is the expression's own arithmetic: no
/// call to the host, nothing allocated, the numbers written straight into the frame it runs in.
/// </para>
/// </remarks>
public sealed unsafe partial class ASLExpression : IDisposable
{
    // The short forms, each the exact thing it says (GLSL's smoothstep: edges, then the value)
    private const string Prelude = """
        import { Math } from System;
        function clamp(x: double, low: double, high: double): double { return Math.clamp(x, low, high); }
        function lerp(a: double, b: double, t: double): double { return a + (b - a) * t; }
        function smoothstep(edge0: double, edge1: double, x: double): double { const t = Math.clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0); return t * t * (3.0 - 2.0 * t); }
        function sin(x: double): double { return Math.sin(x); }
        function cos(x: double): double { return Math.cos(x); }
        function tan(x: double): double { return Math.tan(x); }
        function abs(x: double): double { return Math.abs(x); }
        function min(a: double, b: double): double { return Math.min(a, b); }
        function max(a: double, b: double): double { return Math.max(a, b); }
        function floor(x: double): double { return Math.floor(x); }
        function ceil(x: double): double { return Math.ceil(x); }
        function round(x: double): double { return Math.round(x); }
        function sqrt(x: double): double { return Math.sqrt(x); }
        function pow(x: double, y: double): double { return Math.pow(x, y); }
        function exp(x: double): double { return Math.exp(x); }
        function log(x: double): double { return Math.log(x); }
        function sign(x: double): double { return (double)Math.sign(x); }
        function atan2(y: double, x: double): double { return Math.atan2(y, x); }
        function rad(degrees: double): double { return degrees * 0.017453292519943295; }
        function deg(radians: double): double { return radians * 57.29577951308232; }

        """;

    // The words an expression says that are not variables
    private static readonly HashSet<string> NotNames = new(StringComparer.Ordinal) { "and", "or", "not", "true", "false", "null" };

    private readonly ASLScript _script;
    private readonly ForgeCallee* _callee;
    private readonly bool _condition;
    private readonly int _count;
    private readonly bool[] _flags;

    /// <summary>The variables, in the order their values are passed.</summary>
    public IReadOnlyList<string> Variables { get; }

    /// <summary>Whether it is a condition (its value 1 or 0).</summary>
    public bool IsCondition => _condition;

    /// <summary>The script it was made into, for compiling it ahead of time.</summary>
    internal ASLScript Script => _script;

    private ASLExpression(ASLScript script, ForgeCallee* callee, bool condition, string[] variables, bool[] flags)
    {
        _script = script;
        _callee = callee;
        _condition = condition;
        _count = variables.Length;
        _flags = flags;
        Variables = variables;
    }

    /// <summary>Compiles an expression over named variables.</summary>
    /// <param name="expression">The expression.</param>
    /// <param name="variables">Its variables' names, in the order their values will be passed.</param>
    /// <returns>The expression, ready to evaluate.</returns>
    /// <exception cref="ASLCompileException">It is not a valid expression; its errors point into the expression as
    /// written (the file "expression").</exception>
    public static ASLExpression Compile(string expression, params string[] variables) => Compile(expression, variables, null);

    /// <summary>
    /// Compiles an expression over named variables, some of them flags: a flag is a <c>bool</c> in the expression
    /// (<c>not on_ground</c>, <c>flying ? 2 : 1</c>), passed as a number like the rest (any value but 0 is true).
    /// </summary>
    /// <param name="expression">The expression.</param>
    /// <param name="variables">Its variables' names, in the order their values will be passed.</param>
    /// <param name="flags">Which of them are flags; null or empty for none.</param>
    /// <returns>The expression, ready to evaluate.</returns>
    /// <exception cref="ASLCompileException">It is not a valid expression; its errors point into the expression as
    /// written (the file "expression").</exception>
    public static ASLExpression Compile(string expression, IReadOnlyList<string> variables, IReadOnlyCollection<string>? flags)
    {
        ArgumentNullException.ThrowIfNull(expression);
        ArgumentNullException.ThrowIfNull(variables);
        string[] names = [.. variables];
        bool[] isFlag = names.Select(v => flags != null && flags.Contains(v)).ToArray();
        string body = Spelled(expression, out int[] origin);
        string parameters = string.Join(", ", names.Select((v, i) => v + (isFlag[i] ? ": bool" : ": double")));
        string numberHead = $"{Prelude}function Evaluate({parameters}): double {{ return ";
        string conditionHead = $"{Prelude}function Evaluate({parameters}): bool {{ return ";

        // As a number; failing that, as a condition. When both fail, the errors of the one that came closer: a
        // condition read as a number has one more (it is not a number)
        try
        {
            return Make($"{numberHead}{body}; }}\nreturn 0;", false, names, isFlag);
        }
        catch (ASLCompileException asNumber)
        {
            try
            {
                return Make($"{conditionHead}{body}; }}\nreturn 0;", true, names, isFlag);
            }
            catch (ASLCompileException asCondition)
            {
                throw asCondition.Errors.Count < asNumber.Errors.Count
                    ? Anchored(asCondition, expression, conditionHead.Length, origin)
                    : Anchored(asNumber, expression, numberHead.Length, origin);
            }
        }
    }

    /// <summary>
    /// The variables an expression reads, in the order it first reads them: every name that is not called (a short form,
    /// <c>Math.sin(…)</c>), not a member after a dot, and not one of <c>and</c>, <c>or</c>, <c>not</c>, <c>true</c>,
    /// <c>false</c>; <c>this.speed</c> reads <c>speed</c>. What a host passes to <see cref="Compile"/> when any name
    /// it is given is a variable (an animation's).
    /// </summary>
    /// <param name="expression">The expression.</param>
    /// <returns>Its variables, each once.</returns>
    public static IReadOnlyList<string> Names(string expression)
    {
        ArgumentNullException.ThrowIfNull(expression);
        var file = new SourceFile("expression", expression);
        List<Token> tokens = new Lexer(file, new DiagnosticBag()).Tokenize();
        var names = new List<string>();
        for (int i = 0; i < tokens.Count; i++)
        {
            if (tokens[i].Kind != TokenKind.Identifier)
            {
                continue;
            }

            string name = tokens[i].TextIn(file).ToString();
            TokenKind next = i + 1 < tokens.Count ? tokens[i + 1].Kind : TokenKind.EndOfFile;
            bool member = i > 0 && tokens[i - 1].Kind == TokenKind.Dot
                && !(i > 1 && tokens[i - 2].Kind == TokenKind.Identifier && tokens[i - 2].TextIn(file).SequenceEqual("this"));
            if (member || next is TokenKind.LeftParen or TokenKind.Dot || NotNames.Contains(name) || names.Contains(name))
            {
                continue;
            }

            names.Add(name);
        }

        return names;
    }

    /// <summary>The value, with no variables.</summary>
    public double Evaluate() => Run([]);

    /// <summary>The value for one variable.</summary>
    public double Evaluate(double a)
    {
        ReadOnlySpan<ulong> words = [Word(0, a)];
        return Run(words);
    }

    /// <summary>The value for two variables.</summary>
    public double Evaluate(double a, double b)
    {
        ReadOnlySpan<ulong> words = [Word(0, a), Word(1, b)];
        return Run(words);
    }

    /// <summary>The value for three variables.</summary>
    public double Evaluate(double a, double b, double c)
    {
        ReadOnlySpan<ulong> words = [Word(0, a), Word(1, b), Word(2, c)];
        return Run(words);
    }

    /// <summary>The value for four variables.</summary>
    public double Evaluate(double a, double b, double c, double d)
    {
        ReadOnlySpan<ulong> words = [Word(0, a), Word(1, b), Word(2, c), Word(3, d)];
        return Run(words);
    }

    /// <summary>The value for any number of variables, in <see cref="Variables"/>' order.</summary>
    public double Evaluate(ReadOnlySpan<double> values)
    {
        Span<ulong> words = values.Length <= 16 ? stackalloc ulong[values.Length] : new ulong[values.Length];
        for (int i = 0; i < values.Length; i++)
        {
            words[i] = Word(i, values[i]);
        }

        return Run(words);
    }

    /// <summary>Whether it holds for one variable (any value but 0).</summary>
    public bool IsTrue(double a) => Evaluate(a) != 0;

    /// <summary>Whether it holds for two variables.</summary>
    public bool IsTrue(double a, double b) => Evaluate(a, b) != 0;

    /// <summary>Whether it holds for three variables.</summary>
    public bool IsTrue(double a, double b, double c) => Evaluate(a, b, c) != 0;

    /// <inheritdoc/>
    public void Dispose() => _script.Dispose();

    private static ASLExpression Make(string source, bool condition, string[] variables, bool[] flags)
    {
        // No time limit of its own: an expression has no loop to run away in
        ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = "expression.asl", TimeLimit = TimeSpan.Zero });
        var forge = (ForgeScript)script;
        BytecodeFunction function = forge.FindFunction("Evaluate", variables.Length)
            ?? throw new InvalidOperationException("the expression's function was not made");
        ForgeCallee* callee = forge.Lowered.Prepare(function, out string? reason);
        if (callee == null)
        {
            script.Dispose();
            throw new NotSupportedException($"Forge cannot run the expression: {reason}");
        }

        return new ASLExpression(script, callee, condition, variables, flags);
    }

    // The words expression languages have: `and`, `or`, `not`, and `this.` before a variable; and every number is a real, as in any
    // expression language (`10 / 4` is 2.5, not 2). `origin` says where in the expression each character of the
    // result came from (one more for its end), so errors can point at what was written.
    private static string Spelled(string expression, out int[] origin)
    {
        var text = new System.Text.StringBuilder(expression.Length + 16);
        var from = new List<int>(expression.Length + 16);
        int at = 0;
        foreach (Match match in Spelling().Matches(expression))
        {
            for (; at < match.Index; at++)
            {
                text.Append(expression[at]);
                from.Add(at);
            }

            if (match.Groups["whole"].Success)
            {
                for (int i = 0; i < match.Length; i++)
                {
                    text.Append(expression[match.Index + i]);
                    from.Add(match.Index + i);
                }

                text.Append(".0");
                from.Add(match.Index + match.Length - 1);
                from.Add(match.Index + match.Length - 1);
            }
            else if (match.Groups["word"].Success)
            {
                string with = match.Value switch { "and" => "&&", "or" => "||", _ => "!" };
                foreach (char c in with)
                {
                    text.Append(c);
                    from.Add(match.Index);
                }
            }

            at = match.Index + match.Length;
        }

        for (; at < expression.Length; at++)
        {
            text.Append(expression[at]);
            from.Add(at);
        }

        from.Add(expression.Length);
        origin = [.. from];
        return text.ToString();
    }

    // The errors that fall in the expression, pointing at the expression as written rather than at the function made of it
    private static ASLCompileException Anchored(ASLCompileException failed, string expression, int start, int[] origin)
    {
        var written = new SourceFile("expression", expression);
        int length = origin.Length - 1;
        var errors = new List<Diagnostic>(failed.Errors.Count);
        foreach (Diagnostic error in failed.Errors)
        {
            int begin = error.Span.Start - start;
            if (begin < 0 || begin > length)
            {
                errors.Add(error);
                continue;
            }

            int end = Math.Clamp(error.Span.End - start, begin, length);
            errors.Add(error with { Span = new Span(origin[begin], Math.Max(origin[begin], origin[end])), File = written, Notes = [] });
        }

        return new ASLCompileException(errors);
    }

    [GeneratedRegex(@"\b(?<word>and|or|not)\b|this\.|(?<![\w.])(?<whole>\d+)(?![\w.])")]
    private static partial Regex Spelling();

    private static ulong Bits(double value) => (ulong)BitConverter.DoubleToInt64Bits(value);

    // A value as its parameter takes it: a flag 1 or 0, a number its bits (a value past the variables is left to Run to refuse)
    private ulong Word(int index, double value) => index < _flags.Length && _flags[index] ? (value != 0 ? 1UL : 0UL) : Bits(value);

    private double Run(ReadOnlySpan<ulong> words)
    {
        if (words.Length != _count)
        {
            throw new ArgumentException($"the expression takes {Variables.Count} value{(Variables.Count == 1 ? "" : "s")}, not {words.Length}");
        }

        ulong* thrown = ForgeCalls.Invoke(_callee, words, out ulong result);
        if (thrown != null)
        {
            throw ASLException.Of(thrown, owner: _callee->Owner);
        }

        return _condition ? (result != 0 ? 1.0 : 0.0) : BitConverter.UInt64BitsToDouble(result);
    }
}
