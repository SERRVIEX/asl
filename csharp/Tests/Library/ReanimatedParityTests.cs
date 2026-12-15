namespace ASL.Tests.Library;

/// <summary>
/// Reanimated as Reanimated 4.1 does it: springs and decays frame for frame as its own maths moves them (the expected
/// numbers are its formulas run at 60 frames a second), shared values of any kind, its colour spaces, its layout
/// animation presets and modifiers, Keyframe, LayoutAnimationConfig, CSS animations and transitions, and custom animations.
/// </summary>
public class ReanimatedParityTests
{
    private const string Motion = """
module Motion
{
    import { makeMutable, withSpring, withDecay, withTiming, withSequence, Runtime, Animation, Easing, interpolateColor,
        isSharedValue, cancelAnimation, defineAnimation, startMapper, stopMapper, Mapper } from Reanimated;

    public class Program
    {
        static function trace(name: string, animation: Animation): string
        {
            const x = makeMutable(0.0);
            x.set(animation);
            let line = name;
            for (let f = 1; f <= 400; f++)
            {
                Runtime.frame(1.0 / 60.0);
                if (!x.isAnimating()) { line = line + $" {f}:{x.value:F3}"; break; }
                if (f % 10 == 0) { line = line + $" {f}:{x.value:F3}"; }
            }
            x.dispose();
            return line + "\n";
        }

        public static function springs(): string
        {
            return Program.trace("default", withSpring(100.0))
                + Program.trace("bouncy", withSpring(100.0, { stiffness: 180.0, damping: 8.0, mass: 1.0 }))
                + Program.trace("duration", withSpring(100.0, { duration: 800.0, dampingRatio: 0.5 }))
                + Program.trace("free", withDecay({ velocity: 1000.0 }))
                + Program.trace("clamp", withDecay({ velocity: 1000.0, clamp: [0.0, 50.0] }))
                + Program.trace("rubber", withDecay({ velocity: 2000.0, clamp: [0.0, 50.0], rubberBandEffect: true }));
        }

        public static function values(): string
        {
            let log = "";
            const flag = makeMutable(false);
            flag.value = true;
            log = log + $"bool {flag.value} {isSharedValue(flag)}\n";

            const tint = makeMutable("#000000");
            let reads = 0;
            const reader = new Mapper(() => { const t = tint.value; reads = reads + 1; });
            reader.run();
            tint.set(withTiming("#ffffff", { duration: 100.0, easing: Easing.linear }));
            for (let i = 0; i < 3; i++) { Runtime.frame(1.0 / 60.0); }
            log = log + $"tint {tint.value} {tint.isAnimating()} {reads > 3}\n";
            for (let i = 0; i < 10; i++) { Runtime.frame(1.0 / 60.0); }
            log = log + $"tint {tint.value}\n";

            const point = makeMutable({ x: 0.0, y: 0.0 });
            point.set(withSpring({ x: 100.0, y: -50.0 }));
            for (let i = 0; i < 120; i++) { Runtime.frame(1.0 / 60.0); }
            log = log + $"point {point.value.x} {point.value.y}\n";

            const turn = makeMutable("0deg");
            turn.set(withSequence(withTiming("90deg", { duration: 50.0 }), withTiming("45deg", { duration: 50.0 })));
            for (let i = 0; i < 30; i++) { Runtime.frame(1.0 / 60.0); }
            log = log + $"turn {turn.value}\n";

            tint.set(withTiming("#ff0000", { duration: 1000.0 }, finished => { log = log + $"stopped {finished}\n"; }));
            Runtime.frame(1.0 / 60.0);
            cancelAnimation(tint);
            Runtime.frame(1.0 / 60.0);

            const custom = makeMutable(10.0);
            custom.set(defineAnimation(0.0, () => ({
                onStart: (a: any, value: double, now: double, previous: any) => { a.from = value; a.start = now; },
                onFrame: (a: any, now: double) => { a.current = (double)a.from + (now - (double)a.start); return now - (double)a.start >= 100.0; },
            })));
            Runtime.frame(0.05);
            log = log + $"custom {custom.value:F0} {custom.isAnimating()}\n";
            Runtime.frame(0.06);
            log = log + $"custom {custom.isAnimating()}\n";

            const source = makeMutable(1.0);
            let mapped = 0.0;
            const id = startMapper(() => { mapped = source.value * 3.0; });
            source.value = 2.0;
            stopMapper(id);
            source.value = 5.0;
            log = log + $"mapper {mapped}\n";
            return log;
        }

        public static function colours(): string
        {
            return interpolateColor(0.5, [0.0, 1.0], ["red", "blue"]) + " " + interpolateColor(0.5, [0.0, 1.0], ["red", "blue"], "HSV")
                + " " + interpolateColor(0.5, [0.0, 1.0], ["red", "blue"], "LAB") + " " + interpolateColor(0.5, [0.0, 1.0], ["red", "transparent"])
                + " " + interpolateColor(0.5, [0.0, 1.0], ["#000000", "#ffffff"], "RGB", { gamma: 1.0 });
        }
    }
}
""";

