namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Runtime;

/// <summary>What leaves the language on Forge: host functions, promises, type handles.</summary>
/// <remarks>
/// The program on Forge with a host bound to it, and the text it should print. Nothing here loops for long or recurses: each part runs once.
/// </remarks>
public class ForgeHostTests
{
    private const string Source = """
        module H
        {
            import { Exception } from System;

            public class Native
            {
                public extern static function twice(n: int): int;
                public extern static function greet(name: string): string;
                public extern static function split(text: string): string[];
                public extern static function missing(n: int): int;
                public extern static function fails(): int;
            }

            public class Counter { public value: int; }

            public struct Pair
            {
                public a: int;
                public b: int;
                public override function toString(): string { return "<" + self.a + "|" + self.b + ">"; }
            }

            public class Program
            {
                public static function run(): string
                {
                    let text = "twice=" + Native.twice(21) + "\n";
                    text = text + "greet=" + Native.greet("ann") + "\n";
                    const parts = Native.split("a,b,c");
                    text = text + "split=" + parts.length + "," + parts[2] + "\n";
                    try { Native.missing(1); } catch (Exception e) { text = text + "missing=" + e.message() + "\n"; }
                    try { Native.fails(); } catch (Exception e) { text = text + "fails=" + e.message() + "\n"; }

                    const number = Promise.resolve(7);
                    const pending = new Promise<string>((resolve, reject) => { });
                    text = text + "promises=" + number.settled() + "," + Promise.resolve("named").outcome() + "," + pending.settled() + "\n";

                    const counter = new Counter();
                    number.then(v => { counter.value = v; return 0; });
                    text = text + "then=" + counter.value + "\n";

                    text = text + "type=" + counter.getType().name + "," + (counter.getType() == typeof(Counter)) + "\n";
                    let pair: Pair;
                    pair.a = 1;
                    pair.b = 2;
                    const j = { n: 3, list: [1, 2], pair: pair.a };
                    text = text + "pair=" + pair + "\n" + "json=" + JSON.stringify(j) + "," + Object.keys(j).length + "\n";
                    return text;
                }
            }
        }
        """;

    // What the program prints: the same text the interpreter printed for it
    private const string Expected = """
        twice=42
        greet=hello ann
        split=3,c
        missing='H.Native.missing' has no body
        fails=no luck
        promises=true,named,false
        then=0
        type=Counter,true
        pair=<1|2>
        json={"n":3,"list":[1,2],"pair":1},3

        """;

    [Fact]
    public void HostCallsPromisesAndHandlesPrintWhatTheyShould()
    {
        RuntimeLayout.Clear();
        Layout.Clear();
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "h.asl" });
        Bind(script.Host);
        string? text = script.Call<string>("H.Program.run");
        // The expected text has the line endings this file was checked out with
        Assert.Equal(Expected.ReplaceLineEndings("\n"), text);
    }

    private static void Bind(HostFunctions host)
    {
        host.Bind("H.Native.twice", (_, a) => Value.Int(a[0].Bits * 2));
        host.Bind("H.Native.greet", (_, a) => ScriptContext.Text("hello " + ((ScriptString)a[0].Object!).Text));
        host.Bind("H.Native.split", (_, a) => ScriptContext.Array(
            [.. ((ScriptString)a[0].Object!).Text.Split(',').Select(ScriptContext.Text)]));
        host.Bind("H.Native.fails", (_, _) => throw new InvalidOperationException("no luck"));
    }
}
