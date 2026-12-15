namespace ASL.Tests.Library;

/// <summary>Reanimated as a script sees it: shared values moved natively (timing, spring, decay, and sequence, delay,
/// repeat, clamp around them) with their callbacks, and animated styles and props that reach the host as numbers with no
/// render. The test is the host: it steps the frames and reads the commits.</summary>
public class ReanimatedTests
{
    private const string Engine = """
module Engine
{
    import { makeMutable, withTiming, withSpring, withDecay, withSequence, withDelay, withRepeat, withClamp, cancelAnimation,
        Easing, Runtime, interpolate, interpolateColor, Extrapolation, ReduceMotion } from Reanimated;
    import { AccessibilityInfo } from React.Native;

    public class Program
    {
        public static log: string = "";

        static function add(s: string) { Program.log = Program.log + s + "\n"; }

        static function frames(n: int, seconds: double) { for (let i = 0; i < n; i++) { Runtime.frame(seconds); } }

        public static function run(): string
        {
            const x = makeMutable(0.0);
            x.set(withTiming(100.0, { duration: 100.0, easing: Easing.linear }, finished => { Program.add($"timing {finished}"); }));
            Program.frames(2, 0.025);
            Program.add($"half {x.value}");
            Program.frames(3, 0.025);
            Program.add($"end {x.value} moving {x.isAnimating()}");

            x.set(withSpring(0.0, { stiffness: 300.0, damping: 20.0, mass: 1.0 }, finished => { Program.add($"spring {finished}"); }));
            Program.frames(120, 1.0 / 60.0);
            Program.add($"rest {x.value}");

            x.set(withDecay({ velocity: 1000.0, clamp: [0.0, 50.0] }));
            Program.frames(60, 1.0 / 60.0);
            Program.add($"decay {x.value}");

            x.value = 0.0;
            x.set(withSequence(withTiming(10.0, { duration: 50.0, easing: Easing.linear }), withDelay(50.0, withTiming(20.0, { duration: 50.0, easing: Easing.linear }))));
            Program.frames(2, 0.05);
            Program.add($"sequence {x.value}");
            Program.frames(2, 0.05);
            Program.add($"sequence {x.value}");

            x.value = 0.0;
            x.set(withRepeat(withTiming(10.0, { duration: 100.0, easing: Easing.linear }), 3, true, finished => { Program.add($"repeat {finished}"); }));
            Program.frames(1, 0.1);
            Program.add($"there {x.value}");
            Program.frames(1, 0.1);
            Program.add($"back {x.value}");
            Program.frames(2, 0.1);
            Program.add($"repeated {x.value}");

            x.value = 0.0;
            x.set(withClamp({ max: 5.0 }, withTiming(10.0, { duration: 100.0 })));
            Program.frames(10, 0.02);
            Program.add($"clamped {x.value}");

            x.value = 0.0;
            x.set(withTiming(100.0, { duration: 1000.0 }, finished => { Program.add($"cancelled {finished}"); }));
            Program.frames(1, 0.1);
            cancelAnimation(x);
            const held = x.value;
            Program.frames(2, 0.1);
            Program.add($"held {held == x.value && held > 0.0}");

            x.set(withTiming(50.0, { duration: 1000.0 }, finished => { Program.add($"interrupted {finished}"); }));
            Program.frames(1, 0.1);
            x.value = 7.0;
            Program.frames(1, 0.1);
            Program.add($"set {x.value}");

            AccessibilityInfo.set(false, true, false, false);
            x.set(withTiming(40.0, { duration: 1000.0 }));
            Program.frames(1, 0.016);
            Program.add($"reduced {x.value}");
            x.set(withTiming(80.0, { duration: 1000.0, reduceMotion: ReduceMotion.Never }));
            Program.frames(1, 0.1);
            Program.add($"never {x.value < 80.0}");
            AccessibilityInfo.set(false, false, false, false);

            Program.add($"interpolate {interpolate(0.5, [0.0, 1.0], [10.0, 20.0])} {interpolate(2.0, [0.0, 1.0], [10.0, 20.0], Extrapolation.CLAMP)} {interpolate(-1.0, [0.0, 1.0, 2.0], [0.0, 10.0, 0.0], { extrapolateLeft: Extrapolation.IDENTITY })}");
            Program.add("colour " + interpolateColor(1.0, [0.0, 1.0], ["#000000", "#ff0000"]) + " " + interpolateColor(0.0, [0.0, 1.0], ["red", "blue"], "HSV"));
            x.dispose();
            return Program.log;
        }
    }
}
""";

