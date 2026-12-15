namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Semantics;

public class CompilationReleaseTests
{
    private const string Library = """
        module Kept
        {
            public type Mapper = (value: int) => int;
            public class Settings
            {
                public static values = [1, 2, 3];
                public static function map(value: int = 4): int
                {
                    const factor = 3;
                    const apply: Mapper = (x: int) => { return x * factor; };
                    return apply(value) + values[0];
                }
            }
        }
        """;

    private static Compilation BoundLibrary()
    {
        var compilation = new Compilation { Lint = false };
        compilation.AddSource("kept.asl", Library);
        Assert.True(compilation.Declare(), string.Join("\n", compilation.Diagnostics.Items));
        Assert.True(compilation.BindBodies(), string.Join("\n", compilation.Diagnostics.Items));
        return compilation;
    }

    [Fact]
    public void ReleasedSyntaxDoesNotRetainFieldOrBoundClosureTrees()
    {
        Compilation library = BoundLibrary();
        TypeSymbol settings = library.FindType("Kept.Settings")!;
        FieldSymbol field = settings.Members.OfType<FieldSymbol>().Single(f => f.Name == "values");
        MethodSymbol method = settings.Members.OfType<MethodSymbol>().Single(m => m.Name == "map");
        BoundAnonymousMethod[] closures = [.. library.Bodies.Keys.Select(library.ClosureFor).OfType<BoundAnonymousMethod>()];
        Assert.NotEmpty(closures);
        Assert.NotNull(field.Initializer);
        Assert.NotNull(field.InferredInitializer);
        Assert.All(closures, closure => Assert.NotNull(closure.Syntax));

        library.ReleaseSyntax();

        Assert.Null(field.Initializer);
        Assert.Null(field.InferredInitializer);
        Assert.Null(method.Body);
        Assert.All(closures, closure => { Assert.Null(closure.Syntax); Assert.NotNull(closure.Body); });
        Assert.NotNull(method.Parameters[0].DefaultValue);
        Assert.NotNull(library.BodyOf(method));
        Assert.Empty(library.Files);
    }

    [Fact]
    public void ANewScriptStillUsesReleasedLibraryInitializersClosuresAndDefaults()
    {
        Compilation library = BoundLibrary();
        library.ReleaseSyntax();
        var compilation = new Compilation(library) { Lint = false };
        compilation.AddSource("caller.asl", """
            module Caller
            {
                import { Settings } from Kept;
                public class Program
                {
                    public static function run(): int { return Settings.map() + Settings.map(5); }
                }
            }
            """);
        Assert.True(compilation.Declare(), string.Join("\n", compilation.Diagnostics.Items));
        Assert.True(compilation.BindBodies(), string.Join("\n", compilation.Diagnostics.Items));
        var bytecode = new BytecodeModule("release");
        new BytecodeGenerator(compilation, bytecode).GenerateAll();
        using var module = new ForgeModule(bytecode);
        Assert.Empty(module.InitializeStatics(compilation));
        using ForgeFunction function = module.Compile(bytecode.Functions.Single(f => f.Name == "Caller.Program.run"), out string? reason)
            ?? throw new Xunit.Sdk.XunitException(reason);
        Assert.Equal(29, function.Run());
    }

    [Fact]
    public void ReleasingOwnCompilationPreservesTheSharedLibraryBodies()
    {
        Compilation library = BoundLibrary();
        library.ReleaseSyntax();
        MethodSymbol method = library.FindType("Kept.Settings")!.Members.OfType<MethodSymbol>().Single(m => m.Name == "map");
        BoundBlock body = library.BodyOf(method)!;
        var compilation = new Compilation(library) { Lint = false };
        compilation.AddSource("caller.asl", "return 1;");
        Assert.True(compilation.Declare());
        Assert.True(compilation.BindBodies());
        compilation.Release();
        Assert.Same(body, library.BodyOf(method));
        Assert.False(compilation.OwnTypes.IsEmpty);
    }
}
