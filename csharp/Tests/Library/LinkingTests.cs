using System.Text.Json.Nodes;

namespace ASL.Tests.Library;

/// <summary>Expo.Linking and Expo.WebBrowser as a script sees them: a link taken apart, the start link and the links that
/// come later, links made and opened, the app's browser. The test is the host.</summary>
public class LinkingTests
{
    private const string Source = """
module Links
{
    import { Bridge } from Expo;
    import { Screens } from React;
    import { parse, getInitialURL, addEventListener, openURL, createURL, Linking } from Expo.Linking;
    import { openBrowserAsync } from Expo.WebBrowser;

    public class Program
    {
        public static log: string = "";

        public static function add(s: string) { Program.log = Program.log + s + "\n"; }

        public static function start()
        {
            getInitialURL().then(u => { Program.add("started with " + u); return u; });
            addEventListener("url", e => { Program.add("came " + e.url); });
            openURL("https://example.com").then(o => { Program.add("opened " + o); return o; });
            Linking.openURL("nothing://here").then(o => { Program.add("wrong"); return o; })
                .catch(e => { Program.add("refused: " + e.message()); return false; });
            createURL("event/summer", { queryParams: { code: "AB 12", none: null } }).then(u => { Program.add("made " + u); return u; });
            openBrowserAsync("https://example.com/help", { toolbarColor: "#111111" }).then(r => { Program.add("browser " + r.type); return r; });
        }

        public static function text(): string { return Program.log; }

        public static function parsed(url: string): string
        {
            const link = parse(url);
            return $"{link.scheme}|{link.hostname}|{link.path}|{JSON.stringify(link.queryParams)}";
        }

        public static function requests(): string { return Screens.takeRequests(); }
        public static function answer(id: int, json: string, error: string) { Bridge.answer(id, json, error); }
        public static function emit(name: string, json: string) { Bridge.emit(name, json); }
    }
}
""";

    [Theory]
    [InlineData("sampleapp://event/summer?code=AB12", "sampleapp|event|summer|{\"code\":\"AB12\"}")]
    [InlineData("sampleapp://event?name=Big%20Day&tag=a+b", "sampleapp|event||{\"name\":\"Big Day\",\"tag\":\"a b\"}")]
    [InlineData("https://example.com/news/2026/10?x=1#top", "https|example.com|news/2026/10|{\"x\":\"1\"}")]
    [InlineData("sampleapp:///only/path", "sampleapp||only/path|{}")]
    [InlineData("mailto:help@example.com", "mailto||help@example.com|{}")]
    public void ALinkIsTakenApartAsExpoDoes(string url, string expected)
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "links.asl" });
        Assert.Equal(expected, script.Call<string>("Links.Program.parsed", url));
    }

    [Fact]
    public void LinksComeInAndGoOut()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "links.asl" });
        script.Call("Links.Program.start");
        script.RunEventLoop();

        var calls = Requests(script).ToList();
        JsonObject Call(string method, string url = null) => calls.First(c => c["method"]!.ToString() == method
            && (url == null || c["args"]?["url"]?.ToString() == url));

        Answer(script, Call("linking.initialUrl"), "\"sampleapp://event/summer?code=AB12\"");
        Answer(script, Call("linking.openUrl", "https://example.com"), "true");
        Answer(script, Call("linking.openUrl", "nothing://here"), "false");
        Answer(script, Call("linking.scheme"), "\"sampleapp\"");
        JsonObject browser = Call("webBrowser.open");
        Assert.Equal("#111111", browser["args"]!["options"]!["toolbarColor"]!.ToString());
        Answer(script, browser, "{\"type\":\"cancel\"}");

        // A link while it runs
        script.Call("Links.Program.emit", "url", "{\"url\":\"sampleapp://servers?address=play.example.com\"}");
        script.RunEventLoop();

        string log = script.Call<string>("Links.Program.text").ReplaceLineEndings("\n");
        Assert.Contains("started with sampleapp://event/summer?code=AB12\n", log);
        Assert.Contains("opened true\n", log);
        Assert.Contains("refused: Nothing opens 'nothing://here'\n", log);
        Assert.Contains("made sampleapp://event/summer?code=AB%2012\n", log);
        Assert.Contains("browser cancel\n", log);
        Assert.Contains("came sampleapp://servers?address=play.example.com\n", log);
    }

    private static IEnumerable<JsonObject> Requests(ASLScript script)
    {
        string text = script.Call<string>("Links.Program.requests");
        if (string.IsNullOrEmpty(text)) return [];
        return JsonNode.Parse(text)!.AsArray().OfType<JsonObject>().Where(r => r["op"]?.ToString() == "expo").ToList();
    }

    private static void Answer(ASLScript script, JsonObject call, string json, string error = "")
    {
        script.Call("Links.Program.answer", call["id"]!.GetValue<int>(), json, error);
        script.RunEventLoop();
    }
}