    [Fact]
    public void ValuesMoveNatively()
    {
        using ASLScript script = ASLScript.Forge(Engine, new ASLOptions { FileName = "engine.asl" });
        string log = script.Call<string>("Engine.Program.run").ReplaceLineEndings("\n");
        Assert.Contains("half 50.0\n", log);
        Assert.Contains("timing true\nend 100.0 moving false\n", log);
        Assert.Contains("spring true\nrest 0.0\n", log);
        Assert.Contains("decay 50.0\n", log);
        Assert.Contains("sequence 10.0\nsequence 20.0\n", log);
        Assert.Contains("there 10.0\nback 0.0\n", log);
        Assert.Contains("repeat true\nrepeated 10.0\n", log);
        Assert.Contains("clamped 5.0\n", log);
        Assert.Contains("cancelled false\nheld true\n", log);
        Assert.Contains("interrupted false\nset 7.0\n", log);
        Assert.Contains("reduced 40.0\nnever true\n", log);
        Assert.Contains("interpolate 15.0 20.0 -1.0\n", log);
        Assert.Contains("colour rgba(255, 0, 0, 1.0) rgba(255, 0, 0, 1.0)\n", log);
    }

    private const string Styles = """
module Styles
{
    import { Tag, Screens } from React;
    import { View, Text } from React.Native;
    import { useSharedValue, useAnimatedStyle, useAnimatedProps, useDerivedValue, useAnimatedReaction, withTiming, Easing,
        Runtime, SharedValue, Animated, FadeInUp, LinearTransition, makeMutable, interpolateColor } from Reanimated;

    public class Probe
    {
        public static offset: SharedValue = null;
        public static renders: int = 0;
        public static reacted: string = "";
    }

    public function Card(): Tag
    {
        Probe.renders = Probe.renders + 1;
        const offset = useSharedValue(0.0);
        Probe.offset = offset;
        const doubled = useDerivedValue(() => offset.value * 2.0);
        useAnimatedReaction(() => doubled.value > 50.0, (past, was) => { Probe.reacted = Probe.reacted + $"{past}<{was}>;"; });
        const moving = useAnimatedStyle(() => ({
            opacity: 1.0 - offset.value / 200.0,
            transform: [{ translateX: offset.value }, { rotate: $"{offset.value}deg" }],
            width: 100.0 + doubled.value,
            backgroundColor: interpolateColor(offset.value, [0.0, 100.0], ["#000000", "#ffffff"]),
        }));
        const label = useAnimatedProps(() => ({ text: $"at {offset.value}" }));
        return <View>
            <View style={[{ height: 10 }, moving]} />
            <Animated.Text animatedProps={label} />
            <Animated.View style={{ opacity: offset, transform: [{ scale: offset }, { translateY: 3 }] }} entering={FadeInUp.duration(250.0)} layout={LinearTransition} />
        </View>;
    }

    public class Program
    {
        public static function show() { Screens.present("card", <Card />, { layer: "screen", transition: "none" }); }

        public static function take(): string
        {
            if (!Screens.take("card")) { return ""; }
            const ops = Screens.ops();
            const strings = Screens.strings();
            let made = "";
            for (let i = 0; i + 3 < ops.length; i = i + 4)
            {
                const op = ops[i];
                if (op == 9L) { made = made + $"animated {ops[i + 1]} {ops[i + 2]} {Runtime.number(ops[i + 3])}\n"; }
                else if (op == 10L) { made = made + $"bound {ops[i + 1]} {ops[i + 2]} {ops[i + 3]}\n"; }
                else if (op == 4L || op == 5L || op == 6L) { made = made + $"{op} {ops[i + 1]} {strings[(int)ops[i + 2]]}={strings[(int)ops[i + 3]]}\n"; }
            }
            return made;
        }

        public static function move()
        {
            Probe.offset.set(withTiming(100.0, { duration: 100.0, easing: Easing.linear }));
        }

        public static function frame(seconds: double) { Runtime.frame(seconds); }
        public static function renders(): int { return Probe.renders; }
        public static function reacted(): string { return Probe.reacted; }
    }
}
""";

