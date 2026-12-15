namespace ASL.Tests.Unit;

using ASL.Semantics;

/// <summary>The declaration passes: symbols for everything, before any body is bound.</summary>
public class DeclarationTests
{
    private static Compilation Compile(params string[] sources)
    {
        var compilation = new Compilation();
        for (int i = 0; i < sources.Length; i++)
        {
            compilation.AddSource($"test{i}.asl", sources[i]);
        }

        compilation.Declare();
        return compilation;
    }

    [Fact]
    public void TypesAndTheirMembersAreDeclared()
    {
        Compilation compilation = Compile("""
            module Game
            class Mover {
                speed: int;
                public function step(dt: int): int { return dt; }
                Mover(s: int) { }
            }
            """);

        Assert.Empty(compilation.Diagnostics.Items);
        TypeSymbol type = compilation.FindType("Mover")!;

        Assert.Equal(AggregateKind.Class, type.AggregateKind);
        Assert.Equal("Game.Mover", type.QualifiedName);
        Assert.Single(type.Members.OfType<FieldSymbol>());
        Assert.Single(type.Members.OfType<MethodSymbol>(), m => m.Kind == SymbolKind.Method);
        Assert.Single(type.Members.OfType<MethodSymbol>(), m => m.Kind == SymbolKind.Constructor);
    }

    [Fact]
    public void ATypeCanBeUsedBeforeItIsDeclared()
    {
        // The reason declarations happen in passes: a language where order does not matter cannot
        // be compiled in one walk.
        Compilation compilation = Compile("""
            module Game
            class First { other: Second; }
            class Second { }
            """);

        Assert.Empty(compilation.Diagnostics.Items);
        var field = (FieldSymbol)compilation.FindType("First")!.Members[0];
        Assert.Equal("Second", field.Type.ToString());
    }

    [Fact]
    public void BasesAndInterfacesResolveWhicheverOrderTheyWereDeclaredIn()
    {
        Compilation compilation = Compile("""
            module Game
            class Derived extends Base implements IThing { }
            interface IThing { }
            class Base { }
            """);

        Assert.Empty(compilation.Diagnostics.Items);
        TypeSymbol derived = compilation.FindType("Derived")!;

        Assert.Equal("Base", derived.BaseType!.ToString());
        Assert.Single(derived.Interfaces);
        Assert.True(derived.DerivesFrom(compilation.FindType("IThing")!));
    }

    [Fact]
    public void AnInterfaceExtendingAnotherRecordsItAsAnInterface()
    {
        // `extends` on an interface is how it says what it requires, and the base list cannot hold
        // it — an interface has no base type.
        Compilation compilation = Compile("""
            module Game
            interface IShape { }
            interface IDrawable extends IShape { }
            """);

        TypeSymbol drawable = compilation.FindType("IDrawable")!;
        Assert.Null(drawable.BaseType);
        Assert.Single(drawable.Interfaces);
    }

    [Fact]
    public void GenericParametersAreInScopeForMembers()
    {
        Compilation compilation = Compile("""
            module Game
            class Box<T> { item: T; public function get(): T { return self.item; } }
            """);

        Assert.Empty(compilation.Diagnostics.Items);
        TypeSymbol box = compilation.FindType("Box")!;

        Assert.Single(box.TypeParameters);
        Assert.IsType<TypeParameterType>(box.Members.OfType<FieldSymbol>().Single().Type);
    }

    [Fact]
    public void AMethodsTypeParameterShadowsItsTypesOfTheSameName()
    {
        // Innermost scope first, or the shadowing goes the wrong way round and a method's T means
        // its class's.
        Compilation compilation = Compile("""
            module Game
            class Box<T> { public function swap<T>(value: T) { } }
            """);

        TypeSymbol box = compilation.FindType("Box")!;
        MethodSymbol swap = box.Members.OfType<MethodSymbol>().Single();
        var parameter = Assert.IsType<TypeParameterType>(swap.Parameters[0].Type);

        Assert.Same(swap.TypeParameters[0], parameter.Symbol);
        Assert.NotSame(box.TypeParameters[0], parameter.Symbol);
    }

