namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Runtime;

/// <summary>Running what the generator produced, on Forge.</summary>
/// <remarks>
/// Source in, an answer out. Nothing here inspects the bytecode: a test that asserted on instructions
/// would pass while the program computed the wrong thing, which is the one failure the whole pipeline
/// exists to prevent.
/// </remarks>
public class RuntimeTests
{
    private static Value Run(string source, string entry, params Value[] arguments)
        => Run([("m.asl", source)], entry, arguments);

    private static Value Run(
        IEnumerable<(string Name, string Text)> files, string entry, params Value[] arguments)
    {
        RuntimeLayout.Clear();
        Layout.Clear();

        // Compiled on its own, without the standard library, and run on Forge
        List<(string Name, string Text)> sources = [.. files];
        using ASLScript script = ASLScript.Forge(sources[0].Text, new ASLOptions
        {
            StandardLibrary = false,
            FileName = sources[0].Name,
            Sources = [.. sources.Skip(1).Select(f => new SourceFile(f.Name, f.Text))],
        });

        object? result = script.Call(entry, [.. arguments.Cast<object?>()]);
        return result switch
        {
            null => default,
            bool flag => Value.Bool(flag),
            double real => Value.Real2(real),
            float real => Value.Real2(real),
            string text => Value.Ref(new ScriptString(text)),
            char letter => Value.Int(letter),
            IConvertible number => Value.Int(Convert.ToInt64(number, System.Globalization.CultureInfo.InvariantCulture)),
            _ => default,
        };
    }

    private static string Module(string body) => $$"""
        module M
        {
            public static class Program
            {
        {{body}}
            }
        }
        """;