    [Fact]
    public void AnimatedStylesReachTheHostAsNumbersWithNoRender()
    {
        using ASLScript script = ASLScript.Forge(Styles, new ASLOptions { FileName = "styles.asl" });
        script.Call("Styles.Program.show");
        string first = script.Call<string>("Styles.Program.take").ReplaceLineEndings("\n");

        // The first commit: the style's numbers as motion channels (opacity 0, translateX 1, rotate 6), the rest as entries
        Assert.Contains(" 0 1.0\n", first);
        Assert.Contains(" 1 0.0\n", first);
        Assert.Contains(" 6 0.0\n", first);
        Assert.Contains("5 ", first);
        Assert.Contains("width=100", first);
        Assert.Contains("backgroundColor=rgba(0, 0, 0, 1.0)", first);
        Assert.Contains("value=at 0.0", first);
        // Shared values right in a style: opacity and scale bound to the value natively, translateY a plain style
        var bound = System.Text.RegularExpressions.Regex.Matches(first, @"bound (\d+) (\d+) (\d+)\n");
        Assert.Equal(2, bound.Count);
        Assert.Equal("0", bound[0].Groups[2].Value);
        Assert.Equal("3", bound[1].Groups[2].Value);
        int shared = int.Parse(bound[0].Groups[3].Value);
        Assert.Contains("style={\"transform\":[{\"translateY\":3}]}", first.Replace("5 " + bound[0].Groups[1].Value + " transform=", "style={\"transform\":").Replace("}]\n", "}]}\n"));
        // Reanimated's FadeInUp: opacity from 0 and translateY from -25, each a timing of 250 ms back to rest
        Assert.Contains("enter={\"tracks\":[{\"c\":\"opacity\",\"from\":0,\"move\":{\"k\":\"timing\",\"to\":1,\"duration\":250,", first);
        Assert.Contains("{\"c\":\"translateY\",\"from\":-25,", first);
        // LinearTransition: both translations from where it was drawn (no start: the host's move) back to 0
        Assert.Contains("layout={\"tracks\":[{\"c\":\"translateX\",\"move\":{\"k\":\"timing\",\"to\":0", first);
        int renders = script.Call<int>("Styles.Program.renders");

        script.Call("Styles.Program.move");
        script.Call("Styles.Program.frame", 0.05);
        string half = script.Call<string>("Styles.Program.take").ReplaceLineEndings("\n");
        Assert.Contains(" 1 50.0\n", half);
        Assert.Contains(" 0 0.75\n", half);
        Assert.Contains(" 6 50.0\n", half);
        Assert.Contains("width=200", half);
        Assert.Contains("value=at 50.0", half);
        // The host reads the bound value natively; nothing about it is in the commit
        Assert.Equal(50.0, script.SharedValue(shared), 6);
        Assert.DoesNotContain("bound", half);

        script.Call("Styles.Program.frame", 0.05);
        string end = script.Call<string>("Styles.Program.take").ReplaceLineEndings("\n");
        Assert.Contains(" 1 100.0\n", end);
        Assert.Contains("width=300", end);
        Assert.Contains("backgroundColor=rgba(255, 255, 255, 1.0)", end);

        // Nothing moved: nothing to tell
        script.Call("Styles.Program.frame", 0.05);
        Assert.Equal("", script.Call<string>("Styles.Program.take"));

        // It never rendered again, and the reaction saw the derived value cross 50
        Assert.Equal(renders, script.Call<int>("Styles.Program.renders"));
        Assert.Equal("false<null>;true<false>;", script.Call<string>("Styles.Program.reacted"));
    }

