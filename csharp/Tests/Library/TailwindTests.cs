using System.Text.Json.Nodes;

namespace ASL.Tests.Library;

/// <summary>Tailwind's classes as styles: the utilities, arbitrary values, opacity modifiers, the state, screen, scheme and
/// platform variants, the theme a config extends, and React Native's components taking them as <c>className</c>.</summary>
public class TailwindTests
{
    private const string Source = """
module Example
{
    import { tw, Tailwind } from Tailwind;
    import { View, Pressable, Text } from React.Native;
    import { ScreenStack, Tag } from React;
    import { SafeArea } from React.SafeArea;

    public class Program
    {
        public static function style(classes: string): string { return JSON.stringify(tw(classes)); }

        public static function states(classes: string): string { return JSON.stringify(Tailwind.styles(classes)); }

        public static function window(width: double, height: double) { SafeArea.set(0.0, 0.0, 0.0, 0.0, width, height); }

        public static function device(platform: string, scheme: string) { Tailwind.setDevice(platform, scheme); }

        public static function color(name: string): string { return Tailwind.color(name); }

        public static function configure()
        {
            Tailwind.configure({ theme: { extend: { colors: { brand: { 500: "#44aa88" }, ink: "#101010" }, spacing: { "18": 72 } } } });
        }

        // A button as markup: what its tag is given
        public static function button(disabled: bool): string
        {
            const screen = new ScreenStack();
            screen.push("app", <Pressable className="rounded-lg bg-blue-500 p-2 active:bg-blue-700 disabled:opacity-50" disabled={disabled} style={{ margin: 3 }}>
                <Text className="text-white">Go</Text>
            </Pressable>);
            screen.settle();
            const press = screen.find("pressable").element;
            return JSON.stringify({ style: press.get("style"), pressed: press.get("pressedStyle"), text: screen.find("text").element.get("style") });
        }
    }
}
""";

    private static ASLScript Script() => ASLScript.Forge(Source, new ASLOptions { FileName = "tailwind.asl" });

    private static JsonNode Style(ASLScript script, string classes) => JsonNode.Parse(script.Call<string>("Example.Program.style", classes))!;

    [Fact]
    public void UtilitiesBecomeStyles()
    {
        using ASLScript script = Script();
        script.Call("Example.Program.window", 1280.0, 720.0);
        script.Call("Example.Program.device", "windows", "light");

        JsonNode box = Style(script, "flex-1 flex-row items-center justify-between gap-2 p-4 px-6 -mt-2 w-1/2 h-[37px] max-w-md rounded-xl bg-slate-900");
        Assert.Equal(1, box["flexGrow"]!.GetValue<double>());
        Assert.Equal("row", box["flexDirection"]!.ToString());
        Assert.Equal("space-between", box["justifyContent"]!.ToString());
        Assert.Equal(8, box["columnGap"]!.GetValue<double>());
        Assert.Equal(16, box["paddingTop"]!.GetValue<double>());
        Assert.Equal(24, box["paddingLeft"]!.GetValue<double>());
        Assert.Equal(-8, box["marginTop"]!.GetValue<double>());
        Assert.Equal("50%", box["width"]!.ToString());
        Assert.Equal(37, box["height"]!.GetValue<double>());
        Assert.Equal(448, box["maxWidth"]!.GetValue<double>());
        Assert.Equal(12, box["borderRadius"]!.GetValue<double>());
        Assert.Equal("#0f172a", box["backgroundColor"]!.ToString());

        JsonNode text = Style(script, "text-2xl font-bold text-white/50 tracking-wide leading-tight uppercase truncate");
        Assert.Equal(24, text["fontSize"]!.GetValue<double>());
        Assert.Equal(700, text["fontWeight"]!.GetValue<double>());
        Assert.Equal("rgba(255, 255, 255, 0.5)", text["color"]!.ToString());
        Assert.Equal("0.025em", text["letterSpacing"]!.ToString());
        Assert.Equal("1.25", text["lineHeight"]!.ToString());
        Assert.Equal("ellipsis", text["textOverflow"]!.ToString());

        // Arbitrary values and properties, the transform and the shadow written as one each
        JsonNode moved = Style(script, "-translate-x-1/2 rotate-45 scale-110 shadow-md shadow-black/40 bg-[#1a2b3c] text-[13px] [aspect-ratio:3/2] grid-cols-3");
        Assert.Equal("translateX(-50%) translateY(0px) rotate(45deg) scaleX(1.1) scaleY(1.1)", moved["transform"]!.ToString());
        Assert.Equal("0 4px 6px -1px rgba(0, 0, 0, 0.4), 0 2px 4px -2px rgba(0, 0, 0, 0.4)", moved["boxShadow"]!.ToString());
        Assert.Equal("#1a2b3c", moved["backgroundColor"]!.ToString());
        Assert.Equal(13, moved["fontSize"]!.GetValue<double>());
        Assert.Equal("repeat(3, minmax(0, 1fr))", moved["gridTemplateColumns"]!.ToString());
        Assert.NotNull(moved["aspectRatio"]);

        Assert.Equal("#3b82f6", script.Call<string>("Example.Program.color", "blue-500"));
        Assert.Equal("rgba(0, 0, 0, 0.5)", script.Call<string>("Example.Program.color", "black/50"));
    }

