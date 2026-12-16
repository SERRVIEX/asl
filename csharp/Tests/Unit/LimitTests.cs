using System.Collections.Generic;
namespace ASL.Tests.Unit;

using System.Diagnostics;
using ASL.Runtime;

/// <summary>Limits change process-wide settings: these run alone, after everything else.</summary>
[CollectionDefinition("Limits", DisableParallelization = true)]
public sealed class LimitsCollection;

/// <summary>A script that runs too long, holds too much, or is cancelled is stopped — and only it.</summary>
/// <remarks>Every run here is bounded by the limit under test: the slowest stop is a quarter of a second
/// of looping, the biggest allocation 96 MB.</remarks>
[Collection("Limits")]
public class LimitTests
{
    public static TheoryData<string> RecursionNames => new([.. RecursionCases.Keys]);

    [Theory]
    [MemberData(nameof(RecursionNames))]
    public void RecursionOnASmallHostStackGivesItsAnswer(string name)
    {
        (string expected, string source) = RecursionCases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        object? answer = null;
        Exception? failure = null;
        var thread = new Thread(() =>
        {
            try { answer = script.Run(); }
            catch (Exception e) { failure = e; }
        }, 1 << 20);
        thread.Start();
        Assert.True(thread.Join(TimeSpan.FromSeconds(15)), "script did not stop");
        Assert.Null(failure);
        Assert.Equal(expected, answer?.ToString());
    }

    private static readonly Dictionary<string, (string Expected, string Source)> RecursionCases = new()
    {
        ["direct_recursion_has_smaller_frames"] = ("4000 caught 7 caught", """
            function down(n: int): int { return n == 0 ? 0 : 1 + down(n - 1); }
            function deep(n: int): string { try { return "" + down(n); } catch (StackOverflowException e) { return "caught"; } }
            return deep(4000) + " " + deep(10000000) + " " + deep(7) + " " + deep(10000000);
            """),
        ["delegate_recursion_has_smaller_frames"] = ("4000 caught 7", """
            let recurse: (n: int) => int;
            recurse = n => n == 0 ? 0 : 1 + recurse(n - 1);
            function deep(n: int): string { try { return "" + recurse(n); } catch (StackOverflowException e) { return "caught"; } }
            return deep(4000) + " " + deep(10000000) + " " + deep(7);
            """),
        ["virtual_recursion_has_smaller_frames"] = ("4000 caught 7", """
            class Base { public virtual function down(n: int): int { return 0; } }
            class Counter extends Base { public override function down(n: int): int { return n == 0 ? 0 : 1 + self.down(n - 1); } }
            const counter: Base = new Counter();
            function deep(n: int): string { try { return "" + counter.down(n); } catch (StackOverflowException e) { return "caught"; } }
            return deep(4000) + " " + deep(10000000) + " " + deep(7);
            """),
        ["dynamic_recursion_overflow_is_a_script_exception"] = ("caught 7 caught", """
            let recurse: any;
            const typed: (n: int) => int = n => n == 0 ? 0 : 1 + recurse(n - 1);
            recurse = typed;
            function deep(n: int): string { try { return "" + recurse(n); } catch (StackOverflowException e) { return "caught"; } }
            return deep(10000000) + " " + deep(7) + " " + deep(10000000);
            """),
    };

    private const string Programs = """
        import { List } from System.Collections;

        let counter: int = 0;

        function forever(): int { while (true) { counter = counter + 1; } return 0; }
        function recurse(n: int): int { if (n < 2) { return n; } return recurse(n - 1) + recurse(n - 2); }
        function swallow(): string { try { while (true) { counter = counter + 1; } } catch (Exception e) { return "caught"; } finally { counter = -1; } return "done"; }
        function count(): int { return counter; }
        function twice(x: int): int { return x * 2; }

        let kept: List<byte[]> = new List<byte[]>();
        function hoard(chunks: int): int { for (let i = 0; i < chunks; i++) { kept.add(new byte[65536]); } return kept.count(); }
        function churn(chunks: int): int { let total = 0; for (let i = 0; i < chunks; i++) { const b = new byte[65536]; b[i % 65536] = 1; total = total + b.length; } return total; }
        function drop(): int { kept = new List<byte[]>(); return 0; }
        return 0;
        """;

