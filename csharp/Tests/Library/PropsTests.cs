namespace ASL.Tests.Library;

/// <summary>Props taken apart in a function's parameters: <c>function card({ label, width = 3 }: CardProps)</c>.</summary>
public class PropsTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void ComponentPropsGiveTheirAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.Run()?.ToString());
    }

    [Fact]
    public void DelegateChecksSurviveRecycledTypeIds()
    {
        // Leave holes in the process-wide type registry before the handler checks are compiled.
        var warmup = string.Join("\n", Enumerable.Range(0, 256)
            .Select(i => $"class C{i} {{ public x = 2; }} const a{i} = new C{i}();"));
        using (ASLScript previous = ASLScript.Forge(warmup))
        {
            previous.Run();
        }

        (string expected, string source) = Cases["p07_a_handler_union_takes_the_member_it_fits"];
        using ASLScript script = ASLScript.Forge(source);
        Assert.Equal(expected, script.Run()?.ToString());
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["p03_component_props_keep_plain_null_results"] = ("false true", """
            import { Tag, Components } from React;
            function Hidden(n: int): Tag { return null; }
            return "" + (<Hidden n={1} /> == null) + " " + (Components.render(<Hidden n={1} />) == null);
            """),
        ["p04_function_value_components_keep_props"] = ("value 1", """
            import { Tag, Hooks, Fiber, Components } from React;
            type Render = (title: string) => Tag;
            const Card: Render = (title: string) => new Tag("text", "").prop("value", title);
            Hooks.begin(new Fiber("parent", "", null, null));
            const tag = <Card title="value" />;
            Hooks.end();
            return tag.get("title") + " " + Components.render(tag).count();
            """),
        ["p01_component_tags_keep_the_values_passed_once"] = ("5 1 title 1 true true A1 key", """
            import { Tag, Hooks, Fiber, Components } from React;
            import { Text } from React.Native;
            let calls = 0;
            function next(): int { calls++; return calls; }
            function Card(title: string, n: int, data: any, onTap: Action, children: any[]): Tag {
                return new Tag("text", "").prop("value", title + n);
            }
            const data = { name: "kept" };
            const handler = () => { };
            Hooks.begin(new Fiber("parent", "", null, null));
            const tag = <Card title="A" n={next()} data={data} onTap={handler} key="key"><Text>kid</Text></Card>;
            Hooks.end();
            return tag.count() + " " + calls + " " + tag.nameAt(0) + " " + tag.get("n")
                + " " + (tag.get("data") == data) + " " + (tag.get("onTap") == handler)
                + " " + Components.render(tag).get("value") + " " + tag.key;
            """),
        ["p02_component_props_keep_source_order_and_typed_callbacks"] = ("nkeytitle 4 yes 7 true", """
            import { Tag, Hooks, Fiber, Components } from React;
            let order = "";
            function text(label: string): string { order += label; return label; }
            function number(): int { order += "n"; return 4; }
            type Props = { title: string, n: int, callback: (x: int) => int, missing?: string };
            function Card({ title, n, callback, missing }: Props): Tag {
                return new Tag("text", "").prop("value", callback(n));
            }
            Hooks.begin(new Fiber("parent", "", null, null));
            const tag: any = <Card n={number()} key={text("key")} title={text("title")} callback={x => x + 3} missing={null} />;
            Hooks.end();
            return order + " " + tag.get("n") + " " + (tag.get("title") == "title" ? "yes" : "no")
                + " " + Components.render(tag).get("value") + " " + (tag.get("missing") == null);
            """),
        ["p05_object_types_made_of_others"] = ("5 9 hi b=2 | 4 3 none b=9 | 2 x 1 | tapped=7", """
            type Base = { a?: int, b?: string, "aria-label"?: string, onTap?: (n: int) => void };
            type Props = Omit<Base, "b"> & { c?: int, b?: int };
            type Both = Base & { a: int };
            type OnlyA = Required<Pick<Base, "a" | "b">>;
            type Loose = Partial<OnlyA>;
            function take({ a = 1, c = 3, "aria-label": label = "none", ...rest }: Props): string {
                if (rest.onTap != null) { rest.onTap(7); }
                return $"{a} {c} {label} b={rest.b}";
            }
            let tapped = 0;
            const p: Props = { a: 4, b: 9 };
            const both: Both = { a: 2 };
            const only: OnlyA = { a: 1, b: "x" };
            const loose: Loose = {};
            return take({ a: 5, c: 9, "aria-label": "hi", b: 2, onTap: n => { tapped = n; } }) + " | " + take(p)
                + " | " + both.a + " " + only.b + " " + only.a + (loose.a == null ? "" : "!") + " | tapped=" + tapped;
            """),
        ["p07_a_handler_union_takes_the_member_it_fits"] = ("new old old old new new | press@1.0,20.0:press zero w=30.0 old=30", """
            import { Events, LayoutChangeEvent, GestureResponderEvent } from React;
            function which(h: Events.LayoutHandler | Events.HandlerOf): string {
                if (h is Events.LayoutHandler) { return "new"; }
                if (h is Events.HandlerOf) { return "old"; }
                return "?";
            }
            const named: Events.HandlerOf = e => { };
            const kinds = which(e => { }) + " " + which((e: any) => { }) + " " + which(e => { const w: double = e.layout.width; })
                + " " + which(named) + " " + which((e: LayoutChangeEvent) => { }) + " " + which(() => { });
            let seen = "";
            const press: Events.GestureHandler = (e: GestureResponderEvent) => { seen += "press@" + e.nativeEvent.locationX + "," + e.nativeEvent.pageY + ":" + e.type + " "; };
            const zero: Events.GestureHandler = () => { seen += "zero "; };
            const laid: Events.LayoutHandler = e => { seen += "w=" + e.nativeEvent.layout.width + " "; };
            const old: Events.HandlerOf = e => { seen += "old=" + e.layout.width; };
            const box = "{\"layout\":{\"x\":0,\"y\":0,\"width\":30,\"height\":5}}";
            Events.deliver(press, "onPress", 4, JSON.parse("{\"x\":10,\"y\":20,\"localX\":1,\"localY\":2}"));
            Events.deliver(zero, "onPress", 4, JSON.parse("{}"));
            Events.deliver(laid, "onLayout", 4, JSON.parse(box));
            Events.deliver(old, "onLayout", 4, JSON.parse(box));
            return kinds + " | " + seen;
            """),
        ["p08_react_natives_props_by_their_names"] = ("{\"opacity\":1} {\"opacity\":0.5} true true true box-none true true", """
            import { Events, GestureResponderEvent } from React;
            import { View, Pressable, TouchableOpacity, TouchableWithoutFeedback, Button } from React.Native;
            function keep<T>(f: T): T { return f; }
            const tapped = keep((e: GestureResponderEvent) => { const x: double = e.nativeEvent.locationX; });
            const plain: Events.Handler = () => { };
            const on = false;
            const a = <Pressable onPress={tapped} onFocus={plain} testID="p" accessibilityRole="button" aria-label="Buy"
                style={state => ({ opacity: state.pressed ? 0.5 : 1.0 })} />;
            const b = <View onLayout={e => { const w: double = e.nativeEvent.layout.width; }} pointerEvents={on ? "auto" : "box-none"}
                onTouchStart={e => { const y: double = e.nativeEvent.pageY; }} hitSlop={10} nativeID="v" />;
            const c = <TouchableOpacity onPress={plain} delayPressIn={0} />;
            const d = <TouchableWithoutFeedback onPress={e => { }} touchSoundDisabled={true} />;
            const f = <Button title="ok" onPress={plain} testID="b" />;
            return JSON.stringify(a.get("style")) + " " + JSON.stringify(a.get("pressedStyle")) + " " + (a.get("onPress") is Events.GestureHandler)
                + " " + (b.get("onLayout") is Events.LayoutHandler) + " " + Events.isHandler(b.get("onTouchStart")) + " " + b.get("pointerEvents")
                + " " + Events.isHandler(c.get("onPress")) + " " + Events.isHandler(f.get("onPress"));
            """),
        ["p10_pixel_art_reuses_image_props"] = ("image true image true ui/atlas/night cover simple #72abff 64 true", """
            import { Components, Events } from React;
            import { Image } from React.Native;
            import { PixelatedImage } from React.PixelArt;
            const plain = <Image source="ui/atlas/night" />;
            const art = Components.render(<PixelatedImage source={{ uri: "ui/atlas/night" }} resizeMode="cover" imageType="simple"
                tintColor="#72abff" style={{ width: 64 }} onLayout={e => { }} />);
            return plain.type + " " + (plain.get("pixelated") == null) + " " + art.type + " " + art.get("pixelated")
                + " " + art.get("source") + " " + art.get("resizeMode") + " " + art.get("imageType")
                + " " + art.get("tintColor") + " " + art.get("style").width + " " + Events.isHandler(art.get("onLayout"));
            """),
        ["p09_an_any_parameter_takes_react_natives_events"] = ("text a.png b.png true true true |p3.0 sgo tgo y40.0 old", """
            import { Events } from React;
            import { Text, TextInput, Image, ScrollView, View } from React.Native;
            let seen = "";
            const a = <Text onPress={(e: any) => { seen = seen + "p" + e.nativeEvent.pageX; }}>hi</Text>;
            const b = <TextInput onSubmitEditing={e => { seen = seen + " s" + e.nativeEvent.text; }} />;
            const c = <TextInput onSubmitEditing={(text: string) => { seen = seen + " t" + text; }} />;
            const f = <Image source={{ uri: "a.png" }} />;
            const g = <Image source="b.png" />;
            const h = <ScrollView onScroll={e => { seen = seen + " y" + e.nativeEvent.contentOffset.y; }} />;
            const i = <View onLayout={(e: any) => { seen = seen + (e.nativeEvent == null ? " old" : " new"); }} />;
            Events.deliver(a.get("onPress"), "onPress", 0, { x: 3, y: 2 });
            Events.deliver(b.get("onSubmitEditing"), "onSubmitEditing", 0, { text: "go" });
            Events.deliver(c.get("onSubmitEditing"), "onSubmitEditing", 0, { text: "go" });
            Events.deliver(h.get("onScroll"), "onScroll", 0, { contentOffset: { x: 0, y: 40 } });
            Events.deliver(i.get("onLayout"), "onLayout", 0, { x: 0, y: 0, width: 5, height: 5 });
            return a.type + " " + f.get("source") + " " + g.get("source") + " " + (a.get("onPress") is Events.GestureHandler)
                + " " + (b.get("onSubmitEditing") is Events.TextInputSubmitEditingHandler) + " " + (c.get("onSubmitEditing") is Events.TextHandler)
                + " |" + seen;
            """),
        ["p06_jsx_spreads_merge_in_the_order_written"] = ("a/0/hi/{\"hitSlop\":2} | after/0//{\"hitSlop\":3} | from/0//{\"hitSlop\":3} | o/9/lab/{} | o/0//{}", """
            import { Tag, Hooks, Fiber, Components } from React;
            type InnerProps = { title?: string, n?: int, "aria-label"?: string, hitSlop?: int };
            type OuterProps = InnerProps & { extra?: string };
            function Inner({ title = "t", n = 0, "aria-label": label = "", ...rest }: InnerProps): Tag {
                return new Tag("text", "").prop("value", $"{title}/{n}/{label}/{JSON.stringify(rest)}");
            }
            function Outer({ extra = "", ...rest }: OuterProps): Tag { return <Inner {...rest} n={9} />; }
            function Plain({ title = "t" }: InnerProps): Tag { return new Tag("text", "").prop("value", title + "/0//{}"); }
            function show(tag: any): string { return Components.render(tag).get("value"); }
            function deep(tag: any): string { return Components.render(Components.render(tag)).get("value"); }
            Hooks.begin(new Fiber("parent", "", null, null));
            const p: InnerProps = { title: "from", hitSlop: 3 };
            const o: OuterProps = { title: "o", extra: "dropped" };
            const a: any = <Inner title="a" aria-label="hi" hitSlop={2} />;
            const b: any = <Inner {...p} title="after" />;
            const c: any = <Inner title="before" {...p} />;
            const d: any = <Outer title="o" extra="x" aria-label="lab" data-id="7" />;
            const e: any = <Plain {...o} />;
            Hooks.end();
            return show(a) + " | " + show(b) + " | " + show(c) + " | " + deep(d) + " | " + show(e);
            """),
    };

    [Theory]
    [InlineData("""
        type A = { a: int }; type B = A & { a: string };
        """, "nothing is both (Omit it from one)")]
    [InlineData("""
        type A = { a?: int }; type B = Pick<A, "a" | "z">; type C = Omit<A, "z">;
        const b: B = {};
        """, "has no field 'z'")]
    [InlineData("""
        import { Tag } from React;
        type P = { title?: string };
        function Card({ title = "" }: P): Tag { return null; }
        const given: any = { title: "x" };
        const tag = <Card {...given} />;
        """, "a spread is of an object type")]
    [InlineData("""
        import { Tag } from React;
        type P = { title: string };
        function Card({ title }: P): Tag { return null; }
        const p: P = { title: "x" };
        const tag = <Card title="y" {...p} />;
        """, "'title' is specified more than once")]
    [InlineData("""
        type P = { a?: int, b?: int };
        function f({ ...rest, a = 1 }: P): int { return a; }
        """, "the rest ('...') is the last of destructured props")]
    public void ObjectTypesAndSpreadsReportTheirMistakes(string source, string error)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source + "return 0;"));
        Assert.Contains(error, failed.Message, StringComparison.Ordinal);
    }

    private const string Card = """
        type CardProps = { label: string, width?: int };
        function card({ label, width = 3 }: CardProps): string { return label + ":" + width; }
        """;

    [Fact]
    public void PropsAreGivenByNameAndTheOptionalOnesMayBeLeftOut()
    {
        using ASLScript script = ASLScript.Forge(Card + """
            return card({ label: "a" }) + " " + card({ width: 5, label: "b" });
            """);
        Assert.Equal("a:3 b:5", script.Run());
    }

    [Fact]
    public void APropTheTypeNeedsCannotBeLeftOut()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(Card + """
            return card({ width: 2 });
            """));
        Assert.Contains("'label' is needed and not given", failed.Message, StringComparison.Ordinal);
        Assert.Contains("card({ label: string, width?: int })", failed.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void ChildrenGoIntoAPropOfAnyType()
    {
        // An element's children into `children?: any` once reached the generator with no type and crashed it
        using ASLScript script = ASLScript.Forge("""
            import { Tag } from React;
            import { View, Text } from React.Native;
            type PanelProps = { title: string, children?: any };
            function Panel({ title, children }: PanelProps): Tag { return <View><Text>{title}</Text>{children}</View>; }
            function Screen(): Tag { return <Panel title="Bag"><Text>one</Text><Text>two</Text></Panel>; }
            return 1;
            """);
        Assert.Equal(1, script.Run());
    }

    [Fact]
    public void AMistakeInAScriptsOwnVariableIsReportedOnce()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(Card + """
            const wrong = card({ labl: "x" });
            return 0;
            """));
        Assert.Single(failed.Errors);
        Assert.Contains("no named parameter 'labl'", failed.Message, StringComparison.Ordinal);
    }
}
