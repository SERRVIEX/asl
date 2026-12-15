namespace ASL.Tests.Library;

/// <summary>React Native's APIs as React Native has them: Platform, Dimensions, PixelRatio, Appearance and
/// useColorScheme, AppState, with the device the host reports.</summary>
public class ReactNativeTests
{
    private const string Source = """
module Example
{
    import { Tag, ScreenStack } from React;
    import { Platform, Dimensions, PixelRatio, Appearance, AppState, Device, useColorScheme, AppearancePreferences } from React.Native;
    import { SafeArea } from React.SafeArea;
    import { text } from React.Html;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public function Themed(): Tag
    {
        const scheme = useColorScheme();
        return <text value={"scheme " + scheme} />;
    }

    public class Program
    {
        public static function pick(): string
        {
            return Platform.select<string>({ ios: "ios value", android: "android value", default: "other value" });
        }

        public static function run(): string
        {
            Device.set("ios", "18.2", false, false, 3.0, 1.0, "light");
            Log.add("platform " + Platform.OS + " " + Platform.version + " pad=" + Platform.isPad + " " + Program.pick());
            Device.set("android", "35", false, false, 2.625, 1.0, "light");
            Log.add("platform " + Platform.OS + " " + Program.pick() + " native " + Platform.select<int>({ native: 1, default: 2 }));
            Device.set("windows", "11", false, false, 1.25, 1.0, "light");
            Log.add("platform " + Platform.OS + " " + Program.pick() + " native " + Platform.select<int>({ native: 1, default: 2 }));

            Device.set("ios", "18.2", false, false, 3.0, 1.0, "light");
            Log.add("pixels " + PixelRatio.get() + " " + PixelRatio.getPixelSizeForLayoutSize(10.5) + " " + PixelRatio.roundToNearestPixel(10.3) + " font " + PixelRatio.getFontScale());

            SafeArea.set(0.0, 0.0, 0.0, 0.0, 874.0, 402.0);
            let resized = 0;
            const watching = Dimensions.addEventListener("change", () => { resized++; });
            const window = Dimensions.get("window");
            Log.add("window " + window.width + "x" + window.height + " scale " + window.scale);
            SafeArea.set(0.0, 0.0, 0.0, 0.0, 402.0, 874.0);
            watching.remove();
            SafeArea.set(0.0, 0.0, 0.0, 0.0, 874.0, 402.0);
            Log.add("resized " + resized + " now " + Dimensions.get("screen").width);

            let heard = "";
            const listening = Appearance.addChangeListener((preferences: AppearancePreferences) => { heard = heard + preferences.colorScheme + " "; });
            const screen = new ScreenStack();
            screen.push("t", <Themed />);
            screen.update();
            Log.add(screen.describe() + " " + Appearance.getColorScheme());
            Device.set("ios", "18.2", false, false, 3.0, 1.0, "dark");
            screen.update();
            Log.add(screen.describe());
            Appearance.setColorScheme("light");
            screen.update();
            Log.add(screen.describe() + " (chosen over the system's dark)");
            Device.set("ios", "18.2", false, false, 3.0, 1.0, "dark");
            screen.update();
            Log.add(screen.describe() + " (still chosen)");
            Appearance.setColorScheme("unspecified");
            screen.update();
            Log.add(screen.describe() + " (the system's again)");
            listening.remove();
            Appearance.setColorScheme("light");
            Log.add("heard " + heard);

            let states = "";
            const appState = AppState.addEventListener("change", (state: string) => { states = states + state + " "; });
            Log.add("app " + AppState.currentState);
            Device.setAppState("inactive");
            Device.setAppState("inactive");
            Device.setAppState("background");
            Device.setAppState("active");
            appState.remove();
            Device.setAppState("inactive");
            Log.add("app states " + states + "now " + AppState.currentState);
            return Log.text;
        }
    }
}
""";

    private const string Expected = """
platform ios 18.2 pad=false ios value
platform android android value native 1
platform windows other value native 2
pixels 3.0 32 10.333333333333334 font 1.0
window 874.0x402.0 scale 3.0
resized 1 now 874.0
'scheme light' light
'scheme dark'
'scheme light' (chosen over the system's dark)
'scheme light' (still chosen)
'scheme dark' (the system's again)
heard dark light dark 
app active
app states inactive background active now inactive
""";