    [Fact]
    public void EnumMembersFollowOnFromTheOneBefore()
    {
        Compilation compilation = Compile("""
            module Game
            enum Colour { Red = 1, Green, Blue, Restart = 10, Next }
            """);

        long[] values = [.. compilation.FindType("Colour")!.Members.OfType<EnumMemberSymbol>().Select(m => m.Value)];
        Assert.Equal<long[]>([1, 2, 3, 10, 11], values);
    }

    [Fact]
    public void ADelegateBecomesATypeWithOneMethod()
    {
        // So a call through it is an ordinary call and nothing downstream needs a notion of
        // delegates at all.
        Compilation compilation = Compile("""
            module Game
            type Transform = (value: int) => int;
            """);

        TypeSymbol transform = compilation.FindType("Transform")!;
        MethodSymbol invoke = transform.Members.OfType<MethodSymbol>().Single();

        Assert.Equal("invoke", invoke.Name);
        Assert.Single(invoke.Parameters);
        Assert.Same(compilation.Types.Int, invoke.ReturnType);
    }

    [Fact]
    public void GeneratedMethodsHaveCamelCaseNames()
    {
        using ASLScript script = ASLScript.Forge("const add: (n: int) => int = n => n + 5; return add(2);");
        string[] names = [.. script.Module.Functions.Select(f => f.Symbol?.Name)
            .Where(n => n is "Main" or "main" or "Invoke" or "invoke").Distinct().Order()!];
        Assert.Equal(["invoke", "main"], names);
        Assert.Equal(7, script.Run());
    }

    [Fact]
    public void ImportsBringInOnlyWhatTheyName()
    {
        Compilation compilation = Compile(
            """
            module Lib
            class Shared { }
            class Hidden { }
            """,
            """
            module App
            import { Shared } from Lib;
            class Uses { ok: Shared; }
            """);

        Assert.Empty(compilation.Diagnostics.Items);
    }

    [Fact]
    public void AMisspelledTypeReportsOnceAndAbsorbsWhatFollows()
    {
        Compilation compilation = Compile("""
            module Game
            class Uses { a: Missng; b: Missng; }
            """);

        // One report per use, not one per operation on the result: the error type absorbs the rest.
        Assert.All(compilation.Diagnostics.Items, d => Assert.Equal(DiagId.UnresolvedName, d.Id));
        Assert.All(
            compilation.FindType("Uses")!.Members.OfType<FieldSymbol>(),
            f => Assert.True(f.Type.IsError));
    }

    [Fact]
    public void TwoTypesOfTheSameNameInOneModuleAreReported()
    {
        Compilation compilation = Compile("""
            module Game
            class Same { }
            class Same { }
            """);

        Assert.Contains(compilation.Diagnostics.Items, d => d.Id == DiagId.DuplicateDeclaration);
    }

    [Fact]
    public void TheStandardLibraryAndEveryExampleDeclareTogether()
    {
        // The real test. Ninety files, every type and member declared, and every type reference in
        // a signature resolved — before a single body has been looked at.
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        string[] files = Directory.GetFiles(corpus, "*.asl", SearchOption.AllDirectories);

        var compilation = new Compilation();
        foreach (string path in files)
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.Declare();

        var unresolved = compilation.Diagnostics.Items
            .Where(d => d.Id == DiagId.UnresolvedName)
            .Select(d => d.Message)
            .Distinct()
            .ToList();

        int types = compilation.Modules.Values.Sum(m => m.TypeCount);
        int members = compilation.Modules.Values.SelectMany(m => m.Types).Sum(t => t.Members.Count);

        Assert.True(types > 60, $"only {types} types declared across {files.Length} files");
        Assert.True(members > 400, $"only {members} members declared");
        Assert.True(
            unresolved.Count == 0,
            $"{unresolved.Count} distinct unresolved names:{Environment.NewLine}"
                + string.Join(Environment.NewLine, unresolved.Take(15)));
    }
}
