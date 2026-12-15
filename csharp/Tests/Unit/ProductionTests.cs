namespace ASL.Tests.Unit;

/// <summary>What a game shipping scripts relies on: numbered errors, threads, reloading, bad input.</summary>
/// <remarks>Every loop here is bounded and small: the biggest is 300 reloads of a small script.</remarks>
public class ProductionTests
{
    [Fact]
    public void EveryDiagnosticHasANumberInItsCategorysHundred()
    {
        var seen = new HashSet<string>();
        foreach (DiagInfo info in DiagTable.All)
        {
            Assert.Matches(@"^ASL\d{3}$", info.Number3);
            Assert.True(seen.Add(info.Number3), $"{info.Number3} used twice");
            int hundred = info.Number / 100;
            int expected = info.Category switch
            {
                DiagCategory.Build => 0,
                DiagCategory.Lex => 1,
                DiagCategory.Parse => 2,
                DiagCategory.Name => 3,
                DiagCategory.Type => 4,
                DiagCategory.Generic => 5,
                DiagCategory.Flow => 6,
                DiagCategory.Lint => 8,
                DiagCategory.Il => 7,
                _ => 9,
            };
            Assert.Equal(expected, hundred);
        }
    }

    [Theory]
    [InlineData("const score = 0;\nscroe = 5;\nreturn score;", "ASL3", "scroe = 5;")]
    [InlineData("const x: int = \"text\";\nreturn x;", "ASL4", "const x: int = \"text\";")]
    [InlineData("return 1 +;", "ASL2", "return 1 +;")]
    [InlineData("const s = \"open;\nreturn s;", "ASL1", "const s = \"open;")]
    public void ErrorsSayTheirNumberTheLineAndWhere(string source, string hundred, string line)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));
        string text = failed.Message;
        Assert.Contains("error " + hundred, text, StringComparison.Ordinal);
        Assert.Contains("| " + line, text, StringComparison.Ordinal);
        Assert.Contains("^", text, StringComparison.Ordinal);
        Assert.All(failed.Errors, e => Assert.Matches(@"^ASL\d{3}$", e.Number));
    }

    [Theory]
    [InlineData("const s: string = null; return s.length;", "ASL801")]
    [InlineData("const a = new int[3]; return a[7];", "ASL802")]
    [InlineData("const zero = 0; return 10 / zero;", "ASL804")]
    [InlineData("throw new InvalidOperationException(\"no\");", "ASL807")]
    [InlineData("throw new Exception(\"mine\");", "ASL800")]
    public void FaultsAtRunTimeHaveNumbersToo(string source, string code)
    {
        using ASLScript script = ASLScript.Forge(source);
        ASLException thrown = Assert.Throws<ASLException>(() => script.Run());
        Assert.Equal(code, thrown.Code);
    }

    [Fact]
    public void ScriptsOnSeveralThreadsGetTheirOwnAnswers()
    {
        const string Source = """
            import { List } from System.Collections;
            function work(seed: int): long
            {
                const values = new List<int>();
                for (let i = 0; i < 2000; i++) { values.add((i * 31 + seed) % 1000); }
                let total: long = 0;
                for (let i = 0; i < values.count(); i++) { total = total + values[i]; }
                return total;
            }
            return 0;
            """;
        static long Expected(int seed)
        {
            long total = 0;
            for (int i = 0; i < 2000; i++)
            {
                total += ((i * 31) + seed) % 1000;
            }

            return total;
        }

        var failures = new System.Collections.Concurrent.ConcurrentBag<string>();
        Parallel.For(0, 4, worker =>
        {
            using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = $"worker{worker}.asl" });
            Func<int, long> work = script.Function<int, long>("work");
            for (int round = 0; round < 25; round++)
            {
                int seed = (worker * 100) + round;
                long got = work(seed);
                if (got != Expected(seed))
                {
                    failures.Add($"worker {worker} round {round}: {got} != {Expected(seed)}");
                }
            }
        });

        Assert.Empty(failures);
    }

    [Theory]
    [InlineData("")]
    [InlineData("{")]
    [InlineData("}}}}")]
    [InlineData("class")]
    [InlineData("class A extends A { }")]
    [InlineData("class A extends B { }\nclass B extends A { }\nreturn 1;")]
    [InlineData("int f( { return 1; }")]
    [InlineData("return \"unterminated;")]
    [InlineData("/* never closed")]
    [InlineData("module M { public static class P { public static int F() { return F(); } } }")]
    [InlineData("const a = ((((((((((((((((((((1))))))))))))))))))));\nreturn a;")]
    [InlineData("import { Nothing } let Nowhere: from;\nreturn 1;")]
    [InlineData("for (;;) { }")]
    public void BadOrOddSourceNeverCrashesTheCompiler(string source)
    {
        // Either it compiles (and then runs within the time limit) or it is refused with errors
        try
        {
            using ASLScript script = ASLScript.Forge(source, new ASLOptions { TimeLimit = TimeSpan.FromMilliseconds(100) });
            try
            {
                script.Run();
            }
            catch (ASLException)
            {
                // a fault or a limit: both are answers
            }
            catch (InvalidOperationException)
            {
                // no entry point to run
            }
        }
        catch (ASLCompileException failed)
        {
            Assert.NotEmpty(failed.Errors);
        }
    }

    [Fact]
    public void RandomGarbageIsRefusedNotCrashedOn()
    {
        var random = new Random(1234);
        const string Alphabet = "abcxyz0123{}()[];=+-*/<>!&|\"'.,: \n\tclass int return if while for new";
        for (int round = 0; round < 200; round++)
        {
            int length = random.Next(1, 80);
            var text = new char[length];
            for (int i = 0; i < length; i++)
            {
                text[i] = Alphabet[random.Next(Alphabet.Length)];
            }

            try
            {
                using ASLScript script = ASLScript.Forge(new string(text), new ASLOptions { TimeLimit = TimeSpan.FromMilliseconds(50) });
            }
            catch (ASLCompileException)
            {
            }
            catch (ASLException)
            {
            }
        }
    }

    [Fact]
    public void TheHostIsToldClearlyWhenItAsksWrong()
    {
        using ASLScript script = ASLScript.Forge("function add(a: int, b: int): int { return a + b; }\nreturn 0;");
        Assert.Throws<ArgumentException>(() => script.Call("Missing"));
        Assert.Throws<ArgumentException>(() => script.Call("add", 1));
        Assert.Equal(3, script.Call<int>("add", 1, 2));
        Assert.Throws<ArgumentException>(() => script.Create("Nope"));
    }
}

