namespace ASL.Tests;

using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using ASL.AOT;
using ASL.Forge;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

/// <summary>Builds the C# the ahead-of-time compiler writes into this process.</summary>
/// <remarks>With <c>ASL_TEST_AOT=1</c> every function any test lowers is compiled so before it runs: the whole suite
/// then checks the compiled code, and its results are the interpreter's.</remarks>
internal static class HostCode
{
    private static readonly MetadataReference[] References =
    [
        .. ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES")!).Split(Path.PathSeparator)
            .Where(path => Path.GetFileName(path) is "ASL.dll" or "System.Private.CoreLib.dll" or "System.Runtime.dll")
            .Select(path => MetadataReference.CreateFromFile(path)),
    ];

    private static int _made;

    [ModuleInitializer]
    internal static void Start()
    {
        if (Environment.GetEnvironmentVariable("ASL_TEST_AOT") != "1") return;
        ForgeCompiled.Missing = static (module, callee, count) =>
        {
            string name = NextName();
            Register(ForgeAOT.Generate([(module, callee, count, "test")], name), name);
        };
    }

    /// <summary>A class name no other generated code in this process has.</summary>
    internal static string NextName() => "Compiled" + Interlocked.Increment(ref _made);

    /// <summary>Compiles generated code and registers its functions.</summary>
    internal static void Register(string source, string className)
    {
        CSharpCompilation compilation = CSharpCompilation.Create(className, [CSharpSyntaxTree.ParseText(source)], References,
            new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true, optimizationLevel: OptimizationLevel.Release));
        using var image = new MemoryStream();
        var result = compilation.Emit(image);
        if (!result.Success)
            throw new InvalidOperationException(string.Join("\n", result.Diagnostics.Where(d => d.Severity == DiagnosticSeverity.Error)) + "\n" + source);
        image.Position = 0;
        AssemblyLoadContext.Default.LoadFromStream(image).GetType(className)!.GetMethod("Register")!.Invoke(null, null);
    }
}
