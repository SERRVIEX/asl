namespace ASL.Tests.Unit;

using ASL.Semantics;

/// <summary>Binding the whole corpus: every body, against every declaration.</summary>
/// <remarks>
/// <para>
/// The declaration tests prove that every name in a signature resolves. This proves the harder half —
/// that every name <em>inside</em> a body does too, that every call picks an overload, and that every
/// expression has a type.
/// </para>
/// <para>
/// One compilation per example, each with the whole standard library beside it, because that is what
/// the runner does. The examples are not a program: two of them declare a <c>Node</c> in the same
/// module, which is a duplicate only if they are compiled together — and compiling them together
/// would be testing an arrangement nothing ever uses.
/// </para>
/// </remarks>
public class BindingTests
{
    private static string CorpusRoot => Path.Combine(AppContext.BaseDirectory, "corpus");

    private static IEnumerable<string> Library
        => Directory.GetFiles(Path.Combine(CorpusRoot, "lib"), "*.asl", SearchOption.AllDirectories);

    private static IEnumerable<string> Examples
        => Directory.GetFiles(CorpusRoot, "*.asl", SearchOption.TopDirectoryOnly);

    private static Compilation Bind(params string[] extra)
    {
        var compilation = new Compilation();
        foreach (string path in Library.Concat(extra))
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.Declare();
        compilation.BindBodies();
        return compilation;
    }

    private static string Failures(Compilation compilation)
    {
        var reported = compilation.Diagnostics.Items
            .Where(d => d.Severity >= Severity.Error)
            .ToList();

        return reported.Count == 0
            ? string.Empty
            : Environment.NewLine
                + string.Join(
                    Environment.NewLine,
                    reported.Take(20).Select(d => "  " + d.Format()));
    }

    [Fact]
    public void TheStandardLibraryBindsOnItsOwn()
    {
        Compilation compilation = Bind();

        Assert.True(compilation.Bodies.Count > 300, $"only {compilation.Bodies.Count} bodies bound");
        Assert.True(
            !compilation.Diagnostics.HasErrors,
            "the standard library does not bind:" + Failures(compilation));
    }

    [Fact]
    public void EveryExampleBindsAgainstTheLibrary()
    {
        var broken = new List<string>();

        foreach (string example in Examples.OrderBy(p => p, StringComparer.Ordinal))
        {
            Compilation compilation = Bind(example);
            if (compilation.Diagnostics.HasErrors)
            {
                broken.Add(Path.GetFileName(example) + ":" + Failures(compilation));
            }
        }

        Assert.True(
            broken.Count == 0,
            $"{broken.Count} example(s) do not bind:"
                + Environment.NewLine
                + string.Join(Environment.NewLine, broken));
    }
}