    [Fact]
    public void SpringsAndDecaysMoveFrameForFrameAsReanimatedsMaths()
    {
        using ASLScript script = ASLScript.Forge(Motion, new ASLOptions { FileName = "motion.asl" });
        string log = script.Call<string>("Motion.Program.springs").ReplaceLineEndings("\n");
        // Reanimated 4.1.6's spring and decay (its onStart and onFrame) at 60 frames a second, from 0 to 100
        Assert.Contains("default 10:71.270 20:95.957 30:99.530 40:99.950 50:100.000\n", log);
        Assert.Contains("bouncy 10:113.871 20:118.751 30:86.058 40:102.705 50:102.191 60:98.085 70:100.473 80:100.245 90:99.741 100:100.078 110:100.026 120:99.965 130:100.012 140:100.002 142:100.000\n", log);
        Assert.Contains("duration 10:115.724 20:97.749 30:100.274 40:99.978 50:99.998 59:100.000\n", log);
        Assert.Contains("free 10:155.146 20:263.744 30:318.700 40:338.802 50:344.115 60:345.130 64:345.222\n", log);
        Assert.Contains("clamp 4:50.000\n", log);
        Assert.Contains("rubber 10:280.099 20:303.948 30:149.899 40:50.000\n", log);
    }

    [Fact]
    public void SharedValuesOfAnyKindAnimateEachNumberNatively()
    {
        using ASLScript script = ASLScript.Forge(Motion, new ASLOptions { FileName = "motion.asl" });
        string log = script.Call<string>("Motion.Program.values").ReplaceLineEndings("\n");
        Assert.Contains("bool true true\n", log);
        // A colour mixed in linear light (gamma 2.2), as Reanimated animates one: half way is 186
        Assert.Contains("tint rgba(186, 186, 186, 1.0) true true\n", log);
        Assert.Contains("tint rgba(255, 255, 255, 1.0)\n", log);
        Assert.Contains("point 100.0 -50.0\n", log);
        Assert.Contains("turn 45deg\n", log);
        Assert.Contains("stopped false\n", log);
        Assert.Contains("custom 60 true\ncustom False\n".Replace("False", "false"), log);
        Assert.Contains("mapper 6.0\n", log);
    }

    [Fact]
    public void ColoursMixAsReanimatedsColourSpaces()
    {
        using ASLScript script = ASLScript.Forge(Motion, new ASLOptions { FileName = "motion.asl" });
        string mixed = script.Call<string>("Motion.Program.colours");
        // RGB in linear light; HSV the short way round the hue (through magenta); OKLab; transparent keeps red's colour
        Assert.Equal("rgba(186, 0, 186, 1.0) rgba(255, 0, 255, 1.0) rgba(146, 92, 167, 1.0) rgba(255, 0, 0, 0.5) rgba(128, 128, 128, 1.0)", mixed);
    }

    private const string Layouts = """
module Layouts
{
    import { FadeInUp, FadeOutLeft, BounceIn, SlideOutLeft, Keyframe, LinearTransition, JumpingTransition, FlipInXUp,
        ZoomInRotate, LightSpeedInRight, StretchInX, Easing, enableLayoutAnimations, ReduceMotion, combineTransition, FadeOut,
        ZoomIn } from Reanimated;

    public class Program
    {
        public static function specs(): string
        {
            const pop = new Keyframe({ from: { opacity: 0.0, transform: [{ rotate: "45deg" }] }, "30": { opacity: 0.5, easing: Easing.quad },
                to: { opacity: 1.0, transform: [{ rotate: "0deg" }] } }).duration(1000.0);
            let log = JSON.stringify(FadeInUp.duration(250.0).delay(40.0).spec()) + "\n"
                + JSON.stringify(FadeOutLeft.spec()) + "\n"
                + JSON.stringify(BounceIn.spec()) + "\n"
                + JSON.stringify(SlideOutLeft.springify().damping(14.0).spec()) + "\n"
                + JSON.stringify(pop.spec()) + "\n"
                + JSON.stringify(LinearTransition.springify().spec()) + "\n"
                + JSON.stringify(JumpingTransition.spec()) + "\n"
                + JSON.stringify(FlipInXUp.withInitialValues({ opacity: 0.5 }).withCallback(f => {}).spec()) + "\n"
                + JSON.stringify(ZoomInRotate.rotate("1").spec()) + "\n"
                + JSON.stringify(LightSpeedInRight.spec()) + "\n"
                + JSON.stringify(StretchInX.reduceMotion(ReduceMotion.Always).spec()) + "\n"
                + JSON.stringify(combineTransition(FadeOut, ZoomIn).spec()) + "\n";
            enableLayoutAnimations(false);
            log = log + JSON.stringify(FadeInUp.duration(100.0).spec()) + "\n";
            enableLayoutAnimations(true);
            return log;
        }
    }
}
""";