    [Fact]
    public void VariantsFollowStateScreenSchemeAndPlatform()
    {
        using ASLScript script = Script();
        script.Call("Example.Program.window", 874.0, 402.0);
        script.Call("Example.Program.device", "ios", "dark");

        JsonNode all = JsonNode.Parse(script.Call<string>("Example.Program.states",
            "bg-white p-2 md:p-8 lg:p-12 dark:bg-black ios:mt-1 android:mt-9 landscape:flex-row hover:bg-red-500 active:bg-red-700 focus:ring-2 disabled:opacity-50 group-hover:p-1 nope"))!;
        JsonNode style = all["style"]!;
        Assert.Equal("#000000", style["backgroundColor"]!.ToString());
        Assert.Equal(32, style["paddingTop"]!.GetValue<double>());
        Assert.Equal(4, style["marginTop"]!.GetValue<double>());
        Assert.Equal("row", style["flexDirection"]!.ToString());
        Assert.Equal("#ef4444", all["hoverStyle"]!["backgroundColor"]!.ToString());
        Assert.Equal("#b91c1c", all["pressedStyle"]!["backgroundColor"]!.ToString());
        Assert.Contains("0 0 0 2px", all["focusedStyle"]!["boxShadow"]!.ToString());
        Assert.Equal(0.5, all["disabledStyle"]!["opacity"]!.GetValue<double>());
        Assert.Equal(["group-hover:p-1", "nope"], all["unknown"]!.AsArray().Select(n => n!.ToString()));

        // Narrow and upright, on Android in the light: the screens and the rest move with it
        script.Call("Example.Program.window", 400.0, 800.0);
        script.Call("Example.Program.device", "android", "light");
        JsonNode narrow = Style(script, "bg-white p-2 md:p-8 dark:bg-black ios:mt-1 android:mt-9 landscape:flex-row");
        Assert.Equal("#ffffff", narrow["backgroundColor"]!.ToString());
        Assert.Equal(8, narrow["paddingTop"]!.GetValue<double>());
        Assert.Equal(36, narrow["marginTop"]!.GetValue<double>());
        Assert.Null(narrow["flexDirection"]);
    }

    [Fact]
    public void ConfigExtendsTheTheme()
    {
        using ASLScript script = Script();
        script.Call("Example.Program.configure");
        JsonNode style = Style(script, "bg-brand-500 text-ink p-18 border-blue-500");
        Assert.Equal("#44aa88", style["backgroundColor"]!.ToString());
        Assert.Equal("#101010", style["color"]!.ToString());
        Assert.Equal(72, style["paddingTop"]!.GetValue<double>());
        Assert.Equal("#3b82f6", style["borderTopColor"]!.ToString());
    }

    [Fact]
    public void ComponentsTakeClassName()
    {
        using ASLScript script = Script();
        script.Call("Example.Program.window", 1280.0, 720.0);
        JsonNode made = JsonNode.Parse(script.Call<string>("Example.Program.button", false))!;
        // The className's style under the one given, the active: classes as how it looks while held
        JsonArray style = made["style"]!.AsArray();
        Assert.Equal("#3b82f6", style[0]!["backgroundColor"]!.ToString());
        Assert.Equal(3, style[1]!["margin"]!.GetValue<double>());
        Assert.Equal("#1d4ed8", made["pressed"]!["backgroundColor"]!.ToString());
        Assert.Equal("#ffffff", made["text"]!["color"]!.ToString());

        JsonNode disabled = JsonNode.Parse(script.Call<string>("Example.Program.button", true))!;
        Assert.Equal(0.5, disabled["style"]!.AsArray()[1]!["opacity"]!.GetValue<double>());
    }
}