    [Fact]
    public void AGenericIsOneFunctionPerSetOfArguments()
    {
        // The point of monomorphisation: the int body stores an int and the string body stores a
        // string, so neither has to work for the other without knowing which it is.
        var source = """
            module M
            {
                public class Box<T>
                {
                    private m_value: T;
                    public function set(value: T) { self.m_value = value; }
                    public function get(): T { return self.m_value; }
                }

                public static class Program
                {
                    public static function ask(): int
                    {
                        const numbers = new Box<int>();
                        numbers.set(41);

                        const words = new Box<string>();
                        words.set("x");

                        return numbers.get() + 1;
                    }
                }
            }
            """;

        Assert.Equal(42, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AGenericMethodTakesItsArgumentsFromTheCall()
    {
        var source = """
            module M
            {
                public static class Program
                {
                    public static function echo<T>(value: T): T { return value; }

                    public static function ask(): int { return Program.echo<int>(9); }
                }
            }
            """;

        Assert.Equal(9, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AVirtualOnAGenericDispatchesToTheRightInstantiation()
    {
        var source = """
            module M
            {
                public class Base<T>
                {
                    public virtual function size(): int { return 1; }
                }

                public class Wide<T> extends Base<T>
                {
                    public override function size(): int { return 7; }
                }

                public static class Program
                {
                    public static function ask(): int
                    {
                        const b: Base<int> = new Wide<int>();
                        return b.size();
                    }
                }
            }
            """;

        Assert.Equal(7, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AStaticOfAGenericIsOnePerClosedType()
    {
        // `Counter<int>` and `Counter<string>` are two types and count two things. Sharing one slot
        // makes every Counter the same counter.
        var source = """
            module M
            {
                public class Counter<T>
                {
                    private static s_made: int;
                    public static function bump(): int { Counter<T>.s_made = Counter<T>.s_made + 1; return Counter<T>.s_made; }
                }

                public static class Program
                {
                    public static function ask(): int
                    {
                        Counter<int>.bump();
                        Counter<int>.bump();
                        return Counter<string>.bump();
                    }
                }
            }
            """;

        Assert.Equal(1, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AClosureRunsAndReadsWhatItCaptured()
    {
        var source = """
            module M
            {
                public type Step = (value: int) => int;

                public static class Program
                {
                    public static function ask(): int
                    {
                        const by = 5;
                        const add: Step = (v: int) => { return v + by; };
                        return add(37);
                    }
                }
            }
            """;

        Assert.Equal(42, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void ACaptureIsTakenByValueWhereItWasWritten()
    {
        // The copy happens where the closure is made, once. That is what makes the captured value
        // the one that was in scope at that point rather than whatever it became later — and it is
        // why the language refuses to let a captured local be assigned afterwards at all.
        var source = """
            module M
            {
                public type Step = () => int;

                public static class Program
                {
                    public static function ask(): int
                    {
                        let total = 0;
                        for (let i = 0; i < 3; i = i + 1)
                        {
                            const here = i;
                            const read: Step = () => { return here; };
                            total = total + read();
                        }

                        return total;
                    }
                }
            }
            """;

        Assert.Equal(3, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AClosureReachesTheEnclosingInstance()
    {
        var source = """
            module M
            {
                public type Read = () => int;

                public class Holder
                {
                    private m_value: int = 8;

                    public function ask(): int
                    {
                        const read: Read = () => { return self.m_value; };
                        return read();
                    }
                }

                public static class Program
                {
                    public static function ask(): int { return new Holder().ask(); }
                }
            }
            """;

        Assert.Equal(8, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AnIteratorYieldsAndResumes()
    {
        // The whole of a state machine: the body stops at each yield and comes back at the block
        // after it, with every local read from a field rather than from a frame that has gone.
        var source = """
            module M
            {
                public interface Iterator<T> { function next(): bool; function current(): T; }
                public interface Iterable<T> { function getIterator(): Iterator<T>; }

                public static class Program
                {
                    public static function squares(count: int): Iterable<int>
                    {
                        for (let i = 1; i <= count; i = i + 1) { yield return i * i; }
                    }

                    public static function ask(): int
                    {
                        let sum = 0;
                        foreach (const n in Program.squares(4)) { sum = sum + n; }
                        return sum;
                    }
                }
            }
            """;

        Assert.Equal(30, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void AnIteratorEndsWhenItBreaks()
    {
        var source = """
            module M
            {
                public interface Iterator<T> { function next(): bool; function current(): T; }
                public interface Iterable<T> { function getIterator(): Iterator<T>; }

                public static class Program
                {
                    public static function upto(limit: int): Iterable<int>
                    {
                        let i = 0;
                        while (true)
                        {
                            if (i >= limit) { yield break; }
                            yield return i;
                            i = i + 1;
                        }
                    }

                    public static function ask(): int
                    {
                        let count = 0;
                        foreach (const n in Program.upto(5)) { count = count + 1; }
                        return count;
                    }
                }
            }
            """;

        Assert.Equal(5, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void ArithmeticAndLocals()
    {
        Value result = Run(
            Module("""
                    public static function add(a: int, b: int): int
                    {
                        const sum = a + b;
                        return sum * 2;
                    }
                """),
            "M.Program.add",
            Value.Int(3),
            Value.Int(4));

        Assert.Equal(14, result.Bits);
    }

    [Fact]
    public void ALoopRunsToTheEnd()
    {
        Value result = Run(
            Module("""
                    public static function sum(n: int): int
                    {
                        let total = 0;
                        for (let i = 1; i <= n; i = i + 1) { total = total + i; }
                        return total;
                    }
                """),
            "M.Program.sum",
            Value.Int(100));

        Assert.Equal(5050, result.Bits);
    }

    [Fact]
    public void RecursionCostsScriptMemoryAndNotTheHostStack()
    {
        Value result = Run(
            Module("""
                    public static function fib(n: int): int
                    {
                        if (n < 2) { return n; }
                        return Program.fib(n - 1) + Program.fib(n - 2);
                    }
                """),
            "M.Program.fib",
            Value.Int(20));

        Assert.Equal(6765, result.Bits);
    }

    [Fact]
    public void AShortCircuitDoesNotEvaluateItsRightSide()
    {
        Value result = Run(
            Module("""
                    private static s_calls: int = 0;

                    private static function touch(): bool { Program.s_calls = Program.s_calls + 1; return true; }

                    public static function count(): int
                    {
                        const answered = false && Program.touch();
                        return Program.s_calls;
                    }
                """),
            "M.Program.count");

        Assert.Equal(0, result.Bits);
    }

    [Fact]
    public void StringsCompareByWhatTheyHold()
    {
        Value result = Run(
            Module("""
                    public static function same(): bool
                    {
                        const a = "ab";
                        const b = "a" + "b";
                        return a == b;
                    }
                """),
            "M.Program.same");

        Assert.Equal(1, result.Bits);
    }

    [Fact]
    public void AFieldNarrowsToItsDeclaredWidth()
    {
        // 300 does not fit in a byte, so the binder makes the narrowing explicit — and the runtime
        // then does what the cast said: a byte holds eight bits and 300 wraps to 44.
        var source = """
            module M
            {
                public class Holder { public small: byte; }

                public static class Program
                {
                    public static function wrapped(): int
                    {
                        const h = new Holder();
                        h.small = (byte)300;
                        return h.small;
                    }
                }
            }
            """;

        Assert.Equal(44, Run(source, "M.Program.wrapped").Bits);
    }

    [Fact]
    public void AnArrayIsWalkedByIndex()
    {
        Value result = Run(
            Module("""
                    public static function total(): int
                    {
                        const values = new int[] { 1, 2, 3, 4 };
                        let sum = 0;
                        foreach (const v in values) { sum = sum + v; }
                        return sum;
                    }
                """),
            "M.Program.total");

        Assert.Equal(10, result.Bits);
    }

    [Fact]
    public void AVirtualCallReachesTheOverride()
    {
        var source = """
            module M
            {
                public abstract class Shape
                {
                    public virtual function sides(): int { return 0; }
                }

                public class Square extends Shape
                {
                    public override function sides(): int { return 4; }
                }

                public static class Program
                {
                    public static function ask(): int
                    {
                        const s: Shape = new Square();
                        return s.sides();
                    }
                }
            }
            """;

        Assert.Equal(4, Run(source, "M.Program.ask").Bits);
    }

    [Fact]
    public void ADivisionByZeroIsCaught()
    {
        Value result = Run(
            Module("""
                    public static function guarded(n: int): int
                    {
                        try { return 10 / n; }
                        catch { return -1; }
                    }
                """),
            "M.Program.guarded",
            Value.Int(0));

        Assert.Equal(-1, result.Bits);
    }

    [Fact]
    public void AFieldInitialiserRuns()
    {
        var source = """
            module M
            {
                public class Counter { public start: int = 7; }

                public static class Program
                {
                    public static function ask(): int { const c = new Counter(); return c.start; }
                }
            }
            """;

        Assert.Equal(7, Run(source, "M.Program.ask").Bits);
    }

    /// <summary>Every file of the standard library, for a test that needs a real collection.</summary>
    private static IEnumerable<(string Name, string Text)> Library()
        => Directory
            .GetFiles(
                Path.Combine(AppContext.BaseDirectory, "corpus", "lib"),
                "*.asl",
                SearchOption.AllDirectories)
            .Select(path => (Path.GetFileName(path), File.ReadAllText(path)));

    [Fact]
    public void AListFromTheStandardLibraryHoldsAndReturnsInts()
    {
        // The one that needs everything at once: a generic class, a generic interface it implements,
        // an indexer, an iterator's contract, a growing array, and monomorphisation over all of it.
        var program = ("p.asl", """
            module P
            {
                import { List } from System.Collections.List;

                public static class Program
                {
                    public static function ask(): int
                    {
                        const values = new List<int>();
                        values.add(10);
                        values.add(20);
                        values.add(12);

                        let sum = 0;
                        foreach (const v in values) { sum = sum + v; }
                        return sum + values.count();
                    }
                }
            }
            """);

        Assert.Equal(45, Run([.. Library(), program], "P.Program.ask").Bits);
    }

    [Fact]
    public void MathReachesTheHost()
    {
        var program = ("p.asl", """
            module P
            {
                import { Math } from System.Math;

                public static class Program
                {
                    public static function ask(): int { return (int)Math.sqrt(144.0); }
                }
            }
            """);

        Assert.Equal(12, Run([.. Library(), program], "P.Program.ask").Bits);
    }

    [Fact]
    public void AnExampleFromTheCorpusRunsWhole()
    {
        // The end of the pipeline, on something nobody wrote for a test: one of the corpus examples,
        // compiled against the whole standard library and run to the string it returns.
        string path = Path.Combine(AppContext.BaseDirectory, "corpus", "collections.asl");
        var example = (Path.GetFileName(path), File.ReadAllText(path));

        Value result = Run([.. Library(), example], "Example.Program.run");
        var text = result.Object as ScriptString;

        Assert.NotNull(text);
        Assert.NotEmpty(text!.Text);
    }
}
