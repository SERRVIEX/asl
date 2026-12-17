namespace ASL.Tests.Library;

/// <summary>React's element API as React has it: Children (empty nodes counted and handed over as null, keys by place
/// or by the child's key), cloneElement, isValidElement, createElement, Fragment and StrictMode.</summary>
public class ReactElementTests
{
    private const string Source = """
module Example
{
    import { Tag, ScreenStack, Children, cloneElement, isValidElement, createElement, Fragment, StrictMode } from React;
    import { div, text } from React.Html;
    import { List } from System.Collections;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public function Numbered({ children = null }: { children?: any[] }): Tag
    {
        return <div>{Children.map(children, (child: any, index: int) => child == null ? null : <div>{index}{child}</div>)}</div>;
    }

    public class Program
    {
        public static function run(): string
        {
            const kids: any[] = [<text value="a" key="first" />, null, "words", [<text value="b" />, false, 7]];
            Log.add("count " + Children.count(kids) + " null " + Children.count(null));
            let seen = "";
            Children.forEach(kids, (child: any, index: int) => { seen = seen + index + ":" + (child == null ? "empty" : isValidElement(child) ? "element" : "" + child) + " "; });
            Log.add("forEach " + seen);
            const keys = Children.map(kids, (child: any, index: int) => child == null ? null : <text value={"x"} />);
            let keyed = "";
            foreach (const tag in keys) { keyed = keyed + tag.key + " "; }
            Log.add("map keys " + keyed);
            Log.add("toArray " + Children.toArray(kids).count());
            Log.add("only " + Children.only([<text value="one" />]).text("value"));
            let failed = "";
            try { Children.only(kids); } catch (InvalidOperationException e) { failed = e.message(); }
            Log.add("only many: " + failed);

            const card = <div cls="card" style={{ padding: 4 }}><text value="in" /></div>;
            const chosen = cloneElement(card, { cls: "card chosen", key: "c1" });
            Log.add("clone " + chosen.text("cls") + " key=" + chosen.key + " kids=" + chosen.children.count() + " original " + card.text("cls"));
            const swapped = cloneElement(card, null, <text value="new" />, <text value="two" />);
            Log.add("clone children " + swapped.children.count() + " style kept " + (swapped.get("style") != null));
            Log.add("valid " + isValidElement(card) + " " + isValidElement("text") + " " + isValidElement(null));
            const made = createElement("div", { cls: "row", key: "r" }, "hello", createElement("text", { value: "x" }));
            Log.add("created " + made.type + " " + made.text("cls") + " key=" + made.key + " kids=" + made.children.count());
            const keyedFragment = <Fragment key="k"><text value="z" /></Fragment>;
            Log.add("keyed fragment " + keyedFragment.key + " kids=" + keyedFragment.children.count());

            const screen = new ScreenStack();
            screen.push("n", <StrictMode><Numbered><text value="a" />{null}<text value="b" /></Numbered></StrictMode>);
            screen.update();
            Log.add("rendered " + screen.describe());
            screen.set("n", <Fragment><text value="x" /><text value="y" /></Fragment>);
            screen.update();
            Log.add("fragment " + screen.describe());
            return Log.text;
        }
    }
}
""";

    private const string Expected = """
count 6 null 0
forEach 0:element 1:empty 2:words 3:element 4:empty 5:7 
map keys .$first .2 .3:0 .3:2 
toArray 4
only one
only many: React.Children.only expected to receive a single React element child.
clone card chosen key=c1 kids=1 original card
clone children 2 style kept true
valid true false false
created div row key=r kids=2
keyed fragment k kids=1
rendered div(div('0' 'a') div('2' 'b'))
fragment 'x' 'y'
""";

