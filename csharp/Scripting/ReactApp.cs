using System.IO;

namespace ASL;

/// <summary>
/// A UI's start, as a React app's: its <c>App.asl</c> declares <c>function App(): Tag</c> (with whatever its top runs
/// first, as a module's top does when it is imported), and the host mounts <c>&lt;App /&gt;</c> itself, as
/// <c>root.render(&lt;App /&gt;)</c> does: on the screen layer, a screen of its own named by its file.
/// </summary>
public static class ReactApp
{
    /// <summary>The name of a UI's start file.</summary>
    public const string FileName = "App.asl";

    /// <summary>Whether a file is a UI's start.</summary>
    public static bool IsApp(string fileName) => Path.GetFileName(fileName) == FileName;

    /// <summary>The screen an app is mounted as: <c>"app"</c>, or with several (an app a folder) <c>"app:"</c> and its path.</summary>
    public static string ScreenName(string fileName)
    {
        string path = fileName.Replace('\\', '/').Replace("\"", "");
        return path == FileName ? "app" : "app:" + path;
    }

    /// <summary>An App.asl's text with its mounting after it (the line numbers of what it says unchanged).</summary>
    public static string WithMount(string source, string fileName)
        => source + $"\nReact.Screens.present(\"{ScreenName(fileName)}\", <App />, {{ layer: \"screen\", transition: \"none\" }});\n";
}