    // React Native's Easing.js and bezier.js run in Node give these, number for number
    [Fact]
    public void EasingGivesReactNativesNumbers()
    {
        const string Body = """
            import { Easing } from React.Native;
            const out = [Easing.ease(0.25), Easing.ease(0.5), Easing.bezier(0.25, 0.1, 0.25, 1.0)(0.3), Easing.out(Easing.cubic)(0.5),
                Easing.inOut(Easing.quad)(0.75), Easing.elastic(2.0)(0.4), Easing.back(1.70158)(0.5), Easing.bounce(0.9),
                Easing.poly(4.0)(0.5), Easing.sin(0.5), Easing.circle(0.5), Easing.exp(0.5), Easing.step0(0.0), Easing.step1(1.0)];
            return string.join(" ", out);
            """;
        using ASLScript script = ASLScript.Forge(Body, new ASLOptions { FileName = "easing.asl" });
        Assert.Equal("0.09346465071882487 0.31535681257253934 0.5133151609733585 0.875 0.875 1.4283813728906052 -0.08769750000000004 "
            + "0.9881249999999999 0.0625 0.2928932188134524 0.1339745962155614 0.03125 0.0 1.0", script.Run() as string);
    }

    // React Native's TimingAnimation, SpringAnimation (default, bounciness/speed, stiffness/damping/mass), DecayAnimation
    // and interpolation, frames 16 ms apart: the same numbers React Native's own code gives (run in Node)
    private const string AnimationSource = """
import { Animated, AnimationFrames, Easing, AnimatedValue, EndResult } from React.Native;
let out = "";
function frames(n: int, v: AnimatedValue): string
{
    let s = "";
    for (let i = 0; i < n; i++) { AnimationFrames.step(16.0); s = s + Math.round(v.number() * 10000.0) / 10000.0 + " "; }
    return s;
}
const t = new Animated.Value(0.0);
let ended = "";
Animated.timing(t, { toValue: 100, duration: 100 }).start((r: EndResult) => { ended = ended + "timing:" + r.finished + " "; });
out += "timing " + frames(8, t) + "\n";
const s = new Animated.Value(0.0);
Animated.spring(s, { toValue: 1 }).start((r: EndResult) => { ended = ended + "spring:" + r.finished + " "; });
out += "spring " + frames(12, s) + "\n";
const b = new Animated.Value(0.0);
Animated.spring(b, { toValue: 1, bounciness: 12, speed: 20 }).start();
out += "bouncy " + frames(6, b) + "\n";
const k = new Animated.Value(0.0);
Animated.spring(k, { toValue: 10, stiffness: 200, damping: 30, mass: 1 }).start();
out += "physical " + frames(6, k) + "\n";
const d = new Animated.Value(0.0);
Animated.decay(d, { velocity: 1 }).start();
out += "decay " + frames(5, d) + "\n";
const i = new Animated.Value(0.5);
out += "interp " + i.interpolate({ inputRange: [0, 1], outputRange: [10, 30] }).getValue() + " "
    + i.interpolate({ inputRange: [0, 1], outputRange: ["0deg", "360deg"] }).getValue() + " "
    + i.interpolate({ inputRange: [0, 1], outputRange: ["#ff0000", "rgba(0, 0, 255, 0.5)"] }).getValue() + " "
    + new Animated.Value(2.0).interpolate({ inputRange: [0, 1], outputRange: [0, 10], extrapolate: "clamp" }).getValue() + " "
    + new Animated.Value(2.0).interpolate({ inputRange: [0, 1], outputRange: [0, 10] }).getValue() + " "
    + new Animated.Value(0.25).interpolate({ inputRange: [0, 0.5, 1], outputRange: [0, 100, 0], easing: Easing.quad }).getValue() + "\n";
out += "ended " + ended + "\n";
return out;
""";

