namespace ASL.Tests.Library;

/// <summary>The view layer as a UI is written with it: every hook, with numbers and flags in it, re-rendered
/// by clicks, mounted and unmounted, a context provided, a keyed list reordered.</summary>
public class ViewHookTests
{
    private const string Source = """
module Example
{
    import { Tag, State, Ref, Reduced, Events, ScreenStack, Context, Hooks } from React;
    import { useState, useRef, useMemo, useCallback, useEffect, useReducer, useContext } from React.Hooks;
    import { div, text, button, ul, li } from React.Html;
    import { List } from System.Collections;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public class Theme { public static size: Context<int> = new Context<int>(12); }

    public class Ui
    {
        public static function Counter(): Tag
        {
            const count = useState(0);
            const speed = useState(1.5);
            const on = useState(false);
            const renders = useRef(0);
            renders.value = renders.value + 1;
            const squared = useMemo(() => { Log.add("compute " + count.value); return count.value * count.value; }, [count.value]);
            const score = useReducer<int, string>((s: int, a: string) => a == "add" ? s + 10 : s - 1, 100);
            useEffect(() => { Log.add("effect count=" + count.value); }, [count.value]);
            useEffect(() => { Log.add("mount"); return () => { Log.add("unmount"); }; }, []);
            const size = useContext(Theme.size);
            const inc = useCallback((e: any) => { count.set(c => c + 1); speed.set(v => v * 2.0); on.set(o => !o); }, []);
            const add = useCallback((e: any) => score.dispatch("add"), []);
            const same = useCallback((e: any) => count.set(c => c), []);
            return <div>
                <text value={"count=" + count.value + " sq=" + squared + " speed=" + speed.value + " on=" + on.value + " renders=" + renders.value + " score=" + score.value + " size=" + size} />
                <button label="inc" onClick={inc} />
                <button label="score" onClick={add} />
                <button label="same" onClick={same} />
            </div>;
        }

        public static function Big({ children = null }: { children?: any[] }): Tag
        {
            Hooks.provide<int>(Theme.size, 20);
            return <div>{children}</div>;
        }

        // A keyed list: each row keeps its own state when the order changes
        public static function Row(label: string): Tag
        {
            const clicks = useState(0);
            const click = useCallback((e: any) => clicks.set(c => c + 1), []);
            return <li onClick={click}>{label + ":" + clicks.value}</li>;
        }

        public static function rows(order: List<string>): Tag
        {
            return <ul>{order.select(label => <Ui.Row key={label} label={label} />)}</ul>;
        }
    }

    public class Program
    {
        public static function run(): string
        {
            const screen = new ScreenStack();
            screen.push("main", <Ui.Counter />);
            screen.update();
            Log.add("1 " + screen.describe());
            screen.fire(screen.nth("button", 0), "click");
            screen.update();
            Log.add("2 " + screen.describe());
            screen.fire(screen.nth("button", 1), "click");
            screen.update();
            Log.add("3 " + screen.describe());
            const before = screen.renderCount();
            screen.fire(screen.nth("button", 2), "click");
            screen.update();
            Log.add("4 same-value renders " + before + "->" + screen.renderCount() + " idle=" + screen.update());
            screen.set("main", <Ui.Big><Ui.Counter /></Ui.Big>);
            screen.update();
            Log.add("5 " + screen.describe());
            screen.pop();
            screen.update();
            Log.add("6 popped depth=" + screen.depth());

            const order = new List<string> { "a", "b", "c" };
            const list = new ScreenStack();
            list.push("rows", Ui.rows(order));
            list.update();
            list.fire(list.nth("li", 1), "click");
            list.update();
            Log.add("7 " + list.describe());
            const flipped = new List<string> { "c", "b", "a" };
            list.set("rows", Ui.rows(flipped));
            list.update();
            Log.add("8 " + list.describe());
            return Log.text;
        }
    }
}
""";

    private const string Expected = """
compute 0
effect count=0
mount
1 div('count=0 sq=0 speed=1.5 on=false renders=1 score=100 size=12' button button button)
compute 1
effect count=1
2 div('count=1 sq=1 speed=3.0 on=true renders=2 score=100 size=12' button button button)
3 div('count=1 sq=1 speed=3.0 on=true renders=3 score=110 size=12' button button button)
4 same-value renders 3->3 idle=false
unmount
compute 0
effect count=0
mount
5 div(div('count=0 sq=0 speed=1.5 on=false renders=1 score=100 size=20' button button button))
unmount
6 popped depth=0
7 ul(li('a:0') li('b:1') li('c:0'))
8 ul(li('c:0') li('b:1') li('a:0'))
""";

    [Fact]
    public void EveryHookKeepsItsValueAcrossRendersAndLetsGoOnUnmount()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "hooks.asl" });
        Assert.Equal(Expected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    [Fact]
    public void EqualsOnAGenericNumberComparesTheNumber()
    {
        const string Body = """
            class Box<T> { public v: T; public Box(v: T) { self.v = v; } public function same(other: T): bool { return self.v.equals(other); } }
            let b: Box<int> = new Box<int>(5); let d: Box<double> = new Box<double>(1.5); let s: Box<string> = new Box<string>("x");
            return $"{b.same(5)} {b.same(6)} {d.same(1.5)} {s.same("x")} {s.same("y")}";
            """;
        using ASLScript script = ASLScript.Forge(Body);
        Assert.Equal("true false true true false", script.Run());
    }
}
