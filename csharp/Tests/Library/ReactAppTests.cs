namespace ASL.Tests.Library;

/// <summary>A UI's start, as a React app's: App.asl declares App, and the host mounts &lt;App /&gt; (ReactApp).</summary>
public class ReactAppTests
{
    [Fact]
    public void AppIsMountedAfterItsTop()
    {
        using ASLScript script = ASLScript.Forge(ReactApp.WithMount("""
            import { Tag } from React;
            import { View } from React.Native;
            function App(): Tag { return <View />; }
            """, "ui/hud/App.asl"), new ASLOptions { FileName = "App.asl" });
        script.Run();
    }

    [Fact]
    public void OnlyAnAppAslIsAStart()
    {
        Assert.True(ReactApp.IsApp("app/ui/App.asl"));
        Assert.False(ReactApp.IsApp("app/ui/Screen.asl"));
        Assert.False(ReactApp.IsApp("Main.asl"));
    }

    [Fact]
    public void AnAppWithoutAppSaysSo()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(
            ReactApp.WithMount("const x = 1;", "App.asl"), new ASLOptions { FileName = "App.asl" }));
        Assert.Contains("App", failed.Message, StringComparison.Ordinal);
    }
}