    private static ASLScript Make(TimeSpan time, long memory = 512L << 20)
    {
        ASLScript script = ASLScript.Forge(Programs, new ASLOptions { FileName = "limits.asl", TimeLimit = time, MemoryLimit = memory });
        script.Run();
        return script;
    }

    [Fact]
    public void ALoopThatNeverEndsIsStoppedByTheTimeLimit()
    {
        using ASLScript script = Make(TimeSpan.FromMilliseconds(200));
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call("forever"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
        Assert.Equal("System.TimeoutException", stopped.ScriptType);
        Assert.InRange(clock.ElapsedMilliseconds, 150, 3000);

        // Still usable: the next call runs, and what the stopped one did to the statics is there
        Assert.Equal(42, script.Function<int, int>("twice")(21));
        Assert.True(script.Call<int>("count") > 0);
    }

    [Fact]
    public unsafe void TheStopIsOnTimeWhateverTheCountdownHeldBefore()
    {
        // A thread's context is native memory: what it held before (a countdown of billions of ticks) must not
        // put the first look at the clock seconds away
        using ASLScript script = Make(TimeSpan.FromMilliseconds(50));
        ASL.Forge.ForgeStack.Context->Countdown = int.MaxValue;
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call("forever"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
        Assert.InRange(clock.ElapsedMilliseconds, 40, 150);
    }

    [Fact]
    public void ALoopOverASlowHostFunctionIsStoppedOnTime()
    {
        // Each host call may take long: the clock is looked at after every one, not every few thousand ticks
        using ASLScript script = ASLScript.Forge("""
            module S
            {
                public class Native { public extern static function slow(): int; }
                public class Program
                {
                    public static function spin(): int { let n = 0; while (true) { n = n + Native.slow(); } return n; }
                }
            }
            """, new ASLOptions { FileName = "slow.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        script.Host.Bind("S.Native.slow", (_, _) =>
        {
            var spent = Stopwatch.StartNew();
            while (spent.Elapsed.TotalMilliseconds < 2) { }
            return Value.Int(1);
        });
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.spin"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
        Assert.InRange(clock.ElapsedMilliseconds, 40, 150);
    }

    [Fact]
    public void TimeTheHostExcusesIsNotCountedButTheScriptsOwnLoopStillIs()
    {
        // A host function that loads something the first time it is used (30 ms each) and says that time was its own:
        // four loads in one call pass a 50 ms limit and the call goes on; the same loads not excused stop it; a loop
        // over a function whose load is done is stopped on time
        using ASLScript script = ASLScript.Forge("""
            module S
            {
                public class Native
                {
                    public extern static function load(excused: bool): int;
                    public extern static function cached(): int;
                }
                public class Program
                {
                    public static function four(excused: bool): int
                    {
                        let n = 0;
                        for (let i = 0; i < 4; i++) { n = n + Native.load(excused); }
                        return n;
                    }
                    public static function spin(): int { let n = 0; while (true) { n = n + Native.cached(); } return n; }
                }
            }
            """, new ASLOptions { FileName = "load.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        static void Busy(int ms)
        {
            var spent = Stopwatch.StartNew();
            while (spent.Elapsed.TotalMilliseconds < ms) { }
        }

        script.Host.Bind("S.Native.load", (_, a) =>
        {
            var spent = Stopwatch.StartNew();
            Busy(30);
            if (a[0].Bits != 0)
            {
                ASLRuntime.Excuse(spent.Elapsed);
            }

            return Value.Int(1);
        });
        bool loaded = false;
        script.Host.Bind("S.Native.cached", (_, _) =>
        {
            if (!loaded)
            {
                var spent = Stopwatch.StartNew();
                Busy(30);
                loaded = true;
                ASLRuntime.Excuse(spent.Elapsed);
            }

            return Value.Int(1);
        });
        Assert.Equal(4, script.Call<int>("S.Program.four", true));
        ASLLimitException counted = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.four", false));
        Assert.Equal(ASLLimit.Time, counted.Limit);
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.spin"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
        Assert.InRange(clock.ElapsedMilliseconds, 40, 180);
    }

    [Fact]
    public void TheGarbageCollectorsPausesAreNotTheScriptsTime()
    {
        // A host function whose time is all the garbage collector's (blocking full collections over a large live heap):
        // a call that spends more than its 50 ms limit in such pauses goes on, its own loop still counted
        using ASLScript script = ASLScript.Forge("""
            module S
            {
                public class Native { public extern static function collect(): int; }
                public class Program
                {
                    public static function run(): int
                    {
                        let n = 0;
                        for (let i = 0; i < 1000; i++) { n = n + Native.collect(); }
                        return n;
                    }
                    public static function spin(): int { let n = 0; while (true) { n = n + 1; } return n; }
                }
            }
            """, new ASLOptions { FileName = "gc.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        var live = new List<object[]>();
        for (int i = 0; i < 400; i++)
        {
            var block = new object[2000];
            for (int j = 0; j < block.Length; j++) { block[j] = new byte[64]; }
            live.Add(block);
        }

        TimeSpan start = GC.GetTotalPauseDuration();
        script.Host.Bind("S.Native.collect", (_, _) =>
        {
            if (GC.GetTotalPauseDuration() - start < TimeSpan.FromMilliseconds(120))
            {
                GC.Collect(2, GCCollectionMode.Forced, blocking: true, compacting: true);
                return Value.Int(1);
            }

            return Value.Int(0);
        });
        int collections = script.Call<int>("S.Program.run");
        GC.KeepAlive(live);
        Assert.True(collections > 0);
        Assert.True(GC.GetTotalPauseDuration() - start >= TimeSpan.FromMilliseconds(100), "the collections paused less than the limit: nothing tested");
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.spin"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
    }

    [Fact]
    public void ANewTimeLimitCountsFromTheNextCallOn()
    {
        // A host gives its scripts a long limit while loading and a short one during play: forty 2 ms steps (80 ms)
        // are stopped under 50 ms, pass under 500 ms, and a loop is stopped on time again once the limit is 50 ms again
        using ASLScript script = ASLScript.Forge("""
            module S
            {
                public class Native { public extern static function slow(): int; }
                public class Program
                {
                    public static function forty(): int { let n = 0; for (let i = 0; i < 40; i++) { n = n + Native.slow(); } return n; }
                    public static function spin(): int { let n = 0; while (true) { n = n + Native.slow(); } return n; }
                }
            }
            """, new ASLOptions { FileName = "setlimit.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        script.Host.Bind("S.Native.slow", (_, _) =>
        {
            var spent = Stopwatch.StartNew();
            while (spent.Elapsed.TotalMilliseconds < 2) { }
            return Value.Int(1);
        });
        ASLLimitException tooLong = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.forty"));
        Assert.Equal(ASLLimit.Time, tooLong.Limit);
        script.SetTimeLimit(TimeSpan.FromMilliseconds(500));
        Assert.Equal(40, script.Call<int>("S.Program.forty"));
        script.SetTimeLimit(TimeSpan.FromMilliseconds(50));
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call<int>("S.Program.spin"));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
        Assert.InRange(clock.ElapsedMilliseconds, 40, 150);
    }

    [Fact]
    public void AStopOfACallTheHostGaveObjectsToIsTheStop()
    {
        // The host holds the objects it made for a call's arguments while the call runs; the stop lets go of what
        // the script held, never of those, so the host's own release after it is the stop and not an underflow
        using ASLScript script = ASLScript.Forge("""
            module S
            {
                public class Native { public extern static function fails(): int; }
                public class Program
                {
                    public static function spin(name: string, more: string): int
                    {
                        let n = 0;
                        while (true)
                        {
                            try { n = n + Native.fails(); } catch (Exception e) { n = n + name.length + more.length; }
                        }
                        return n;
                    }
                    public static function size(name: string): int { return name.length; }
                }
            }
            """, new ASLOptions { FileName = "spin.asl", TimeLimit = TimeSpan.FromMilliseconds(50) });
        script.Host.Bind("S.Native.fails", (_, _) => throw new InvalidOperationException("no luck"));
        for (int run = 0; run < 3; run++)
        {
            Exception stopped = Assert.ThrowsAny<Exception>(() => script.Call<int>("S.Program.spin", "ann", "bob"));
            Assert.IsType<ASLLimitException>(stopped);
            Assert.Equal(ASLLimit.Time, ((ASLLimitException)stopped).Limit);
            Assert.Equal(4, script.Call<int>("S.Program.size", "cide"));
        }
    }

    [Fact]
    public void RecursionThatTakesForeverIsStoppedToo()
    {
        using ASLScript script = Make(TimeSpan.FromMilliseconds(200));
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Function<int, int>("recurse")(60));
        Assert.Equal(ASLLimit.Time, stopped.Limit);
    }

    [Fact]
    public void AScriptCannotCatchItsOwnStop()
    {
        using ASLScript script = Make(TimeSpan.FromMilliseconds(150));
        Assert.Throws<ASLLimitException>(() => script.Call("swallow"));

        // Neither the catch nor the finally ran: the stop is not the script's to handle
        Assert.True(script.Call<int>("count") > 0);
    }

    [Fact]
    public void TheHostCanCancelFromAnotherThread()
    {
        using ASLScript script = Make(TimeSpan.FromSeconds(5));
        using var canceller = new Timer(_ => script.Cancel(), null, 100, Timeout.Infinite);
        var clock = Stopwatch.StartNew();
        ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Call("forever"));
        Assert.Equal(ASLLimit.Cancelled, stopped.Limit);
        Assert.InRange(clock.ElapsedMilliseconds, 50, 3000);
        Assert.Equal(10, script.Function<int, int>("twice")(5));
    }

    [Fact]
    public void WithNoTimeLimitALongCallRunsToItsEnd()
    {
        using ASLScript script = Make(TimeSpan.Zero);
        Assert.Equal(832040, script.Function<int, int>("recurse")(30));
    }

    [Fact]
    public void AScriptHoldingTooMuchIsStoppedAndItsMemoryComesBack()
    {
        using (ASLScript script = Make(TimeSpan.FromSeconds(5), memory: 32L << 20))
        {
            ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => script.Function<int, int>("hoard")(10_000));
            Assert.Equal(ASLLimit.Memory, stopped.Limit);
            Assert.Contains("past its limit", stopped.ScriptMessage, StringComparison.Ordinal);

            // It held at most about its limit, and dropping what it kept lets it carry on
            script.Call("drop");
            Assert.Equal(100, script.Function<int, int>("hoard")(100));
        }

        // Gone: what it held is collected with the next allocation that asks for a collection
        using ASLScript other = Make(TimeSpan.FromSeconds(5));
        other.Function<int, int>("churn")(200);
        Assert.True(ASLRuntime.Live < 96L << 20, $"{ASLRuntime.Live} bytes still held");
    }

    [Fact]
    public void GarbageDoesNotCountOnlyWhatIsHeld()
    {
        // 128 MB made and dropped under a 32 MB limit: only what is kept counts
        using ASLScript script = Make(TimeSpan.FromSeconds(5), memory: 32L << 20);
        Assert.Equal(2048 * 65536, script.Function<int, int>("churn")(2048));
    }

    [Fact]
    public void AllScriptsTogetherStayUnderTheRuntimeLimit()
    {
        long before = ASLRuntime.MemoryLimit;
        try
        {
            ASLRuntime.MemoryLimit = ASLRuntime.Live + (48L << 20);
            using ASLScript first = Make(TimeSpan.FromSeconds(5), memory: 0);
            using ASLScript second = Make(TimeSpan.FromSeconds(5), memory: 0);
            first.Function<int, int>("hoard")(400);
            ASLLimitException stopped = Assert.Throws<ASLLimitException>(() => second.Function<int, int>("hoard")(1_000));
            Assert.Equal(ASLLimit.Memory, stopped.Limit);
            Assert.Contains("all scripts together", stopped.ScriptMessage, StringComparison.Ordinal);
        }
        finally
        {
            ASLRuntime.MemoryLimit = before;
        }
    }

    [Fact]
    public void TheRuntimeLimitIsOneGigabyteUntilSetAndNeverAboveSixtyFour()
    {
        long before = ASLRuntime.MemoryLimit;
        try
        {
            Assert.Equal(1L << 30, ASLRuntime.DefaultMemory);
            ASLRuntime.MemoryLimit = 4L << 30;
            Assert.Equal(4L << 30, ASLRuntime.MemoryLimit);
            ASLRuntime.MemoryLimit = long.MaxValue;
            Assert.Equal(64L << 30, ASLRuntime.MemoryLimit);
        }
        finally
        {
            ASLRuntime.MemoryLimit = before;
        }
    }

    [Fact]
    public void AScriptSaysTheMemoryItHolds()
    {
        using ASLScript script = Make(TimeSpan.FromSeconds(10));
        long before = script.MemoryHeld;
        script.Call("hoard", 64);   // 4 MB kept
        ASLRuntime.Collect();
        Assert.True(before >= 0);
        Assert.True(script.MemoryHeld - before >= 4L << 20, $"held {before} then {script.MemoryHeld}");
    }
}
