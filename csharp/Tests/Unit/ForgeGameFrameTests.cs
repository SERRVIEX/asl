namespace ASL.Tests.Unit;

using ASL.Image;
using ASL.Runtime;

/// <summary>A game's frame, as a plugin runs one: natives called with numbers and text, an array of reals handed back,
/// a <c>foreach</c> over a list, numbers made text, and the host calling back into the script. Once warm, none of it
/// makes managed garbage.</summary>
[Collection("Limits")]
public class ForgeGameFrameTests
{
    private const string Source = """
        import { List } from System.Collections;
        type OnHit = (id: int, normal: double[]) => void;
        class Game
        {
            public extern static function position(id: int): double[];
            public extern static function name(id: int): string;
            public extern static function hit(id: int, amount: double, by: string): bool;
            public extern static function listen(handler: OnHit);
        }

        const ids = new List<int>();
        for (let i = 0; i < 16; i++) { ids.add(i); }
        let total = 0.0;
        let label = "";

        function start() { Game.listen((id: int, normal: double[]) => { total += normal[1] * id; }); }

        function frame(): int
        {
            let hits = 0;
            foreach (const id in ids)
            {
                const at = Game.position(id);
                total += at[0] + at[1] + at[2];
                if (Game.hit(id, 1.5, Game.name(id))) { hits++; }
                label = id + " " + total;
            }

            return hits;
        }
        """;

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void AWarmFrameAllocatesNoManagedMemory(bool image)
    {
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(Source).Bytes) : ASLScript.Forge(Source);

        // What the game keeps, made once: an array it fills and returns again (Forge copies it as it crosses) and
        // the names it hands out
        var shape = new FieldShape(8, false) { IsNumber = true };
        var position = new ScriptArray(3, shape);
        var normal = new ScriptArray(3, shape);
        Value[] names = [.. Enumerable.Range(0, 16).Select(i => Value.Ref(new ScriptString("bot" + i)))];
        ScriptObject? handler = null;
        int hits = 0;
        script.BindBorrowed("Game.position", (_, a) =>
        {
            long id = a[0].Bits;
            position.Write(0, Value.Real2(id));
            position.Write(1, Value.Real2(0.5));
            position.Write(2, Value.Real2(-id));
            return Value.Ref(position);
        })
            .BindBorrowed("Game.name", (_, a) => names[a[0].Bits])
            .BindBorrowed("Game.hit", (_, a) =>
            {
                bool hit = a[1].Real == 1.5 && a[2].Object is ScriptString { Text: ['b', 'o', 't', ..] };
                if (hit) hits++;
                return Value.Bool(hit && a[0].Bits % 2 == 0);
            })
            .BindBorrowed("Game.listen", (_, a) => { handler = a[0].Object; return default; });
        script.Run();
        script.Call("start");
        Assert.NotNull(handler);
        ScriptContext context = script.Context;
        normal.Write(1, Value.Real2(2.0));

        long Frames()
        {
            long answered = 0;
            for (int i = 0; i < 64; i++)
            {
                answered += script.Call<int>("frame");
                context.InvokeSpan(handler, [Value.Int(i % 16), Value.Ref(normal)]);
            }

            return answered;
        }

        // Warm: the heap grown to what a frame needs and collected, so its cells are used again
        for (int round = 0; round < 3; round++)
        {
            Assert.Equal(64 * 8, Frames());
            ASLRuntime.Collect();
        }

        hits = 0;
        long start = GC.GetAllocatedBytesForCurrentThread();
        long answered = Frames();
        long allocated = GC.GetAllocatedBytesForCurrentThread() - start;

        Assert.Equal(64 * 8, answered);
        Assert.Equal(64 * 16, hits);
        Assert.Equal(0, allocated);
    }
}