    [Fact]
    public void LayoutAnimationsAreReanimatedsPresetsAsTracks()
    {
        static string Q(string text) => text.Replace('\'', '"');
        using ASLScript script = ASLScript.Forge(Layouts, new ASLOptions { FileName = "layouts.asl" });
        string[] lines = script.Call<string>("Layouts.Program.specs").ReplaceLineEndings("\n").Split('\n');

        // FadeInUp comes from 25 above (Reanimated's), its delay around each animation
        Assert.Equal(Q("{'tracks':[{'c':'opacity','from':0,'move':{'k':'delay','delay':40,'reduceMotion':'system','animation':{'k':'timing','to':1,'duration':250}}},{'c':'translateY','from':-25,'move':{'k':'delay','delay':40,'reduceMotion':'system','animation':{'k':'timing','to':0,'duration':250}}}]}"), lines[0]);
        Assert.Contains(Q("{'c':'translateX','from':0,'move':{'k':'timing','to':-25"), lines[1]);
        // BounceIn: four timings over 600 ms (55%, 15%, 15%, 15%)
        Assert.Contains(Q("'animations':[{'k':'timing','to':1.2,'duration':330},{'k':'timing','to':0.9,'duration':90},{'k':'timing','to':1.1,'duration':90},{'k':'timing','to':1,'duration':90}]"), lines[2]);
        // SlideOutLeft: to min(-W, -W - x), worked out by the host; springified with its damping
        Assert.Contains(Q("'k':'spring','to':{'op':'min','a':[{'s':'W','k':-1},{'op':'+','a':[{'s':'W','k':-1},{'s':'x','k':-1}]}]},'damping':14"), lines[3]);
        // Keyframe: 30% of 1000 ms to 0.5 along quad, then linear; a property only in from and to goes straight
        Assert.Contains(Q("{'c':'opacity','from':0,'move':{'k':'sequence','animations':[{'k':'timing','to':0.5,'duration':300,'easing':'quad'},{'k':'timing','to':1,'duration':700,'easing':'linear'}]}}"), lines[4]);
        Assert.Contains(Q("{'c':'rotate','from':45,'move':{'k':'timing','to':0,'duration':1000,'easing':'linear"), lines[4]);
        Assert.Contains(Q("{'tracks':[{'c':'translateX','move':{'k':'spring','to':0"), lines[5]);
        // JumpingTransition: up past both places by the larger move, then bouncing down
        Assert.Contains(Q("'easing':{'f':'out','e':'exp'}"), lines[6]);
        Assert.Contains(Q("'easing':'bounce"), lines[6]);
        Assert.Contains(Q("{'op':'abs','a':[{'s':'dx','k':1}]}"), lines[6]);
        // withInitialValues over the preset's; withCallback kept as a callback id
        Assert.Contains(Q("{'c':'opacity','from':0.5}"), lines[7]);
        Assert.Contains(Q("{'c':'translateY','from':{'s':'h','k':-1}"), lines[7]);
        Assert.Matches("\"callback\":\\d+\\}$", lines[7]);
        // ZoomInRotate turns from the radians given
        Assert.Contains(Q("{'c':'rotate','from':57.29577951308232"), lines[8]);
        // LightSpeedInRight: in from the window's edge in 70% of the time, slanted -45 then 10, -5, 0
        Assert.Contains(Q("{'c':'skewX','from':-45,'move':{'k':'sequence','animations':[{'k':'timing','to':10,'duration':210}"), lines[9]);
        // Reduced motion: no animation (it is just there); layout animations off: none either
        Assert.Equal("null", lines[10]);
        Assert.Contains(Q("{'c':'translateX','move':{'k':'delay','delay':300,'animation':{'k':'timing','to':0,'duration':300}}}"), lines[11]);
        Assert.Equal("null", lines[12]);
    }