/// <summary>Reloading measured alone: nothing else allocating at the same time.</summary>
[Collection("Limits")]
public class ReloadTests
{
    [Fact]
    public void ReloadingAScriptHundredsOfTimesKeepsMemoryFlat()
    {
        const string Addon = """
            import { List, Map } from System.Collections;
            class Item { public name: string; public count: int; public Item(n: string, c: int) { self.name = n; self.count = c; } }
            function fill(count: int): int
            {
                const items = new List<Item>();
                const byName = new Map<string, Item>();
                for (let i = 0; i < count; i++) { const it = new Item("item" + i, i); items.add(it); byName.set(it.name, it); }
                return items.count() + byName.get("item7").count;
            }
            return 0;
            """;
        void Once(int round)
        {
            using ASLScript script = ASLScript.Forge(Addon, new ASLOptions { FileName = "addon.asl" });
            Assert.Equal(57 + (round % 3), script.Function<int, int>("fill")(50 + (round % 3)));
        }

        static long Heap()
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            return GC.GetTotalMemory(true);
        }

        // A trend between two windows after warming up: the host's own warm-up (compiling hot code again)
        // allocates in the first ones and is not the script's
        // (memory settles by about the 900th reload and stays flat to 3000 and beyond)
        for (int round = 0; round < 900; round++)
        {
            Once(round);
        }

        // Windows: a leak grows in each, a table that happened to double once grows in one
        long start = Heap();
        for (int round = 0; round < 300; round++)
        {
            Once(round);
        }

        long middle = Heap();
        for (int round = 0; round < 300; round++)
        {
            Once(round);
        }

        long late = Heap();
        for (int round = 0; round < 300; round++)
        {
            Once(round);
        }

        // The least of three windows: leftovers of earlier tests land in one, a leak is in all
        long grown = Math.Min(Math.Min(middle - start, late - middle), Heap() - late);
        Assert.True(grown < 1L << 19, $"grew {grown} bytes over 300 reloads, in every window");
    }
}
