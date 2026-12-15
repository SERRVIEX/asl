namespace ASL.Tests.Language;

using ASL.Image;

public class StaticInitializerTests
{
    [Theory]
    [InlineData(false, "return Later.value + 1;")]
    [InlineData(true, "return Later.value + 1;")]
    [InlineData(false, "const value = Later.value; return value + 1;")]
    [InlineData(true, "const value = Later.value; return value + 1;")]
    [InlineData(false, "switch (1) { case 1: return Later.value + 1; default: return 0; }")]
    [InlineData(true, "switch (1) { case 1: return Later.value + 1; default: return 0; }")]
    public void DependenciesRunFirstFromSourceAndCompiledFiles(bool image, string body)
    {
        // The consumer is declared first, and its helper reads a computed static from the later module.
        // The local and switch cases put that read inside records in the bound tree.
        var options = new ASLOptions
        {
            FileName = "main.asl",
            Sources =
            [
                new SourceFile("earlier.asl", $$"""
                    module Earlier
                    {
                        public answer = calculate();
                        function calculate(): int { {{body}} }
                    }
                    """),
                new SourceFile("later.asl", """
                    module Later
                    {
                        public value = calculate();
                        function calculate(): int { return 41; }
                    }
                    """),
            ],
        };
        const string source = "return Earlier.answer;";
        using ASLScript script = image
            ? ASLScript.Load(ASLX.Compile(source, options).Bytes)
            : ASLScript.Forge(source, options);
        Assert.Equal(42, script.Run());
    }
}
