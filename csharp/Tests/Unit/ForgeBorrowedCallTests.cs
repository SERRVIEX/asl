namespace ASL.Tests.Unit;

using ASL.Forge;
using ASL.Image;
using ASL.Runtime;

[Collection("Limits")]
public class ForgeBorrowedCallTests
{
    private const string Source = """
        type Step = (n: int) => int;
        class Bridge
        {
            public extern static function save(step: Step);
            public extern static function read(n: int): int;
            public extern static function text(key: string): int;
            public extern static function ping();
        }

        function sample(n: int): int { return Bridge.read(n); }
        function start(offset: int) { Bridge.save((n: int) => Bridge.read(n) + offset); }
        function direct() { Bridge.save(sample); }
        function tick() { Bridge.ping(); Bridge.text("player.move"); }
        """;

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void WarmNativeAndCallbackRoundTripsAllocateNoManagedMemory(bool image)
    {
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(Source).Bytes) : ASLScript.Forge(Source);
        ScriptObject? callback = null;
        int empty = 0;
        int names = 0;
        script.BindBorrowed("Bridge.save", (_, a) => { callback = a[0].Object; return default; })
            .BindBorrowed("Bridge.read", 1, (_, a) => a[0])
            .BindBorrowed("Bridge.ping", (_, a) => { if (a.Length == 0) empty++; return default; })
            .BindBorrowed("Bridge.text", (_, a) =>
            {
                if (a is [{ Object: ScriptString { Text: "player.move" } }]) names++;
                return default;
            });
        script.Call("start", 5);
        Assert.NotNull(callback);
        Value[] args = [Value.Int(7)];
        ScriptContext context = script.Context;
        long RoundTrips()
        {
            long total = 0;
            for (int i = 0; i < 512; i++)
            {
                script.Call("tick");
                total += context.Invoke(callback, args).Bits;
                total += context.InvokeSpan(callback, [Value.Int(i)]).Bits;
            }
            return total;
        }

        long expected = 512L * (12 + 5) + 511L * 512 / 2;
        // Warm: the JIT done with these paths, and the heap grown to what they need and collected
        for (int round = 0; round < 3; round++)
        {
            Assert.Equal(expected, RoundTrips());
            ASLRuntime.Collect();
        }

        empty = 0;
        names = 0;
        long start = GC.GetAllocatedBytesForCurrentThread();
        long result = RoundTrips();
        long allocated = GC.GetAllocatedBytesForCurrentThread() - start;

        Assert.Equal(expected, result);
        Assert.Equal(512, empty);
        Assert.Equal(512, names);
        Assert.Equal(0, allocated);
    }

    [Fact]
    public void ReentrantNativeKeepsTheOuterArgumentsUntilItReturns()
    {
        using ASLScript script = ASLScript.Forge(Source);
        ScriptObject? callback = null;
        script.BindBorrowed("Bridge.save", (_, a) => { callback = a[0].Object; return default; });
        script.Call("direct");
        Assert.NotNull(callback);
        var active = new Stack<Value[]>();
        script.Host.BindBorrowed("Bridge.read", 1, (context, a) =>
        {
            Assert.Single(a);
            Assert.DoesNotContain(active, outer => ReferenceEquals(outer, a));
            active.Push(a);
            long n = a[0].Bits;
            long nested = n == 0 ? 0 : context.InvokeSpan(callback, [Value.Int(n - 1)]).Bits;
            Assert.Equal(n, a[0].Bits);
            Assert.Same(a, active.Pop());
            return Value.Int(nested + a[0].Bits);
        });

        Assert.Equal(36, script.Call<int>("sample", 8));
        Assert.Empty(active);
    }

    [Fact]
    public void RebindingChangesOwnershipAtTheNextCallEvenAfterAnException()
    {
        using ASLScript script = ASLScript.Forge(Source);
        Value[]? returned = null;
        script.BindBorrowed("Bridge.text", (_, a) =>
        {
            // Only the test observes the returned buffer, to check cleanup after a failed call.
            returned = a;
            throw new InvalidOperationException("failed");
        }).BindBorrowed("Bridge.ping", (_, _) => default);
        Assert.Throws<ASLException>(() => script.Call("tick"));
        Assert.True(Assert.Single(returned!).IsNull);
        Value[]? next = null;
        script.BindBorrowed("Bridge.text", (_, a) => { next = a; return default; });
        script.Call("tick");
        Assert.Same(returned, next);
        Assert.True(Assert.Single(next!).IsNull);

        Value[]? retained = null;
        script.Bind("Bridge.text", (_, a) => { retained = a; return default; });
        script.Call("tick");
        Assert.NotSame(next, retained);
        script.BindBorrowed("Bridge.text", 1, (_, a) => { next = a; return default; });
        script.Call("tick");
        Assert.Same(returned, next);
        Assert.Equal("player.move", Assert.IsType<ScriptString>(Assert.Single(retained!).Object).Text);
    }

    [Fact]
    public void LargeCallbackFramesReturnTheirBuffersAndReleaseReferenceArgumentsAfterThrowing()
    {
        const string source = """
            import { InvalidOperationException } from System;
            type Echo = (s: string) => string;
            class Bridge { public extern static function save(step: Echo); }
            function echo(s: string): string
            {
                if (s == "fail") throw new InvalidOperationException("failed");
                return s;
            }
            function start() { Bridge.save(echo); }
            """;
        using ASLScript script = ASLScript.Forge(source);
        ScriptObject? callback = null;
        script.BindBorrowed("Bridge.save", (_, a) => { callback = a[0].Object; return default; });
        script.Call("start");
        // The host may pass extra arguments. Forge only copies the parameters declared by the delegate.
        var args = new Value[65];
        args[0] = Value.Ref(new ScriptString("fail"));
        using ForgeGate.Hold gate = ForgeGate.Enter();
        int held = ForgeTemporaries.All.Count;
        Assert.Throws<ASLException>(() => script.Context.Invoke(callback, args));
        Assert.Equal(held, ForgeTemporaries.All.Count);
        ASLRuntime.Collect();
        args[0] = Value.Ref(new ScriptString("ok"));
        Assert.Equal("ok", Assert.IsType<ScriptString>(script.Context.Invoke(callback, args).Object).Text);
        Assert.Equal(held, ForgeTemporaries.All.Count);
    }
}
