namespace ASL.Tests.Unit;

using ASL.Lexing;
using ASL.Semantics;

/// <summary>Writing ASL: every diagnostic the compiler reports, made by a source that has exactly that mistake; keywords
/// that are names where they declare nothing; enum operators; every literal form; and real source broken in every way
/// a token can be, which the compiler reports and never crashes on.</summary>
public class SyntaxTests
{
    public static TheoryData<string> Reported => new([.. Samples.Keys.Select(id => id.ToString())]);

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Reported))]
    public void EachDiagnosticIsReportedForItsMistake(string name)
    {
        DiagId id = Enum.Parse<DiagId>(name);
        IReadOnlyList<Diagnostic> found = Diagnose(Samples[id]);
        Assert.True(found.Any(d => d.Id == id),
            $"{id} not reported; got: {string.Join("; ", found.Select(d => d.Id + " " + d.Message))}");
    }

    [Theory]
    // On the line before, on the line itself, and before a statement of several lines (a hook's deps lines under it)
    [InlineData("function f(a: bool, b: bool): int {\n    // asl-ignore nested-ternary\n    return a ? 1 : b ? 2 : 3;\n}")]
    [InlineData("function f(a: bool, b: bool): int {\n    return a ? 1 : b ? 2 : 3; // asl-ignore\n}")]
    [InlineData("import { Tag } from React; import { View } from React.Native; import { useCallback } from React.Hooks;\nfunction C(n: int): Tag {\n    // asl-ignore hook-extra-deps\n    const f = useCallback(() => {\n        return 1;\n    }, [n]);\n    return <View onLayout={f} />;\n}")]
    [InlineData("// asl-disable lint/nested-ternary\nfunction f(a: bool, b: bool): int { return a ? 1 : b ? 2 : 3; }")]
    public void AnIgnoreCommentQuietsTheLintItCovers(string source)
    {
        IReadOnlyList<Diagnostic> found = Diagnose(source);
        Assert.True(!found.Any(d => DiagTable.Of(d.Id).Category == DiagCategory.Lint),
            "reported: " + string.Join("; ", found.Select(d => d.Id + " " + d.Message)));
    }

    [Theory]
    // A state read later, in a timer the effect starts, is the state then (the same object every render): not a dependency;
    // read as the effect runs it is (the list says when to run again)
    [InlineData("const id = setInterval(() => { const v = n.value; }, 100); return () => { clearInterval(id); };", false)]
    [InlineData("const v = n.value;", true)]
    public void AStateReadLaterInAnEffectNeedsNoListing(string effect, bool reported)
    {
        IReadOnlyList<Diagnostic> found = Diagnose("import { Tag } from React; import { View } from React.Native; import { useState, useEffect } from React.Hooks;\n" +
            "function C(): Tag {\n    const n = useState(0);\n    useEffect(() => { " + effect + " }, []);\n    return <View />;\n}");
        Assert.Equal(reported, found.Any(d => d.Id == DiagId.HookMissingDeps));
    }

    [Fact]
    public void AScriptsOwnVariableReadByItsFunctionsIsUsed()
    {
        IReadOnlyList<Diagnostic> found = Diagnose("const ids = [1, 2];\nfunction count(): int { return ids.length; }\nconst unused = 3;\nreturn count();");
        Assert.DoesNotContain(found, d => d.Id == DiagId.UnusedLocal && d.Message.Contains("'ids'"));
        Assert.Contains(found, d => d.Id == DiagId.UnusedLocal && d.Message.Contains("'unused'"));
    }

    [Fact]
    public void AFunctionsOwnVariableOfTheSameNameIsNotTheScripts()
    {
        // By scope, as TypeScript's: the function reads its own `ids`, the script's is never read
        IReadOnlyList<Diagnostic> found = Diagnose("const ids = [1, 2];\nfunction count(): int { const ids = 3; return ids; }\nreturn count();");
        Assert.Single(found, d => d.Id == DiagId.UnusedLocal && d.Message.Contains("'ids'"));
    }

    [Theory]
    // As TypeScript's noUnusedLocals (typescript-go: checker.isUnreferencedVariableDeclaration, ast.accessKind): a plain
    // write is no read, a compound one is; `_` spares only a loop's variable
    [InlineData("function f(): int { let x = 0; x = 5; return 1; }", true)]
    [InlineData("function f(): int { let x = 0; x += 5; return 1; }", false)]
    [InlineData("function f(): int { let x = 0; x++; return 1; }", false)]
    [InlineData("function f(): int { const _x = 1; return 1; }", true)]
    [InlineData("function f(list: int[]): int { let n = 0; foreach (const _x in list) { n++; } return n; }", false)]
    public void AnUnusedLocalIsReportedAsTypeScriptDoes(string source, bool reported)
    {
        IReadOnlyList<Diagnostic> found = Diagnose(source);
        Assert.Equal(reported, found.Any(d => d.Id == DiagId.UnusedLocal));
    }

    [Fact]
    public void AnIgnoreCommentNamingAnotherRuleQuietsNothing()
    {
        IReadOnlyList<Diagnostic> found = Diagnose("function f(a: bool, b: bool): int {\n    // asl-ignore unused-local\n    return a ? 1 : b ? 2 : 3;\n}");
        Assert.Contains(found, d => d.Id == DiagId.NestedTernary);
    }

    [Fact]
    public void EveryDiagnosticHasASampleOrIsKnownNeverToBeReported()
    {
        // A new diagnostic gets a sample here when it is first reported; one taken out of use goes to NeverReported
        DiagId[] missing = [.. Enum.GetValues<DiagId>().Where(id => !Samples.ContainsKey(id) && !NeverReported.Contains(id))];
        Assert.True(missing.Length == 0, "no sample for: " + string.Join(", ", missing));
        Assert.Empty(Samples.Keys.Intersect(NeverReported));
    }

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("const a = Color.Red | Color.Green;", "'|' does not apply to 'Color' and 'Color'")]
    [InlineData("const a = Color.Red < Size.Small;", "'<' does not apply to 'Color' and 'Size'")]
    [InlineData("const a = Perm.Read | Color.Red;", "'|' does not apply to 'Perm' and 'Color'")]
    [InlineData("const a = ~Color.Red;", "'~' does not apply to 'Color'")]
    [InlineData("let p = Perm.Read; p |= Color.Red;", "'|=' does not apply to 'Perm' and 'Color'")]
    public void OnlyAFlagsEnumCombinesAndOnlyOneEnumIsOrdered(string body, string error)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => ASLScript.Forge(
            "enum Color { Red, Green } enum Size { Small } flags Perm { Read = 1, Write = 2 }\n" + body + "\nreturn 0;"));
        Assert.Contains(error, failed.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("<Text>=</Text>", "=")]
    [InlineData("<Text>==</Text>", "==")]
    [InlineData("<Text>=></Text>", "=>")]
    [InlineData("<Text>>=</Text>", ">=")]
    [InlineData("<Text>></Text>", ">")]
    [InlineData("<Text a={1}>=</Text>", "=")]
    [InlineData("<Text>{a}>{b}</Text>", ">")]
    public void TextRightAfterATagIsTextWhateverItsCharacters(string markup, string text)
    {
        List<Token> tokens = new Lexer(new SourceFile("t.asl", "const v = " + markup + ";"), new DiagnosticBag()).Tokenize();
        string source = "const v = " + markup + ";";
        Token[] texts = [.. tokens.Where(t => t.Kind == TokenKind.TagText)];
        Assert.Equal(text, string.Concat(texts.Select(t => source.Substring(t.Span.Start, t.Span.Length))));

        // The element closes: the statement's semicolon is code again
        Assert.Equal(TokenKind.Semicolon, tokens[^2].Kind);
    }

    [Theory]
    [InlineData("class C { public int age { get; set; } }")]
    [InlineData("class C { public int self[i: int] { get { return i; } } }")]
    [InlineData("class C { public static int operator +(a: C, b: C) { return 0; } }")]
    [InlineData("class C { public static implicit operator int(a: C) { return 0; } }")]
    [InlineData("class C { public static explicit operator byte(a: C) { return 0; } }")]
    [InlineData("int x = 1;")]
    [InlineData("string name(int a) { return \"x\"; }")]
    [InlineData("delegate int Pick(a: int);")]
    [InlineData("function f(params int[] items) { }")]
    [InlineData("function f(int... items) { }")]
    [InlineData("function f({int b = 1}) { }")]
    [InlineData("foreach (int x in [1]) { }")]
    [InlineData("class C { public C(): base() { } }")]
    [InlineData("class C { public function f(): int => 1; }")]
    public void UnknownDeclarationsAreRejected(string source)
    {
        Assert.Throws<ASLCompileException>(() => ASLScript.Forge(source));
    }

    [Fact]
    public void BrokenRealSourceIsReportedNeverCrashedOn()
    {
        // Every program of the corpus, each with tokens dropped, doubled or swapped: the compiler answers with
        // diagnostics or a script, and nothing else ever comes out of it
        var random = new Random(7);
        string[] files = Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "corpus"), "*.asl", SearchOption.TopDirectoryOnly);
        Assert.NotEmpty(files);
        foreach (string file in files)
        {
            string source = File.ReadAllText(file);
            var tokens = new Lexer(new SourceFile("f.asl", source), new DiagnosticBag()).Tokenize();
            for (int round = 0; round < 12; round++)
            {
                var broken = new System.Text.StringBuilder(source);
                Token picked = tokens[random.Next(tokens.Count - 1)];
                string text = source.Substring(picked.Span.Start, picked.Span.Length);
                switch (round % 3)
                {
                    case 0: broken.Remove(picked.Span.Start, picked.Span.Length); break;
                    case 1: broken.Insert(picked.Span.Start, text + " "); break;
                    default:
                        Token other = tokens[random.Next(tokens.Count - 1)];
                        broken.Insert(picked.Span.Start, source.Substring(other.Span.Start, other.Span.Length) + " ");
                        break;
                }

                try
                {
                    _ = Diagnose(broken.ToString());
                }
                catch (Exception crash)
                {
                    Assert.Fail($"{Path.GetFileName(file)} broken at {picked.Span.Start} ('{text}', round {round}) crashed: {crash}");
                }
            }
        }
    }

    // What compiling a source reports, warnings too
    private static IReadOnlyList<Diagnostic> Diagnose(string source)
    {
        Compilation library = StandardLibrary.Compiled;
        lock (library)
        {
            var compilation = new Compilation(library);
            compilation.AddSource(new SourceFile("sample.asl", source));
            compilation.Declare();
            compilation.BindBodies();
            return [.. compilation.Diagnostics.Items];
        }
    }

    // In the table and never reported: none, and the fallback for an id out of range. A new diagnostic gets a sample when
    // it is first reported.
    private static readonly HashSet<DiagId> NeverReported = [DiagId.None, DiagId.InternalError];

    private static readonly Dictionary<DiagId, string> Samples = new()
    {
        [DiagId.UnexpectedCharacter] = "const a = 1 § 2;",
        [DiagId.UnterminatedComment] = "const a = 1; /* never closed",
        [DiagId.InvalidEscape] = "const s = \"a\\qb\";",
        [DiagId.MalformedNumber] = "const n = 12abc;",
        [DiagId.NumberOutOfRange] = "const n = 99999999999999999999;",
        [DiagId.MixedAutoAccessor] = "class A { public p: int { public get; public set { } } }",
        [DiagId.WriteOnlyAuto] = "class A { public p: int { public set; } }",
        [DiagId.StaticTypeUsed] = "static class U { public static function k(): int { return 1; } } function f(): int { const u: U = null; return 1; }",
        [DiagId.DuplicateMember] = "const o = { a: 1, a: 2 };",
        [DiagId.AwaitOutsideAsync] = "function f(p: Promise<int>): int { return await p; }",
        [DiagId.BitPatternWidened] = "const l: long = 0xFFFFFFFF;",
        [DiagId.AsyncNotPromise] = "async function f(): int { return 1; }",
        [DiagId.AwaitNotHere] = "async function f(p: Promise<bool>): Promise<int> { do { } while (await p); return 1; }",
        [DiagId.UnknownModule] = "import { Thing } from No.Such.Place; const t: Thing = null;",
        [DiagId.UnknownName] = "const a = nope + 1;",
        [DiagId.UnknownMember] = "class A { } const v = new A().nope;",
        [DiagId.Inaccessible] = "class A { private x = 1; } const v = new A().x;",
        [DiagId.DuplicateLocal] = "function f(): int { const a = 1; const a = 2; return a; }",
        [DiagId.CyclicBase] = "class A extends B { } class B extends A { }",
        [DiagId.ExtendsFinal] = "final class A { } class B extends A { }",
        [DiagId.StructInItself] = "struct A { public b: B; } struct B { public a: A; }",
        [DiagId.StructHasBase] = "class A { } struct S extends A { }",
        [DiagId.AbstractInConcrete] = "class A { public abstract function f(): int; }",
        [DiagId.NotImplemented] = "interface I { function f(): int; } class A implements I { }",
        [DiagId.NewAbstract] = "abstract class A { } const a = new A();",
        [DiagId.ConstraintNotMet] = "class Box<T extends Exception> { } const b = new Box<int>();",
        [DiagId.NotAnException] = "class A { } function f() { throw new A(); }",
        [DiagId.VoidNotAllowed] = "function f() { } const a = f();",
        [DiagId.CannotConvert] = "const a: int = \"x\";",
        [DiagId.NeedsCast] = "const a: int = 1.5;",
        [DiagId.NotAssignable] = "function f(): int { return 1; } f()++;",
        [DiagId.ConditionNotBool] = "if (\"yes\") { }",
        [DiagId.NoSuchOperator] = "class A { } const a = new A() * 2;",
        [DiagId.NotCallable] = "class A { public function f(): int { return 1; } } const s = \"x\" + new A().f;",
        [DiagId.NoMatchingOverload] = "function f(a: int): int { return a; } const v = f(\"x\");",
        [DiagId.AmbiguousCall] = "class Hero { } function f(a: string): int { return 1; } function f(a: Hero): int { return 2; } const v = f(null);",
        [DiagId.StaticThroughInstance] = "class A { public static function s(): int { return 1; } } const v = new A().s();",
        [DiagId.InstanceThroughType] = "class A { public function m(): int { return 1; } } const v = A.m();",
        [DiagId.SelfInStatic] = "class A { public x = 1; public static function s(): int { return self.x; } }",
        [DiagId.SuperWithoutBase] = "class A { public function f(): int { return super.f(); } }",
        [DiagId.NotIndexable] = "const a = true; const b = a[0];",
        [DiagId.NotEnumerable] = "foreach (const x in 5) { }",
        [DiagId.NotDisposable] = "function f() { using (const x = 5) { } }",
        [DiagId.BadDestructure] = "class P { public x = 1; } const ps = [new P()]; foreach (const [a, b] in ps) { }",
        [DiagId.RefArgNotVariable] = "function f(ref a: int) { a = 1; } f(ref 3);",
        [DiagId.RefModeMismatch] = "type R = (ref a: int) => void; const r: R = (ref a: int) => { a = 1; };",
        [DiagId.ReturnValueInVoid] = "function f(): void { return 1; }",
        [DiagId.MissingReturnValue] = "function f(): int { return; }",
        [DiagId.HandlerMismatch] = "const f: (a: int) => int = (a: int, b: int) => a;",
        [DiagId.TypeArgumentCount] = "import { List } from System.Collections; const l = new List<int, int>();",
        [DiagId.NotAllPathsReturn] = "function f(a: int): int { if (a > 0) { return 1; } }",
        [DiagId.OutNotAssigned] = "function f(out a: int) { }",
        [DiagId.BreakOutsideLoop] = "function f() { break; }",
        [DiagId.ContinueOutsideLoop] = "function f() { continue; }",
        [DiagId.BadIteratorReturn] = "import { Map } from System.Collections; function f(): Map<int, int> { yield 1; }",
        [DiagId.IteratorReturnValue] = "function f(): Iterable<int> { yield 1; return 2; }",
        [DiagId.RethrowOutsideCatch] = "function f() { throw; }",
        [DiagId.CapturedReassigned] = "function f(): Iterable<int> { let a = 1; const g = () => a; a = 2; yield g(); }",
        [DiagId.NotADelegate] = "const a = 5; const b = a();",
        [DiagId.UnexpectedToken] = "const = ;",
        [DiagId.DuplicateDeclaration] = "class A { } class A { }",
        [DiagId.UnresolvedName] = "const a: Nope = null;",
        [DiagId.UnterminatedLiteral] = "const s = \"abc",
        [DiagId.MalformedCharLiteral] = "const c = '';",
        [DiagId.NotConstant] = "function f(): int { return 1; } enum E { A = f() }",
        [DiagId.ModifierOutsideClass] = "public static function f(): int { return 1; }",
        [DiagId.NotAStatement] = "function f(a: int) { a + 2; }",
        [DiagId.DuplicateModifier] = "class A { public public function f(): int { return 1; } }",
        [DiagId.ConflictingAccess] = "class A { public private function f(): int { return 1; } }",
        [DiagId.DuplicateParameter] = "function f(a: int, a: int): int { return a; }",
        [DiagId.VarargsNotLast] = "function f(...a: int[], b: int): int { return b; }",
        [DiagId.BadEnumBacking] = "enum E: string { A }",
        [DiagId.BaseNotClass] = "interface I { } class C extends I { }",
        [DiagId.NotAnInterface] = "class A { } class C implements A { }",
        [DiagId.MissingBody] = "class A { public function f(): int; }",
        [DiagId.PrivateVirtual] = "class A { private virtual function f(): int { return 1; } }",
        [DiagId.OverrideAccess] = "class A { public virtual function f(): int { return 1; } } class B extends A { protected override function f(): int { return 2; } }",
        [DiagId.StaticOnInterface] = "interface I { static function f(): int; }",
        [DiagId.BodyInInterface] = "interface I { function f(): int { return 1; } }",
        [DiagId.NothingToOverride] = "class A { public override function f(): int { return 1; } }",
        // The language's lint (Semantics/Linter)
        [DiagId.NestedTernary] = "function f(a: bool, b: bool): int { return a ? 1 : b ? 2 : 3; }",
        [DiagId.UnusedLocal] = "function f(): int { const unused = 1; return 2; }",
        [DiagId.UnusedImport] = "import { List } from System.Collections; function f(): int { return 1; }",
        [DiagId.Unreachable] = "function f(): int { return 1; const a = 2; }",
        [DiagId.ElseAfterReturn] = "function f(a: bool): int { if (a) { return 1; } else { return 2; } }",
        [DiagId.HookPosition] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(a: bool): Tag { if (a) { const n = useState(0); n.set(1); } return <View />; }",
        [DiagId.HookOutsideComponent] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function f(): int { const n = useState(0); n.set(1); return 1; }",
        [DiagId.HookMissingDeps] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(n: int): Tag { const f = useCallback(() => n, []); return <View onLayout={f} />; }",
        [DiagId.HookExtraDeps] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(n: int): Tag { const f = useCallback(() => 1, [n]); return <View onLayout={f} />; }",
        [DiagId.InlineHandler] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(): Tag { return <View onLayout={(e: any) => { }} />; }",
        [DiagId.InlineStyle] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(): Tag { return <View style={{ width: 10 }} />; }",
        [DiagId.HookInAttribute] = "import { Tag } from React; import { View } from React.Native; import { useState, useCallback, useContext } from React.Hooks; function C(): Tag { return <View style={useContext(null)} />; }",
        [DiagId.UnknownAttribute] = "@NoSuchThing class A { }",
        [DiagId.ReadInOwnInitializer] = "function call(f: () => void): int { f(); return 1; } const id = call(() => { const seen = id; });",
        [DiagId.RawStringLines] = "const s = \"\"\"a\n  b\"\"\";",
        [DiagId.BadAttributeArgument] = "import { Attribute } from System; class Tag extends Attribute { public Tag(name: string) { } } const n = \"x\"; @Tag(n) class A { }",
        [DiagId.ObsoleteUse] = "class A { @Obsolete(\"use g\") public static function f() { } } function run() { A.f(); }",
        [DiagId.FormatArguments] = "function f(): string { return string.format(\"{0} {1}\", 1); }",
        [DiagId.UnusedResult] = "function f(name: string) { name.toUpper(); }",
        [DiagId.NotAwaited] = "async function g(): Promise<int> { return 1; } async function f(): Promise<void> { g(); }",
        [DiagId.SelfAssignment] = "function f(a: int): int { let b = a; b = b; return b; }",
        [DiagId.SelfComparison] = "function f(a: int): bool { return a == a; }",
        [DiagId.UnusedPrivate] = "class A { private secret = 1; }",
        [DiagId.IntegerDivision] = "function f(a: int): double { return a / 2; }",
    };

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["k01_declaring_keywords_as_names"] = ("true 4 5 3 2 3 6", """
            flags Perm { Read = 1, Write = 2, Run = 4 }
            class Shout { public signal: int = 2; public function module(): int { return 3; } }
            function use(delegate: int, implicit: int): int { return delegate + implicit; }
            const flags = new bool[2];
            flags[1] = true;
            let signal = 0;
            signal += 4;
            const module = { explicit: 5 };
            const s = new Shout();
            const p = Perm.Write | Perm.Run;
            return "" + flags[1] + " " + signal + " " + module.explicit + " " + use(1, 2) + " " + s.signal + " " + s.module() + " " + (int)p;
            """),
        ["s01_functions_join_as_csharp_delegates"] = ("hud90 | hud90 hud-5 | named90 mine90 inline90 named90 inline-5 died | 20 true", """
            type HpChanged = (hp: int) => void;

            class Health {
                public changed: Action<int> = null;
                public died: Action = null;
                public named: HpChanged = null;
                private hp = 100;
                public function damage(n: int) {
                    self.hp -= n;
                    if (self.changed != null) { self.changed(self.hp); }
                    if (self.named != null) { self.named(self.hp); }
                    if (self.hp <= 0 && self.died != null) { self.died(); }
                }
            }

            class Hud {
                public log = "";
                public function onHp(hp: int) { self.log += $"hud{hp} "; }
            }

            let log = "";
            function onHp(hp: int) { log += $"named{hp} "; }

            const health = new Health();
            const hud = new Hud();
            const other = new Hud();
            health.changed += hud.onHp;
            health.changed += other.onHp;
            health.changed += onHp;
            const mine: Action<int> = hp => { log += $"mine{hp} "; };
            health.changed += mine;
            health.changed += hp => { log += $"inline{hp} "; };
            health.named += onHp;
            health.died += () => { log += "died "; };
            health.damage(10);
            health.changed -= hud.onHp;
            health.changed -= mine;
            health.changed -= onHp;
            health.named -= onHp;
            health.damage(95);
            const f: Func<int, int> = x => x + 1;
            const g: Func<int, int> = f + (x => x * 10);
            return hud.log + "| " + other.log + "| " + log + "| " + g(2) + " " + (health.named == null);
            """),
        ["s02_invoke_of_a_function_and_of_null"] = ("a2 ", """
            let changed: Action<int> = null;
            let log = "";
            changed?.invoke(1);
            changed += n => { log += $"a{n} "; };
            changed?.invoke(2);
            return log;
            """),
        ["s03_a_joined_function_calls_those_there_when_it_started"] = ("first1 second2 ", """
            class Box {
                public on: Action<string> = null;
                public log = "";
                public function first(t: string) { self.log += "first" + t + " "; self.on -= self.first; self.on += self.second; }
                public function second(t: string) { self.log += "second" + t + " "; }
            }
            const b = new Box();
            b.on += b.first;
            b.on?.invoke("1");
            b.on?.invoke("2");
            return b.log;
            """),
        ["s05_minus_takes_out_the_last_run_of_its_functions"] = ("a1 ga1 a1 b2 gb2 true", """
            let log = "";
            const f: Action<int, string> = (n, t) => { log += $"{t}{n} "; };
            const g: Action<int, string> = (n, t) => { log += $"g{t}{n} "; };
            let e: Action<int, string> = null;
            e += f;
            e += g;
            e += f;
            e(1, "a");
            e -= f;
            e(2, "b");
            e -= f + g;
            return log + (e == null);
            """),
        ["s04_in_place_operator_on_a_generic_class"] = ("2y", """
            class Bag<T> {
                public n = 0;
                public last: T;
                public operator +=(x: T) { self.n++; self.last = x; }
            }
            const b = new Bag<string>();
            b += "x";
            b += "y";
            return $"{b.n}{b.last}";
            """),
        ["k02_keywords_still_declare"] = ("2 3", """
            flags Perm { Read = 1, Write = 2 }
            const flags = Perm.Read | Perm.Write;
            return "" + (int)Perm.Write + " " + (int)flags;
            """),
        ["k03_ref_and_out_as_names"] = ("xy 2 1 6 z4 3", """
            function fill(out a: int, ref b: int) { a = 1; b += 1; }
            function take(out: string, ref: int): string { return out + ref; }
            let out = "x";
            out += "y";
            let ref = 2;
            let n = 0;
            let m = 5;
            fill(out n, ref m);
            const box = { out: 3 };
            return out + " " + ref + " " + n + " " + m + " " + take("z", 4) + " " + box.out;
            """),
        // An `any` goes where a union is wanted, as TypeScript's does: held as the union is (a string here), unboxed as it runs
        ["u01_any_into_a_union"] = ("is b is a 7", """
            function f(p: "a" | "b"): string { return p == "a" ? "is a" : "is b"; }
            function g(k: "x" | int): string { return "" + k; }
            const b: any = "b";
            const a: any = "a";
            const seven: any = 7;
            return f(b) + " " + f(a) + " " + g(seven);
            """),
        ["e01_flags_combine"] = ("6 true 2 false true", """
            flags Perm { None = 0, Read = 1, Write = 2, Run = 4 }
            let p = Perm.Read | Perm.Write;
            const has = (p & Perm.Write) == Perm.Write;
            p |= Perm.Run;
            p &= ~Perm.Read;
            const x = p ^ Perm.Run;
            p ^= Perm.Write;
            const none = p == Perm.None;
            p = Perm.None;
            return "" + 6 + " " + has + " " + (int)x + " " + none + " " + (p == Perm.None);
            """),
        ["e02_enums_ordered"] = ("true true false Blue", """
            enum Color { Red, Green, Blue }
            function highest(a: Color, b: Color): Color { return a > b ? a : b; }
            return "" + (Color.Green > Color.Red) + " " + (Color.Blue >= Color.Blue) + " " + (Color.Red > Color.Blue) + " " + highest(Color.Blue, Color.Green);
            """),
        ["l01_integer_literals"] = ("31 5 1000000 10000000000 255 -7", """
            const hex = 0x1F;
            const bin = 0b101;
            const big = 1_000_000;
            const wide = 10_000_000_000;
            const mask = 0xFF;
            const negative = -7;
            return "" + hex + " " + bin + " " + big + " " + wide + " " + mask + " " + negative;
            """),
        ["l02_real_literals"] = ("1.5 2.5 1000.0 0.015 0.5 true", """
            const f = 1.5f;
            const d = 2.5;
            const e = 1e3;
            const small = 1.5e-2;
            const half = 0.5 + 0;
            return "" + f + " " + d + " " + e + " " + small + " " + 0.5 + " " + (half == 0.5);
            """),
        ["l03_char_literals"] = ("a 10 A 39 92", """
            const a = 'a';
            const n = '\n';
            const u = 'A';
            const q = '\'';
            const b = '\\';
            return "" + a + " " + (int)n + " " + u + " " + (int)q + " " + (int)b;
            """),
        ["l04_string_literals"] = ("[a\tb] [\"q\"] [A] 5 [x\\y] true", """
            const tab = "a\tb";
            const quoted = "\"q\"";
            const unicode = "A";
            const lines = "a\nb\nc";
            const slash = "x\\y";
            const empty = "";
            return "[" + tab + "] [" + quoted + "] [" + unicode + "] " + lines.length + " [" + slash + "] " + (empty.length == 0);
            """),
        ["l05_bool_and_null"] = ("true false null true", """
            const t = true;
            const f = false;
            const n: string = null;
            return "" + t + " " + f + " " + (n == null ? "null" : n) + " " + (t != f);
            """),
    };
}
