namespace ASL.Tests.Unit;

/// <summary>A script's end while it still has work waiting (timers, intervals, promises nobody will settle) and while
/// another runs beside it; and recursion past the stack. Each must end as it says, never as a crash.</summary>
public class LifetimeTests
{
    private const string Waiting = """
        import { List } from System.Collections;
        import { Promise } from System;
        let ticks = 0;
        const kept = new List<string>();
        function start(): int
        {
            setInterval(() => { ticks++; kept.add("tick " + ticks); }, 1);
            setTimeout(() => { ticks += 1000; }, 100000);
            const never = new Promise<int>((resolve, reject) => { });
            never.then(v => { ticks = -1; return 0; });
            return 0;
        }
        function count(): int { return ticks; }
        """;

    [Fact]
    public void ADisposedScriptWithTimersWaitingLetsGoOfThem()
    {
        long before = ASLRuntime.Live;
        using (ASLScript script = ASLScript.Forge(Waiting))
        {
            script.Call("start");
            for (int i = 0; i < 5 && script.Call("count") is 0; i++)
            {
                System.Threading.Thread.Sleep(2);
                script.RunEventLoop();
            }

            Assert.True((int)script.Call("count")! > 0);
        }

        ASLRuntime.Collect();
        Assert.True(ASLRuntime.Live - before < 64 * 1024, $"{ASLRuntime.Live - before} bytes still held");
    }

    [Fact]
    public void ADisposedScriptRefusesWhatComesAfter()
    {
        ASLScript script = ASLScript.Forge(Waiting);
        script.Call("start");
        script.Dispose();
        Assert.Throws<ObjectDisposedException>(() => script.Call("count"));
        try { script.RunEventLoop(); } catch (ObjectDisposedException) { }
        script.Dispose();
    }

    [Fact]
    public void OneScriptEndingLeavesAnotherRunning()
    {
        using ASLScript stays = ASLScript.Forge(Waiting);
        ASLScript goes = ASLScript.Forge(Waiting);
        stays.Call("start");
        goes.Call("start");
        goes.Dispose();
        ASLRuntime.Collect();

        int ran = 0;
        for (int i = 0; i < 50 && ran < 3; i++)
        {
            System.Threading.Thread.Sleep(2);
            stays.RunEventLoop();
            ran = (int)stays.Call("count")!;
        }

        Assert.True(ran >= 3, $"the one left ran {ran} times");
    }

    [Fact]
    public void APromiseThatNeverSettlesIsSaidSo()
    {
        using ASLScript script = ASLScript.Forge("""
            import { Promise } from System;
            async function wait(): Promise<int> { await new Promise<int>((resolve, reject) => { }); return 1; }
            return wait();
            """);
        Assert.Throws<InvalidOperationException>(() => script.RunUntilSettled(script.Run()));
    }

    [Fact]
    public void RecursionPastTheStackIsCaughtAndTheScriptGoesOn()
    {
        using ASLScript script = ASLScript.Forge("""
            import { Exception, StackOverflowException } from System;
            function down(n: int): int { return n == 0 ? 0 : 1 + down(n - 1); }
            function deep(n: int): int { try { return down(n); } catch (StackOverflowException e) { return -1; } }
            return deep(1000) + " " + deep(100000000) + " " + down(500) + " " + deep(100000000);
            """);
        Assert.Equal("1000 -1 500 -1", script.Run()?.ToString());
    }

    [Fact]
    public void RecursionPastTheStackUncaughtIsAnExceptionForTheHost()
    {
        using ASLScript script = ASLScript.Forge("""
            function down(n: int): int { return n == 0 ? 0 : 1 + down(n - 1); }
            return down(100000000);
            """);
        ASLException thrown = Assert.Throws<ASLException>(() => script.Run());
        Assert.Contains("StackOverflow", thrown.Message, StringComparison.Ordinal);
    }
}