    private const string AnimationExpected = """
timing 7.2649 23.9011 46.6917 70.9348 89.257 99.4444 100.0 100.0 
spring 0.0262 0.0927 0.1844 0.2891 0.398 0.5043 0.6035 0.6929 0.771 0.8372 0.8918 0.9356 
bouncy 0.0574 0.1984 0.3814 0.5735 0.7511 0.8995 
physical 0.2205 0.7617 1.4848 2.2938 3.1244 3.9346 
decay 15.7467 30.9975 45.768 60.0733 73.9281 
interp 20.0 180deg rgba(128, 0, 128, 0.75) 10.0 20.0 25.0
ended timing:true
""";

    [Fact]
    public void AnimatedMovesAsReactNativesDoes()
    {
        using ASLScript script = ASLScript.Forge(AnimationSource, new ASLOptions { FileName = "animated.asl" });
        Assert.Equal(AnimationExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    // Sequence, parallel (stopped together), loop, stagger, event, diffClamp, the arithmetic nodes, ValueXY, offsets,
    // stopAnimation, and an animated component rendering again (only itself) as its value moves
    private const string CompositionSource = """
module Example
{
    import { Tag, ScreenStack } from React;
    import { useEffect } from React.Hooks;
    import { Animated, AnimationFrames, AnimatedValue, AnimatedNode, EndResult, useAnimatedValue, useAnimatedProps } from React.Native;
    import { text } from React.Html;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }
    public class Probe { public static fade: AnimatedValue; public static renders: int = 0; }

    public function Fader(): Tag
    {
        const fade = useAnimatedValue(0.0);
        Probe.fade = fade;
        Probe.renders++;
        const style = useAnimatedProps({ opacity: fade, transform: [{ scale: fade.interpolate({ inputRange: [0, 1], outputRange: [0.5, 1] }) }] });
        const scale: any = style.transform[0];
        return <text value={"opacity " + style.opacity + " scale " + scale.scale} />;
    }

    public class Program
    {
        public static function frames(n: int) { for (let i = 0; i < n; i++) { AnimationFrames.step(16.0); } }

        public static function run(): string
        {
            const a = new Animated.Value(0.0);
            const b = new Animated.Value(0.0);
            let order = "";
            a.addListener(state => { if (state.value == 10.0) { order = order + "a "; } });
            b.addListener(state => { if (state.value == 20.0) { order = order + "b "; } });
            Animated.sequence([
                Animated.timing(a, { toValue: 10, duration: 32 }),
                Animated.delay(32),
                Animated.timing(b, { toValue: 20, duration: 32 }),
            ]).start((r: EndResult) => { order = order + "done:" + r.finished; });
            Program.frames(12);
            Log.add("sequence " + order);

            const c = new Animated.Value(0.0);
            const d = new Animated.Value(0.0);
            let stopped = "";
            const both = Animated.parallel([Animated.timing(c, { toValue: 1, duration: 1000 }), Animated.timing(d, { toValue: 1, duration: 1000 })]);
            both.start((r: EndResult) => { stopped = "finished:" + r.finished; });
            Program.frames(2);
            both.stop();
            Log.add("parallel stopped " + stopped + " c<1 " + (c.number() < 1.0) + " d<1 " + (d.number() < 1.0));

            const l = new Animated.Value(0.0);
            let loops = 0;
            l.addListener(state => { if (state.value == 1.0) { loops++; } });
            Animated.loop(Animated.timing(l, { toValue: 1, duration: 16 }), { iterations: 3 }).start((r: EndResult) => { Log.add("loop ends " + r.finished + " after " + loops); });
            Program.frames(12);

            const s1 = new Animated.Value(0.0);
            const s2 = new Animated.Value(0.0);
            Animated.stagger(48, [Animated.timing(s1, { toValue: 1, duration: 16 }), Animated.timing(s2, { toValue: 1, duration: 16 })]).start();
            Program.frames(2);
            Log.add("stagger first " + s1.number() + " second " + s2.number());
            Program.frames(4);
            Log.add("stagger later " + s1.number() + " second " + s2.number());

            const scrollY = new Animated.Value(0.0);
            const onScroll = Animated.event([{ y: scrollY }]);
            onScroll({ x: 3, y: 120 });
            Log.add("event " + scrollY.number());

            const y = new Animated.Value(0.0);
            const header = Animated.diffClamp(y, 0, 50);
            y.setValue(30.0); const h1 = header.number();
            y.setValue(90.0); const h2 = header.number();
            y.setValue(70.0); const h3 = header.number();
            Log.add("diffClamp " + h1 + " " + h2 + " " + h3);

            const sum = Animated.add(y, 5);
            const product = Animated.multiply(sum, 2);
            Log.add("arithmetic " + sum.number() + " " + product.number() + " " + Animated.modulo(new Animated.Value(-1.0), 3).number() + " " + Animated.divide(y, 0).number());

            const xy = new Animated.ValueXY({ x: 0, y: 0 });
            Animated.timing(xy, { toValue: { x: 10, y: 20 }, duration: 16 }).start();
            Program.frames(2);
            const layout: any = xy.getLayout();
            Log.add("xy " + xy.x.number() + " " + xy.y.number() + " layout " + (layout.left == xy.x));

            const offset = new Animated.Value(5.0);
            offset.setOffset(10.0);
            const withOffset = offset.number();
            offset.flattenOffset();
            Log.add("offset " + withOffset + " flattened " + offset.number());
            let stoppedAt = 0.0;
            Animated.timing(offset, { toValue: 100, duration: 1000 }).start();
            Program.frames(1);
            offset.stopAnimation(v => { stoppedAt = v; });
            Log.add("stopAnimation gives " + (stoppedAt == offset.number()));

            const screen = new ScreenStack();
            screen.push("f", <Fader />);
            screen.update();
            Log.add("view " + screen.describe() + " renders " + Probe.renders);
            Animated.timing(Probe.fade, { toValue: 1, duration: 32 }).start();
            Program.frames(1);
            screen.update();
            Program.frames(2);
            screen.update();
            Log.add("view " + screen.describe() + " renders " + Probe.renders);
            screen.update();
            Log.add("idle renders " + Probe.renders);
            return Log.text;
        }
    }
}
""";

    private const string CompositionExpected = """
sequence a b done:true
parallel stopped finished:false c<1 true d<1 true
loop ends true after 3
stagger first 1.0 second 0.0
stagger later 1.0 second 1.0
event 120.0
diffClamp 30.0 50.0 30.0
arithmetic 75.0 150.0 2.0 0.0
xy 10.0 20.0 layout true
offset 15.0 flattened 15.0
stopAnimation gives true
view 'opacity 0.0 scale 0.5' renders 1
view 'opacity 1.0 scale 1.0' renders 3
idle renders 3
""";

    [Fact]
    public void AnimatedComposesAndRendersAsReactNativesDoes()
    {
        using ASLScript script = ASLScript.Forge(CompositionSource, new ASLOptions { FileName = "animated-composition.asl" });
        Assert.Equal(CompositionExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    // ActivityIndicator, ImageBackground, SectionList, RefreshControl, Keyboard and KeyboardAvoidingView, BackHandler,
    // PanResponder, Alert, Linking, Clipboard, Share, LayoutAnimation, Animated.View and TouchableHighlight in markup
    private const string ComponentsSource = """
module Example
{
    import { Tag, ScreenStack, Screens, Events } from React;
    import { ActivityIndicator, ImageBackground, TouchableHighlight, SectionList, RefreshControl, KeyboardAvoidingView, Keyboard,
        KeyboardEvent, Alert, BackHandler, PanResponder, GestureState, Linking, Clipboard, Share, ShareAction, LayoutAnimation, AnimationFrames, Text, Animated, AnimatedValue } from React.Native;
    import { Key, Keys } from React.Input;
    import { EventLoop } from System;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public function Rows(): Tag
    {
        return SectionList({
            sections: [{ title: "Fruit", data: ["apple", "pear"] }, { title: "Empty", data: [] }, { title: "Veg", data: ["leek"] }],
            renderItem: info => Text({ children: ["" + info.item + "@" + info.index] }),
            renderSectionHeader: info => Text({ children: ["# " + info.section.title] }),
            ItemSeparatorComponent: () => Text({ children: ["-"] }),
        });
    }

    public class Program
    {
        public static function run(): string
        {
            const spinner = ActivityIndicator({ size: "large", color: "#ff0000" });
            Log.add("spinner " + spinner.type + " animate " + (spinner.get("animate") != null) + " kids " + spinner.children.count());
            const stopped = ActivityIndicator({ animating: false });
            Log.add("stopped kids " + (stopped.children == null ? 0 : stopped.children.count()));
            const bg = ImageBackground({ source: "ui/sky", children: [Text({ children: ["over"] })] });
            Log.add("background " + bg.children.get(0).type + " " + bg.children.get(0).text("source") + " then " + bg.children.get(1).type);

            const rows = new ScreenStack();
            rows.push("s", <Rows />);
            rows.update();
            Log.add("sections " + rows.describe());

            Log.add("refresh off " + (RefreshControl({ refreshing: false }) == null) + " on " + RefreshControl({ refreshing: true, title: "Loading" }).children.count());

            let heard = "";
            const sub = Keyboard.addListener("keyboardDidShow", (e: KeyboardEvent) => { heard = heard + "shown " + e.endCoordinates.height + " "; });
            Keyboard.addListener("keyboardDidHide", (e: KeyboardEvent) => { heard = heard + "hidden "; });
            Keyboard.set(300.0);
            Log.add("keyboard visible " + Keyboard.isVisible() + " metrics " + Keyboard.metrics().height);
            const avoiding = new ScreenStack();
            avoiding.push("k", <KeyboardAvoidingView keyboardVerticalOffset={50}><Text>{"form"}</Text></KeyboardAvoidingView>);
            avoiding.update();
            const outer = avoiding.rootFiber();
            Keyboard.set(0.0);
            sub.remove();
            Keyboard.set(200.0);
            Keyboard.set(0.0);
            Log.add("keyboard heard " + heard);

            let backs = "";
            const first = BackHandler.addEventListener("hardwareBackPress", () => { backs = backs + "first "; return false; });
            const second = BackHandler.addEventListener("hardwareBackPress", () => { backs = backs + "second "; return true; });
            Log.add("back taken " + Keys.fire(Key.Escape) + " " + backs);
            second.remove();
            backs = "";
            Log.add("back passed " + Keys.fire(Key.GamepadB) + " " + backs);
            first.remove();

            let gesture = "";
            const pan = PanResponder.create({
                onStartShouldSetPanResponder: (e: any, g: GestureState) => true,
                onPanResponderGrant: (e: any, g: GestureState) => { gesture = gesture + "grant@" + g.x0 + "," + g.y0 + " "; },
                onPanResponderMove: (e: any, g: GestureState) => { gesture = gesture + "move " + g.dx + "," + g.dy + " "; },
                onPanResponderRelease: (e: any, g: GestureState) => { gesture = gesture + "release " + g.dx + " "; },
            });
            const taken = Events.ask(pan.panHandlers.onStartShouldSetResponder, "onStartShouldSetResponder", 0, { x: 10, y: 20 });
            Events.deliver(pan.panHandlers.onResponderGrant, "onResponderGrant", 0, { x: 10, y: 20 });
            Events.deliver(pan.panHandlers.onResponderMove, "onResponderMove", 0, { x: 15, y: 18 });
            Events.deliver(pan.panHandlers.onResponderMove, "onResponderMove", 0, { x: 40, y: 30 });
            Events.deliver(pan.panHandlers.onResponderRelease, "onResponderRelease", 0, { x: 40, y: 30 });
            gesture = "taken " + taken + " " + gesture;
            Log.add("pan " + gesture);

            Alert.alert("Delete?", "It cannot be undone.", [{ text: "Cancel", style: "cancel" }, { text: "Delete", style: "destructive" }]);
            Log.add("alert presented " + Screens.isPresented("React.Native.Alert:1"));

            let links = "";
            Linking.canOpenURL("https://example.com").then<bool>(ok => { links = links + "https " + ok + " "; return ok; });
            Linking.canOpenURL("file:///etc/passwd").then<bool>(ok => { links = links + "file " + ok + " "; return ok; });
            Linking.openURL("javascript:alert(1)").catch(e => { links = links + "refused "; return false; });
            let copied = "";
            Clipboard.getString().then<bool>(text => { copied = text; return true; });
            Clipboard.answer("from the host");
            let shared = "";
            Share.share({ message: "hi" }).catch(e => { shared = e.message(); return null; });
            EventLoop.drain();
            Log.add("linking " + links + "clipboard " + copied + " share " + shared);

            let laidOut = false;
            LayoutAnimation.configureNext(LayoutAnimation.create(100.0, "easeInEaseOut", "opacity"), () => { laidOut = true; });
            AnimationFrames.step(50.0);
            const early = laidOut;
            AnimationFrames.step(60.0);
            Log.add("layout animation " + early + " " + laidOut);
            const fade = new Animated.Value(0.0);
            const animated = new ScreenStack();
            animated.push("a", <Animated.View style={{ opacity: fade }}><Text>{"faded"}</Text></Animated.View>);
            animated.update();
            Animated.timing(fade, { toValue: 1, duration: 32 }).start();
            AnimationFrames.step(16.0);
            const moved = animated.needsRender();
            animated.update();
            AnimationFrames.step(32.0);
            animated.update();
            Log.add("animated view " + animated.describe() + " moved " + moved + " opacity " + fade.number() + " idle " + !animated.needsRender());

            const highlight = new ScreenStack();
            highlight.push("h", <TouchableHighlight onPress={() => { Log.add("highlight pressed"); }}><Text>{"press"}</Text></TouchableHighlight>);
            highlight.update();
            Log.add("highlight " + highlight.describe());
            return Log.text;
        }
    }
}
""";

    private const string ComponentsExpected = """
spinner view animate true kids 1
stopped kids 0
background image ui/sky then text
sections scrollview('# Fruit' 'apple@0' '-' 'pear@1' '# Empty' '# Veg' 'leek@0')
refresh off true on 2
keyboard visible true metrics 300.0
keyboard heard shown 300.0 hidden hidden 
back taken true second 
back passed false first 
pan taken true grant@10.0,20.0 move 5.0,-2.0 move 30.0,10.0 release 30.0 
alert presented true
linking https true file false refused clipboard from the host share Share is not supported on this platform
layout animation false true
animated view view('faded') moved true opacity 1.0 idle true
highlight pressable(view('press'))
""";

    [Fact]
    public void TheOtherComponentsAndApisWorkAsReactNativesDo()
    {
        using ASLScript script = ASLScript.Forge(ComponentsSource, new ASLOptions { FileName = "react-native-more.asl" });
        Assert.Equal(ComponentsExpected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }

    // FlatList with React Native's props: renderItem({ item, index }), keyExtractor, separators, header, footer, the empty
    // component, and onEndReached once the rows near the end are asked for (once for each length of data)
    [Fact]
    public void FlatListTakesReactNativesProps()
    {
        const string Body = """
import { Tag, Screens } from React;
import { FlatList, Text } from React.Native;
import { List } from System.Collections;
let ends = 0;
const names = new List<string> { "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l" };
const list = FlatList({
    data: names,
    renderItem: info => Text({ children: ["" + info.index + ":" + info.item] }),
    keyExtractor: (item: any, index: int) => "k" + item,
    ItemSeparatorComponent: () => Text({ children: ["--"] }),
    onEndReached: () => { ends++; },
});
const rows: Screens.RowRenderer = list.get("rows");
let out = "count " + list.get("count") + " type " + list.type;
const first = rows(0);
const second = rows(1);
out += " | row0 " + first.type + " key " + first.key + " | row1 " + second.type + " kids " + second.children.count() + " key " + second.key;
rows(5); out += " | ends after 5: " + ends;
rows(11); rows(10); out += " | ends after 11: " + ends;
const framed = FlatList({ data: ["x"], renderItem: info => Text({ children: ["" + info.item] }), ListHeaderComponent: Text({ children: ["head"] }), ListFooterComponent: Text({ children: ["foot"] }) });
out += " | framed " + framed.type + " kids " + framed.children.count() + " middle " + framed.children.get(1).type;
const empty = FlatList({ data: [], renderItem: info => null, ListEmptyComponent: Text({ children: ["nothing"] }) });
out += " | empty " + empty.children.get(0).type;
return out;
""";
        using ASLScript script = ASLScript.Forge(Body, new ASLOptions { FileName = "flatlist.asl" });
        // Rows of their own heights (measured, as React Native's) when no itemHeight makes them all one
        Assert.Equal("count 12 type listview | row0 text key ka | row1 view kids 2 key kb | ends after 5: 0 | ends after 11: 1 | framed view kids 3 middle listview | empty text",
            script.Run() as string);
    }

    // Animated.Color: four values animated together, written as React Native writes it (unrounded)
    [Fact]
    public void AnimatedColorMovesItsFourChannelsTogether()
    {
        const string Body = """
import { Animated, AnimationFrames } from React.Native;
const c = new Animated.Color("#ff0000");
let out = "" + c.getValue();
Animated.timing(c, { toValue: "rgba(0, 0, 255, 0.5)", duration: 32, easing: t => t }).start();
AnimationFrames.step(16.0);
out += " | " + c.getValue();
AnimationFrames.step(16.0);
out += " | " + c.getValue();
return out;
""";
        using ASLScript script = ASLScript.Forge(Body, new ASLOptions { FileName = "color.asl" });
        Assert.Equal("rgba(255, 0, 0, 1) | rgba(127.5, 0, 127.5, 0.75) | rgba(0, 0, 255, 0.5)", script.Run() as string);
    }

    // What the Godot host tells the library (the device's model, the whole display, the accessibility settings, the
    // system's language), read back through React Native's APIs
    [Fact]
    public void DeviceFactsFromTheHostReachPlatformDimensionsAndAccessibility()
    {
        const string Body = """
            import { Platform, Dimensions, Device, AccessibilityInfo } from React.Native;
            import { SafeArea } from React.SafeArea;
            import { systemLocale, setSystemLocale } from React.Locale;

            let log = "";
            SafeArea.set(0.0, 0.0, 0.0, 0.0, 874.0, 402.0);
            log = log + "screen before " + Dimensions.get("screen").width + "\n";
            Device.set("ios", "18.2", "iPad14,1", true, false, 2.0, 1.25, "light");
            Device.setScreen(1366.0, 1024.0);
            const c = Platform.constants;
            log = log + c.model + " " + c.systemName + " " + c.osVersion + " " + c.interfaceIdiom + "\n";
            log = log + "window " + Dimensions.get("window").width + " screen " + Dimensions.get("screen").width + "x" + Dimensions.get("screen").height + " font " + Dimensions.get("screen").fontScale + "\n";
            Device.set("android", "35", "Pixel 10", false, false, 2.625, 1.0, "light");
            log = log + "kept " + Dimensions.get("screen").width + " " + Platform.constants.interfaceIdiom + "\n";
            Device.set("android", "35", "Android TV", false, true, 2.0, 1.0, "light");
            log = log + Platform.constants.interfaceIdiom + " tv=" + Platform.isTV + "\n";
            Device.set("macos", "15", "GenericDevice", false, false, 2.0, 1.0, "light");
            log = log + Platform.constants.interfaceIdiom + "\n";

            let heard = "";
            const listening = AccessibilityInfo.addEventListener("reduceMotionChanged", (on: bool) => { heard = heard + "motion " + on + " "; });
            AccessibilityInfo.addEventListener("screenReaderChanged", (on: bool) => { heard = heard + "reader " + on + " "; });
            AccessibilityInfo.set(false, true, false, false);
            AccessibilityInfo.set(true, true, false, true);
            listening.remove();
            AccessibilityInfo.set(true, false, false, true);
            const facts = AccessibilityInfo.facts.get();
            log = log + heard + "| " + facts.screenReader + " " + facts.reduceMotion + " " + facts.highContrast + "\n";

            log = log + "locale " + systemLocale();
            setSystemLocale("ro");
            log = log + " " + systemLocale();
            return log;
            """;
        using ASLScript script = ASLScript.Forge(Body, new ASLOptions { FileName = "device-facts.asl" });
        Assert.Equal("""
            screen before 874.0
            iPad14,1 ios 18.2 pad
            window 874.0 screen 1366.0x1024.0 font 1.25
            kept 1366.0 phone
            tv tv=true
            desktop
            motion true reader true | true false true
            locale en ro
            """.ReplaceLineEndings("\n"), (script.Run() as string)?.ReplaceLineEndings("\n"));
    }

    [Fact]
    public void ReactNativesApisAnswerAsReactNativesDo()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "react-native.asl" });
        Assert.Equal(Expected.ReplaceLineEndings("\n").TrimEnd(), (script.Run() as string)?.ReplaceLineEndings("\n").TrimEnd());
    }
}
