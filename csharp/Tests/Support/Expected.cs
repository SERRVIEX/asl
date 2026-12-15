namespace ASL.Tests.Support;

using System.Globalization;
using ASL.Bytecode;
using ASL.Forge;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>A function's recorded answers: what each call returned, or which exception it ended with.</summary>
/// <remarks>
/// <para>
/// The answers a test compares Forge with, kept in <c>golden/recorded/forge-answers.txt</c>, one line per call:
/// <c>name/size(arguments)#n = bits</c> or <c>name/size(arguments)#n !Class: message</c>, n counting
/// the same call made again in one test. They were the
/// interpreter's answers, the interpreter and Forge having agreed on every one of them when it was
/// retired; a change that alters any answer fails the test that makes that call.
/// </para>
/// <para>
/// <c>ASL_RECORD=1</c> records a call that has no answer yet (from Forge) instead of failing.
/// </para>
/// </remarks>
internal sealed class Expected
{
    private static readonly string File = Path.Combine(AppContext.BaseDirectory, "golden", "recorded", "forge-answers.txt");
    private static readonly Dictionary<string, string> Answers = Load();
    // Instruction counts describe an optimizer version, not a program's answer. Preserve the original
    // recorded oracle when optimization changes that count; only reuse an unambiguous historical answer.
    private static readonly Dictionary<string, string> StableAnswers = Answers
        .GroupBy(pair => WithoutSize(pair.Key), StringComparer.Ordinal)
        .Where(group => group.Select(pair => pair.Value).Distinct(StringComparer.Ordinal).Count() == 1)
        .ToDictionary(group => group.Key, group => group.First().Value, StringComparer.Ordinal);
    private static readonly bool Recording = Environment.GetEnvironmentVariable("ASL_RECORD") == "1";
    private readonly BytecodeModule _module;
    private readonly Compilation _compilation;
    private readonly Dictionary<string, int> _calls = [];
    private ForgeModule? _forge;

    public Expected(BytecodeModule module, Compilation compilation)
    {
        _module = module;
        _compilation = compilation;
    }

    /// <summary>How the last call ended, when it ended with an exception.</summary>
    public (string Type, string Message)? Failure { get; private set; }

    public void InitializeStatics()
    {
    }

    /// <summary>The recorded answer to calling a function with these arguments.</summary>
    public Value Execute(BytecodeFunction function, params Value[] arguments)
    {
        string key = function.Name + "/" + function.Blocks.Sum(b => b.Instructions.Count)
            + "(" + string.Join(",", arguments.Select(a => a.Bits.ToString(CultureInfo.InvariantCulture))) + ")";

        // The same call again is a call of its own: a function that changes a static answers differently
        int repeat = _calls.GetValueOrDefault(key);
        _calls[key] = repeat + 1;
        key += "#" + repeat.ToString(CultureInfo.InvariantCulture);
        if (!Answers.TryGetValue(key, out string? answer) && !StableAnswers.TryGetValue(WithoutSize(key), out answer))
        {
            Assert.True(Recording, $"no recorded answer for {key} (ASL_RECORD=1 records it)");
            answer = Record(key, function, arguments);
        }

        if (answer.StartsWith('!'))
        {
            int colon = answer.IndexOf(": ", StringComparison.Ordinal);
            Failure = (answer[1..colon], answer[(colon + 2)..]);
            return default;
        }

        Failure = null;
        return Value.Int(long.Parse(answer, CultureInfo.InvariantCulture));
    }

    private static string WithoutSize(string key)
    {
        int arguments = key.IndexOf('(');
        int slash = arguments < 0 ? -1 : key.LastIndexOf('/', arguments);
        return slash >= 0 && int.TryParse(key.AsSpan(slash + 1, arguments - slash - 1), out _)
            ? key.Remove(slash, arguments - slash) : key;
    }

    private string Record(string key, BytecodeFunction function, Value[] arguments)
    {
        if (_forge is null)
        {
            _forge = new ForgeModule(_module);
            _forge.InitializeStatics(_compilation);
        }

        ForgeFunction lowered = _forge.Compile(function, out string? reason)
            ?? throw new InvalidOperationException($"{function.Name} not lowered: {reason}");
        string answer = lowered.TryRun([.. arguments.Select(a => a.Bits)], out long result)
            ? result.ToString(CultureInfo.InvariantCulture)
            : $"!{lowered.Failure?.Type}: {lowered.Failure?.Message}";
        lock (Answers)
        {
            Answers[key] = answer;
            string source = Path.Combine(Repository(), "Tests", "golden", "recorded", "forge-answers.txt");
            System.IO.File.AppendAllText(source, key + (answer.StartsWith('!') ? " " : " = ") + answer + "\n");
        }

        return answer;
    }

    private static Dictionary<string, string> Load()
    {
        var answers = new Dictionary<string, string>(StringComparer.Ordinal);
        if (System.IO.File.Exists(File))
        {
            foreach (string line in System.IO.File.ReadAllLines(File))
            {
                int bang = line.IndexOf(" !", StringComparison.Ordinal);
                int equals = line.IndexOf(" = ", StringComparison.Ordinal);
                if (equals > 0 && (bang < 0 || equals < bang))
                {
                    answers[line[..equals]] = line[(equals + 3)..];
                }
                else if (bang > 0)
                {
                    answers[line[..bang]] = line[(bang + 1)..];
                }
            }
        }

        return answers;
    }

    private static string Repository()
    {
        string at = AppContext.BaseDirectory;
        while (at.Length > 1 && !System.IO.Directory.Exists(Path.Combine(at, "Tests", "golden", "recorded")))
        {
            at = Path.GetDirectoryName(at.TrimEnd(Path.DirectorySeparatorChar)) ?? "/";
        }

        return at;
    }
}
