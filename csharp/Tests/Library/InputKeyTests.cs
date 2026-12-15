namespace ASL.Tests.Library;

using System.Runtime.CompilerServices;

public class InputKeyTests
{
    // Use the catalog consumed by both Frame hosts, independent of the generated ASL tables.
    private static string CatalogPath([CallerFilePath] string source = "") =>
        Path.GetFullPath("../../../tools/input-keys.txt", Path.GetDirectoryName(source)!);

    [Fact]
    public void EveryInputHasItsCatalogIndexNameAndDeviceRange()
    {
        string[][] rows = File.ReadAllLines(CatalogPath()).Select(line => line.Split('\t')).ToArray();
        Assert.Equal("None", rows[0][0]);
        string keys = string.Join(", ", rows.Select(row => "Key." + row[0]));
        const string Body = """
            module Example
            {
                import { Key, KeyCode } from React.Input;

                const keys = [__KEYS__];
                public function run(): int { return KeyCode.count(); }
                public function id(i: int): int { return (int)keys[i]; }
                public function name(i: int): string { return KeyCode.name(i); }
                public function gamepad(i: int): bool
                {
                    return i >= KeyCode.gamepadFirst() && i <= KeyCode.gamepadLast();
                }
            }
            """;
        using ASLScript script = ASLScript.Forge(Body.Replace("__KEYS__", keys));

        Assert.Equal(rows.Length, script.Run());
        for (int i = 0; i < rows.Length; i++)
        {
            string name = rows[i][0];
            Assert.Equal(i, script.Call<int>("Example.id", i));
            Assert.Equal(i == 0 ? "" : name, script.Call<string>("Example.name", i));
            Assert.Equal(rows[i][1] == "gamepad", script.Call<bool>("Example.gamepad", i));
        }
    }

    [Fact]
    public void UnknownInputIdsHaveNoDisplayName()
    {
        const string Body = """
            import { Key, KeyCode } from React.Input;

            return KeyCode.name((int)Key.None) == ""
                && KeyCode.name(int.minValue) == "" && KeyCode.name(int.maxValue) == ""
                && KeyCode.name(-1) == "" && KeyCode.name(KeyCode.count()) == "";
            """;
        using ASLScript script = ASLScript.Forge(Body);
        Assert.True(Assert.IsType<bool>(script.Run()));
    }
}