    private const string Screen = """
module Screen
{
    import { Tag, Screens } from React;
    import { useState } from React.Hooks;
    import { View } from React.Native;
    import { Animated, FadeIn, FadeOut, LayoutAnimationConfig, Runtime, css, linear, steps } from Reanimated;

    public class Probe
    {
        public static wide: (on: bool) => void = null;
        public static extra: (on: bool) => void = null;
        public static config: (on: bool) => void = null;
    }

    const fade = css.keyframes({ from: { opacity: 0.0 }, to: { opacity: 1.0 } });

    function Panel(): Tag
    {
        const wide = useState(false);
        const extra = useState(false);
        const config = useState(true);
        Probe.wide = on => wide.set(on);
        Probe.extra = on => extra.set(on);
        Probe.config = on => config.set(on);
        return <View>
            <Animated.View style={{ animationName: fade, animationDuration: "100ms", animationTimingFunction: "linear", animationFillMode: "forwards" }} />
            <Animated.View style={{ width: wide.value ? 200.0 : 100.0, transitionProperty: "width", transitionDuration: 100.0, transitionTimingFunction: "linear" }} />
            {config.value ? <LayoutAnimationConfig skipEntering skipExiting>
                <Animated.View key="first" entering={FadeIn} exiting={FadeOut} />
                {extra.value ? <Animated.View key="later" entering={FadeIn} exiting={FadeOut} /> : null}
            </LayoutAnimationConfig> : null}
        </View>;
    }

    public class Program
    {
        public static function show() { Screens.present("panel", <Panel />, { layer: "screen", transition: "none" }); }

        public static function take(): string
        {
            if (!Screens.take("panel")) { return ""; }
            const ops = Screens.ops();
            const strings = Screens.strings();
            let made = "";
            for (let i = 0; i + 3 < ops.length; i = i + 4)
            {
                const op = ops[i];
                if (op == 9L) { made = made + $"animated {ops[i + 1]} {ops[i + 2]} {Runtime.number(ops[i + 3]):F2}\n"; }
                else if (op == 2L) { made = made + $"remove {ops[i + 1]}\n"; }
                else if (op == 4L || op == 5L || op == 6L) { made = made + $"{op} {ops[i + 1]} {strings[(int)ops[i + 2]]}={strings[(int)ops[i + 3]]}\n"; }
            }
            return made;
        }

        public static function frame(seconds: double) { Runtime.frame(seconds); }
        public static function widen() { Probe.wide(true); }
        public static function addLater() { Probe.extra(true); }
        public static function closeConfig() { Probe.config(false); }
    }
}
""";

    [Fact]
    public void CSSAnimationsTransitionsAndLayoutAnimationConfig()
    {
        using ASLScript script = ASLScript.Forge(Screen, new ASLOptions { FileName = "screen.asl" });
        script.Call("Screen.Program.show");
        string first = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");

        // The keyframes' opacity starts at its first keyframe; the CSS keys never reach the element
        Assert.Contains(" 0 0.00\n", first);
        Assert.DoesNotContain("animationName", first);
        Assert.DoesNotContain("transitionProperty", first);
        // Children that come with a LayoutAnimationConfig that skips entering: no way in
        Assert.DoesNotContain("enter=", first);
        Assert.Contains("exit={\"tracks\"", first);

        script.Call("Screen.Program.frame", 0.05);
        string half = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");
        Assert.Contains(" 0 0.50\n", half);

        // A transitioned width: from where it is to the new value, along its timing
        script.Call("Screen.Program.widen");
        script.Call("Screen.Program.take");
        script.Call("Screen.Program.frame", 0.05);
        string widening = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");
        Assert.Contains("width=150", widening);
        script.Call("Screen.Program.frame", 0.06);
        string wide = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");
        Assert.Contains("width=200", wide);
        // Filled forwards: the animation's end (100 ms, reached while the width moved) stays
        Assert.Contains(" 0 1.00\n", widening + wide);
        script.Call("Screen.Program.frame", 0.1);
        Assert.DoesNotContain(" 0 0.", script.Call<string>("Screen.Program.take"));

        // A child that comes later on its own animates in
        script.Call("Screen.Program.addLater");
        string later = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");
        Assert.Contains("enter={\"tracks\"", later);

        // The config going: its children's ways out are taken away before they are
        script.Call("Screen.Program.closeConfig");
        string gone = script.Call<string>("Screen.Program.take").ReplaceLineEndings("\n");
        int cleared = gone.IndexOf("exit=null", StringComparison.Ordinal);
        int removed = gone.IndexOf("remove ", StringComparison.Ordinal);
        Assert.True(cleared >= 0 && removed > cleared, gone);
    }
}