    // memo as React's: a memo component with the same props is not rendered (a plain one is), one reading a context renders
    // when that context's value changed, a custom comparer decides; cloneElement renders a component with its new props
    private const string MemoSource = """
module Example
{
    import { Tag, ScreenStack, Hooks, Context, memo, cloneElement, Components } from React;
    import { useState, useContext, createContext } from React.Hooks;
    import { text, div } from React.Html;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }
    public class Theme { public static color: Context<string> = createContext<string>("red"); }

    public function Price(amount: int, label: string): Tag
    {
        Log.add("render Price " + label + " " + amount);
        return <text value={label + amount} />;
    }

    public type PriceRender = (amount: int, label: string) => Tag;
    public const FastPrice: PriceRender = memo<PriceRender>(Price);

    public function Themed(n: int): Tag
    {
        const color = useContext(Theme.color);
        Log.add("render Themed " + color);
        return <text value={color + n} />;
    }
    public type ThemedRender = (n: int) => Tag;
    public const FastThemed: ThemedRender = memo<ThemedRender>(Themed);

    public function ByTens(amount: int, label: string): Tag { Log.add("render ByTens " + amount); return <text value={"" + amount} />; }
    public const Coarse: PriceRender = memo<PriceRender>(ByTens, (a: Tag, b: Tag) => {
        const x: int = a.get("amount");
        const y: int = b.get("amount");
        return x / 10 == y / 10;
    });

    public function Shelf(amount: int, color: string): Tag
    {
        Hooks.provide<string>(Theme.color, color);
        return <div><FastPrice amount={amount} label="fast" /><Price amount={amount} label="plain" /><FastThemed n={1} /><Coarse amount={amount} label="c" /></div>;
    }

    public class Program
    {
        public static function run(): string
        {
            const screen = new ScreenStack();
            screen.push("s", <Shelf amount={5} color="red" />);
            screen.update();
            Log.add("-- same props");
            screen.set("s", <Shelf amount={5} color="red" />);
            screen.update();
            Log.add("-- amount 6");
            screen.set("s", <Shelf amount={6} color="red" />);
            screen.update();
            Log.add("-- color blue");
            screen.set("s", <Shelf amount={6} color="blue" />);
            screen.update();
            Log.add("-- amount 12");
            screen.set("s", <Shelf amount={12} color="blue" />);
            screen.update();
            Log.add(screen.describe());

            const original = <Price amount={1} label="a" />;
            const changed = cloneElement(original, { amount: 9 });
            Log.add("clone " + Components.render(changed).text("value") + " original " + Components.render(original).text("value"));

            const first = new Tag("row", "").prop("n", 1).prop("label", "x");
            Log.add("reordered " + Components.shallowEqual(first, new Tag("row", "").prop("label", "x").prop("n", 1)));
            Log.add("missing " + Components.shallowEqual(first, new Tag("row", "").prop("n", 1).prop("title", "x")));
            const repeated = new Tag("row", "").prop("n", 1).prop("n", 2);
            Log.add("first wins " + Components.shallowEqual(repeated, new Tag("row", "").prop("n", 1).prop("n", 1)));
            Log.add("duplicate differs " + Components.shallowEqual(repeated, new Tag("row", "").prop("n", 1).prop("n", 2)));
            const handler = () => { Log.add("first"); };
            const prev = new Tag("row", "").prop("click", handler);
            Log.add("same callback " + Components.shallowEqual(prev, new Tag("row", "").prop("click", handler)));
            Log.add("new callback " + Components.shallowEqual(prev, new Tag("row", "").prop("click", () => { Log.add("second"); })));
            return Log.text;
        }
    }
}
""";

    private const string MemoExpected = """
render Price fast 5
render Price plain 5
render Themed red
render ByTens 5
-- same props
render Price plain 5
-- amount 6
render Price fast 6
render Price plain 6
-- color blue
render Price plain 6
render Themed blue
-- amount 12
render Price fast 12
render Price plain 12
render ByTens 12
div('fast12' 'plain12' 'blue1' '12')
render Price a 9
render Price a 1
clone a9 original a1
reordered true
missing false
first wins true
duplicate differs false
same callback true
new callback false
""";

    private const string StyleSource = """
module Example
{
    import { Tag, Commit } from React;
    import { div } from React.Html;

    public class Program
    {
        // The style entries an element is told when its style goes from one to the other
        static function told(was, now): string
        {
            const commit = new Commit();
            commit.props(1, was == null ? null : <div style={was} />, <div style={now} />);
            const ops = commit.ops();
            let said = "";
            for (let i = 0; i < ops.length; i += 4)
            {
                if (ops[i] == Commit.style) { said = said + commit.strings[(int)ops[i + 2]] + "=" + commit.strings[(int)ops[i + 3]] + ";"; }
            }
            return said + "\n";
        }

        public static function run(): string
        {
            const base = { width: 4, color: "red", opacity: 0.5 };
            let log = "new " + told(null, base);
            log = log + "same " + told(base, { width: 4, color: "red", opacity: 0.5 });
            log = log + "changed " + told(base, { width: 5, color: "red" });
            log = log + "list " + told(null, [base, null, [{ color: "blue" }, { flexGrow: 1 }]]);
            log = log + "list to one " + told([base, [{ color: "blue" }]], base);
            log = log + "kinds " + told({ width: 4 }, { width: "4" }) ;
            log = log + "nested " + told({ shadowOffset: { width: 1, height: 2 } }, { shadowOffset: { width: 1, height: 3 } });
            const added: any = { width: 1 };
            added.height = 2;
            log = log + "added " + told({ width: 1 }, added);
            return log + "none " + told(base, null);
        }
    }
}
""";

    private const string StyleExpected = """
new width=4;color=red;opacity=0.5;
same 
changed width=5;opacity=;
list width=4;color=blue;opacity=0.5;flexGrow=1;
list to one color=red;
kinds 
nested shadowOffset={"width":1,"height":3};
added height=2;
none width=;color=;opacity=;
""";

    [Fact]
    public void AnElementIsToldOnlyWhatChangedInItsStyle()
    {
        using ASLScript script = ASLScript.Forge(StyleSource, new ASLOptions { FileName = "style-changes.asl" });
        Assert.Equal(StyleExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    [Fact]
    public void MemoSkipsAComponentWhosePropsAreTheSame()
    {
        using ASLScript script = ASLScript.Forge(MemoSource, new ASLOptions { FileName = "memo.asl" });
        Assert.Equal(MemoExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    [Fact]
    public void ReactsElementApiWorksAsReactsDoes()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "react-elements.asl" });
        Assert.Equal(Expected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }
}
