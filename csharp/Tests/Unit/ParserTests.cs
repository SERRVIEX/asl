namespace ASL.Tests.Unit;

using ASL.Parsing;
using ASL.Syntax;

/// <summary>Turning tokens into a syntax tree.</summary>
public class ParserTests
{
    private static (CompilationUnitSyntax Unit, DiagnosticBag Diagnostics) ParseUnit(string source)
    {
        var file = new SourceFile("test.asl", source);
        var diagnostics = new DiagnosticBag();
        return (Parser.Parse(file, diagnostics), diagnostics);
    }

    private static Expression ParseExpr(string expression)
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit(
            $"class T {{ static function m() {{ let x = {expression}; }} }}");

        Assert.True(diagnostics.Count == 0, diagnostics.Items.FirstOrDefault().Message);

        var type = (TypeDeclaration)unit.Types[0];
        var method = (MethodDeclaration)type.Members[0];
        var declaration = (LocalDeclarationStatement)method.Body!.Statements[0];
        return declaration.Declarators[0].Initializer!;
    }

    [Fact]
    public void AModuleItsImportsAndItsTypesAreRead()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            module Game.Systems
            import Game.Core;
            import { Vector3, Quaternion } from Game.Math;
            type Vec = Game.Math.Vector3;

            public class Mover { }
            """);

        Assert.Empty(diagnostics.Items);
        Assert.Equal(["Game", "Systems"], unit.ModuleName);
        Assert.Equal(2, unit.Imports.Count);
        Assert.Equal(["Vector3", "Quaternion"], unit.Imports[1].Names);
        Assert.Equal("Vec", unit.Types[0].Name);
        Assert.Equal("Mover", unit.Types[1].Name);
    }

    [Fact]
    public void ModifiersAreReadInAnyOrder()
    {
        // Rejecting one order would enforce a house style rather than a rule of the language.
        foreach (string source in new[] { "public static class A { }", "static public class A { }" })
        {
            (CompilationUnitSyntax unit, _) = ParseUnit(source);
            Assert.Equal(Modifier.Public | Modifier.Static, unit.Types[0].Modifiers);
        }
    }

    [Fact]
    public void ClassMembersAreToldApartByTheirShape()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            class Thing {
                count: int;
                name: string = "x";
                Thing(n: int) { }
                public function twice(v: int): int { return v * 2; }
                static function nothing() { }
            }
            """);

        Assert.Empty(diagnostics.Items);
        var type = (TypeDeclaration)unit.Types[0];

        Assert.IsType<FieldDeclaration>(type.Members[0]);
        Assert.IsType<FieldDeclaration>(type.Members[1]);
        Assert.IsType<ConstructorDeclaration>(type.Members[2]);
        Assert.IsType<MethodDeclaration>(type.Members[3]);
        Assert.IsType<MethodDeclaration>(type.Members[4]);
    }

    [Fact]
    public void PrecedenceFollowsTheCallGraph()
    {
        // a + b * c groups the multiplication, because the additive level calls the multiplicative
        // one and not the other way round.
        var sum = Assert.IsType<BinaryExpression>(ParseExpr("a + b * c"));
        Assert.Equal(Lexing.TokenKind.Plus, sum.Operator);
        Assert.IsType<NameExpression>(sum.Left);
        Assert.IsType<BinaryExpression>(sum.Right);
    }

    [Fact]
    public void BinaryOperatorsAreLeftAssociative()
    {
        // a - b - c is (a - b) - c. Right association would quietly change what arithmetic means.
        var outer = Assert.IsType<BinaryExpression>(ParseExpr("a - b - c"));
        Assert.IsType<BinaryExpression>(outer.Left);
        Assert.IsType<NameExpression>(outer.Right);
    }

    [Fact]
    public void AssignmentIsRightAssociative()
    {
        var outer = Assert.IsType<AssignmentExpression>(ParseExpr("a = b = c"));
        Assert.IsType<NameExpression>(outer.Target);
        Assert.IsType<AssignmentExpression>(outer.Value);
    }

    [Fact]
    public void GenericArgumentsAndLessThanAreToldApart()
    {
        // The parser reads a type argument list and rewinds when it does not close, which is the one
        // place it speculates.
        var comparison = Assert.IsType<BinaryExpression>(ParseExpr("a < b"));
        Assert.Equal(Lexing.TokenKind.Less, comparison.Operator);

        var call = Assert.IsType<InvocationExpression>(ParseExpr("Make<int>(1)"));
        var target = Assert.IsType<NameExpression>(call.Target);
        Assert.Single(target.TypeArguments);
    }

    [Fact]
    public void AdjacentGreaterTokensBecomeARightShift()
    {
        // Two Greater tokens with nothing between them; the lexer cannot join them because
        // List<List<int>> ends the same way.
        var shift = Assert.IsType<BinaryExpression>(ParseExpr("a >> b"));
        Assert.Equal(Lexing.TokenKind.GreaterGreaterEqual, shift.Operator);
    }

    [Fact]
    public void NestedGenericsClosingWithTwoBracketsAreNotAShift()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) =
            ParseUnit("class T { table: Map<string, List<int>>; }");

        Assert.Empty(diagnostics.Items);
        var type = (TypeDeclaration)unit.Types[0];
        Assert.IsType<FieldDeclaration>(type.Members[0]);
    }

    [Fact]
    public void ArraysAndNullablesStackInTheOrderTheyWereWritten()
    {
        (CompilationUnitSyntax unit, _) = ParseUnit("class T { a: int[]?; b: int?[]; }");
        var type = (TypeDeclaration)unit.Types[0];

        var first = (FieldDeclaration)type.Members[0];
        var nullableArray = Assert.IsType<NullableTypeSyntax>(first.Type);
        Assert.IsType<ArrayTypeSyntax>(nullableArray.Element);

        var second = (FieldDeclaration)type.Members[1];
        var arrayOfNullable = Assert.IsType<ArrayTypeSyntax>(second.Type);
        Assert.IsType<NullableTypeSyntax>(arrayOfNullable.Element);
    }

    [Fact]
    public void ArrayCreationRemembersWhetherElementsWereWritten()
    {
        var sized = Assert.IsType<ArrayCreationExpression>(ParseExpr("new int[8]"));
        Assert.False(sized.HasElements);

        var listed = Assert.IsType<ArrayCreationExpression>(ParseExpr("new int[] { 1, 2 }"));
        Assert.True(listed.HasElements);
        Assert.Equal(2, listed.Elements.Count);

        var empty = Assert.IsType<ArrayCreationExpression>(ParseExpr("new int[] { }"));
        Assert.True(empty.HasElements);
        Assert.Empty(empty.Elements);
    }

    [Fact]
    public void EveryStatementFormIsRecognised()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            class T {
                static function m(xs: int[]) {
                    let i = 0;
                    if (i > 0) { i = 1; } else { i = 2; }
                    while (i < 3) { i++; }
                    do { i--; } while (i > 0);
                    for (let j = 0; j < 3; j++) { i += j; }
                    foreach (const x in xs) { i += x; }
                    switch (i) { case 1: break; case 2: case 3: continue; default: break; }
                    try { i = 1; } catch (Error e) { i = 2; } finally { i = 3; }
                    ;
                    return;
                }
            }
            """);

        Assert.Empty(diagnostics.Items);
        var method = (MethodDeclaration)((TypeDeclaration)unit.Types[0]).Members[0];
        IReadOnlyList<Statement> body = method.Body!.Statements;

        Assert.IsType<LocalDeclarationStatement>(body[0]);
        Assert.IsType<IfStatement>(body[1]);
        Assert.IsType<WhileStatement>(body[2]);
        Assert.IsType<DoWhileStatement>(body[3]);
        Assert.IsType<ForStatement>(body[4]);
        Assert.IsType<ForeachStatement>(body[5]);
        Assert.IsType<SwitchStatement>(body[6]);
        Assert.IsType<TryStatement>(body[7]);
        Assert.IsType<EmptyStatement>(body[8]);
        Assert.IsType<ReturnStatement>(body[9]);
    }

    [Fact]
    public void SeveralCaseLabelsCanShareOneBody()
    {
        (CompilationUnitSyntax unit, _) = ParseUnit(
            "class T { static void m(i: int) { switch (i) { case 1: case 2: return; } } }");

        var method = (MethodDeclaration)((TypeDeclaration)unit.Types[0]).Members[0];
        var switchStatement = (SwitchStatement)method.Body!.Statements[0];

        Assert.Single(switchStatement.Sections);
        Assert.Equal(2, switchStatement.Sections[0].Labels.Count);
    }

    [Fact]
    public void ADeclarationAndAnExpressionStatementAreToldApart()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            class T { static function m(thing: Thing) { const other = thing; thing.Go(); } }
            """);

        Assert.Empty(diagnostics.Items);
        var method = (MethodDeclaration)((TypeDeclaration)unit.Types[0]).Members[0];

        Assert.IsType<LocalDeclarationStatement>(method.Body!.Statements[0]);
        Assert.IsType<ExpressionStatement>(method.Body.Statements[1]);
    }

    [Fact]
    public void EnumsFlagsAndFunctionTypesAreRead()
    {
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            enum Colour : int { Red = 1, Green, Blue }
            flags Access { None = 0, Read = 1, Write = 2 }
            type Handler = (value: int) => void;
            """);

        Assert.Empty(diagnostics.Items);

        var colour = Assert.IsType<EnumDeclaration>(unit.Types[0]);
        Assert.False(colour.IsFlags);
        Assert.Equal(3, colour.Members.Count);

        Assert.True(Assert.IsType<EnumDeclaration>(unit.Types[1]).IsFlags);
        Assert.Single(Assert.IsType<DelegateDeclaration>(unit.Types[2]).Parameters);
    }

    [Fact]
    public void AParseErrorDoesNotSwallowTheRestOfTheFile()
    {
        // One missing brace should report one problem, not turn everything after it into noise.
        (CompilationUnitSyntax unit, DiagnosticBag diagnostics) = ParseUnit("""
            class Broken { static void m() { int x = ; } }
            class Fine { }
            """);

        Assert.NotEmpty(diagnostics.Items);
        Assert.Contains(unit.Types, t => t.Name == "Fine");
    }

    [Theory]
    [InlineData("class A { public constructor() { } }", "a constructor is named as its type, as in C#")]
    [InlineData("class A { public run(): void { } }", "a method is written with 'function'")]
    [InlineData("const f = (x: int) { return x; };", "a function written in place takes '=>'")]
    [InlineData("let x;", "'x' has no type and no value")]
    [InlineData("using Clock = System.DateTime;", "a type is named with 'type'")]
    public void OneSpellingOfEachIsRefused(string source, string message)
    {
        // Each has one way to be written: `A(...)`, `function name(...)`, `(x) => { }`, `let x: int;`
        (_, DiagnosticBag diagnostics) = ParseUnit(source);

        Assert.Contains(diagnostics.Items, d => d.Message == message);
    }

    [Fact]
    public void TheWholeCorpusParsesWithoutADiagnostic()
    {
        // The examples compile under the C++ implementation, so anything reported here is this
        // parser being wrong rather than the source being wrong.
        string corpus = Path.Combine(AppContext.BaseDirectory, "corpus");
        string[] files = Directory.GetFiles(corpus, "*.asl", SearchOption.AllDirectories);

        Assert.True(files.Length > 20, $"expected the example corpus, found {files.Length} files");

        var failures = new List<string>();
        int types = 0;

        foreach (string path in files)
        {
            var file = new SourceFile(Path.GetFileName(path), File.ReadAllText(path));
            var diagnostics = new DiagnosticBag();
            CompilationUnitSyntax unit = Parser.Parse(file, diagnostics);
            types += unit.Types.Count;

            if (diagnostics.Count > 0)
            {
                failures.Add($"{file.Name}: {diagnostics.Items[0].Format(file)}");
            }
        }

        Assert.True(
            failures.Count == 0,
            $"{failures.Count}/{files.Length} files failed:{Environment.NewLine}"
                + string.Join(Environment.NewLine, failures.Take(12)));

        Assert.True(types > 30, $"only {types} types across the corpus");
    }
}