    private const string Refs = """
module Refs
{
    import { Tag, Screens } from React;
    import { View, Text } from React.Native;
    import { Animated, useAnimatedRef, useScrollViewOffset, useAnimatedScrollHandler, useSharedValue, measure, scrollTo,
        Runtime, AnimatedRef, SharedValue } from Reanimated;

    public class Probe
    {
        public static list: AnimatedRef = null;
        public static box: AnimatedRef = null;
        public static offset: SharedValue = null;
        public static handled: SharedValue = null;
    }

    public function Screen(): Tag
    {
        const list = useAnimatedRef();
        const box = useAnimatedRef();
        Probe.list = list;
        Probe.box = box;
        Probe.offset = useScrollViewOffset(list);
        const handled = useSharedValue(0.0);
        Probe.handled = handled;
        const onScroll = useAnimatedScrollHandler(e => { handled.value = e.contentOffset.y * 2.0; });
        return <View>
            <Animated.View ref={box} />
            <Animated.ScrollView ref={list} onScroll={onScroll}><Text>x</Text></Animated.ScrollView>
        </View>;
    }

    public class Program
    {
        public static function show() { Screens.present("refs", <Screen />, { layer: "screen", transition: "none" }); }

        // The elements that listen for scrolling and for layout, from the first commit
        public static function listeners(): string
        {
            Screens.take("refs");
            const ops = Screens.ops();
            const strings = Screens.strings();
            let made = "";
            for (let i = 0; i + 3 < ops.length; i = i + 4)
            {
                if (ops[i] == 7L) { made = made + $"{strings[(int)ops[i + 2]]}={ops[i + 1]};"; }
            }
            return made;
        }

        public static function fire(id: int, event: string, json: string): bool { return Screens.fire("refs", id, event, json); }

        public static function state(): string
        {
            const where = measure(Probe.box);
            const at = where == null ? "none" : $"{where.x},{where.y},{where.width},{where.height},{where.pageX},{where.pageY}";
            return $"{Probe.offset.value} {Probe.handled.value} {at}";
        }

        public static function scroll(): string
        {
            scrollTo(Probe.list, 0.0, 120.0, true);
            Screens.take("refs");
            const ops = Screens.ops();
            const strings = Screens.strings();
            for (let i = 0; i + 3 < ops.length; i = i + 4)
            {
                if (ops[i] == 4L && strings[(int)ops[i + 2]] == "scrollTo") { return $"{ops[i + 1]} {strings[(int)ops[i + 3]]}"; }
            }
            return "";
        }
    }
}
""";

    [Fact]
    public void RefsMeasureScrollAndFollowScrolling()
    {
        using ASLScript script = ASLScript.Forge(Refs, new ASLOptions { FileName = "refs.asl" });
        script.Call("Refs.Program.show");
        var listeners = script.Call<string>("Refs.Program.listeners").Split(';', StringSplitOptions.RemoveEmptyEntries)
            .Select(pair => pair.Split('=')).ToDictionary(pair => pair[0], pair => int.Parse(pair[1]));
        Assert.Equal("0.0 0.0 none", script.Call<string>("Refs.Program.state"));

        // The host says where the view is and that the list scrolled
        Assert.True(script.Call<bool>("Refs.Program.fire", listeners["onLayout"], "onLayout",
            "{\"layout\":{\"x\":4,\"y\":8,\"width\":100,\"height\":50},\"pageX\":14,\"pageY\":18}"));
        Assert.True(script.Call<bool>("Refs.Program.fire", listeners["onScroll"], "onScroll",
            "{\"contentOffset\":{\"x\":0,\"y\":42.5},\"contentSize\":{\"width\":100,\"height\":900},\"layoutMeasurement\":{\"width\":100,\"height\":300}}"));
        Assert.Equal("42.5 85.0 4.0,8.0,100.0,50.0,14.0,18.0", script.Call<string>("Refs.Program.state"));

        // scrollTo tells the list's element
        Assert.Equal($"{listeners["onScroll"]} {{\"x\":0,\"y\":120,\"animated\":true}}", script.Call<string>("Refs.Program.scroll"));
    }
}
