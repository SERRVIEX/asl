//! The C# `Tests/Unit` tests of the compiler: `SyntaxTests`, `LexerTests`, `ParserTests`, `DeclarationTests`,
//! `ExpressionTests`, `TypeSystemTests`, `BindingTests` and `ProductionTests` (the optimisation and release ones
//! are `optimisation.rs`). Each C# method is counted under its full name, one case per theory row; the tables
//! (SyntaxTests' samples and cases, the `[InlineData]` rows) are read from the C# files at test time.

mod support;

use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use asl::diagnostics::{DiagCategory, DiagId, DiagTable, Diagnostic, DiagnosticBag, Severity};
use asl::lexing::lexer::Lexer;
use asl::lexing::token::Token;
use asl::lexing::token_kind::TokenKind;
use asl::parsing::parser::Parser;
use asl::scripting::asl_expression::ASLExpression;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::scripting::asl_script_create::ASLScriptError;
use asl::scripting::standard_library::StandardLibrary;
use asl::semantics::compilation::Compilation;
use asl::semantics::symbol::*;
use asl::semantics::r#type::*;
use asl::source::{LineColumn, SourceFile};
use asl::syntax::declarations::*;
use asl::syntax::expressions::*;
use asl::syntax::node::*;
use asl::syntax::statements::*;
use support::cs::{tests_dir, CsFile, Val};
use support::*;

// ---- What the tests share

fn label(method: &str) -> String {
    format!("ASL.Tests.Unit.{method}")
}

/// A C# `[Fact]` (`Class.Method`): `body` one case, a panic in it the failure.
fn unit(method: &str, body: fn()) {
    fact(&label(method), move || {
        body();
        Ok(())
    });
}

/// A C# theory: `rows` its cases, `body` run on each, a panic in it the case's failure.
fn theory<C: Send + 'static>(method: &str, rows: Vec<(String, C)>, body: fn(&C)) {
    assert!(!rows.is_empty(), "no rows for {method}");
    run_table(&label(method), rows, move |_, row| {
        body(row);
        Ok(())
    });
}

/// The `[InlineData]` rows of a C# test file's method, each named by its values.
fn inline_rows(file: &CsFile, method: &str) -> Vec<(String, Vec<Val>)> {
    file.rows(method)
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let shown: Vec<String> = row.iter().map(|v| format!("{v:?}")).collect();
            (format!("#{i} {}", shown.join(", ").chars().take(80).collect::<String>()), row.clone())
        })
        .collect()
}

fn boolean(v: &Val) -> bool {
    match v {
        Val::Raw(r) if r == "true" => true,
        Val::Raw(r) if r == "false" => false,
        other => panic!("not a bool: {other:?}"),
    }
}

fn number(v: &Val) -> f64 {
    match v {
        Val::Raw(r) => r.trim_end_matches(['d', 'D']).parse().unwrap_or_else(|_| panic!("not a number: {r}")),
        other => panic!("not a number: {other:?}"),
    }
}

/// C#'s `Assert.Equal(expected, actual, precision)`: both rounded to that many decimal places.
fn near(expected: f64, actual: f64, places: i32) -> bool {
    let scale = 10f64.powi(places);
    (expected * scale).round_ties_even() == (actual * scale).round_ties_even()
}

/// The C# implementation.
fn csharp_asl() -> PathBuf {
    tests_dir().parent().expect("csharp").to_path_buf()
}

fn walk(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for path in paths {
        if path.is_dir() {
            walk(&path, into);
        } else if path.extension().is_some_and(|e| e == "asl") {
            into.push(path);
        }
    }
}

/// The C# tests' `corpus` folder at the top (`SearchOption.TopDirectoryOnly`): the example programs.
fn corpus_examples() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(tests_dir().join("corpus"))
        .expect("the corpus")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "asl"))
        .collect();
    found.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    found
}

/// The C# `corpus/lib`: the library's sources, as the test project copies them.
fn corpus_library() -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(&csharp_asl().join("Library"), &mut found);
    found
}

/// Everything under the C# tests' output `corpus` (`SearchOption.AllDirectories`): the examples and their folders,
/// the library (`lib`) and the bridge (`bridge`), as the test project copies them there.
fn corpus_all() -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(&tests_dir().join("corpus"), &mut found);
    found.extend(corpus_library());
    if let Some(bridge) = support::cs::bridge_path() {
        found.push(bridge);
    }
    found
}

fn file_of(path: &Path) -> Rc<SourceFile> {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    Rc::new(SourceFile::new(name, std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))))
}

/// .NET's `System.Random(seed)` (the seeded, subtractive generator), so a test drawing from one draws the C#'s numbers.
struct NetRandom {
    seeds: [i32; 56],
    next: usize,
    next_p: usize,
}

impl NetRandom {
    fn new(seed: i32) -> NetRandom {
        let mut seeds = [0i32; 56];
        let subtraction = if seed == i32::MIN { i32::MAX } else { seed.abs() };
        let mut mj = 161_803_398 - subtraction;
        seeds[55] = mj;
        let mut mk = 1i32;
        let mut ii = 0usize;
        for _ in 1..55 {
            ii += 21;
            if ii >= 55 {
                ii -= 55;
            }
            seeds[ii] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(i32::MAX);
            }
            mj = seeds[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                let mut n = i + 30;
                if n >= 55 {
                    n -= 55;
                }
                seeds[i] = seeds[i].wrapping_sub(seeds[1 + n]);
                if seeds[i] < 0 {
                    seeds[i] = seeds[i].wrapping_add(i32::MAX);
                }
            }
        }
        NetRandom { seeds, next: 0, next_p: 21 }
    }

    fn sample(&mut self) -> f64 {
        let mut next = self.next + 1;
        if next >= 56 {
            next = 1;
        }
        let mut next_p = self.next_p + 1;
        if next_p >= 56 {
            next_p = 1;
        }
        let mut drawn = self.seeds[next].wrapping_sub(self.seeds[next_p]);
        if drawn == i32::MAX {
            drawn -= 1;
        }
        if drawn < 0 {
            drawn = drawn.wrapping_add(i32::MAX);
        }
        self.seeds[next] = drawn;
        self.next = next;
        self.next_p = next_p;
        drawn as f64 * (1.0 / i32::MAX as f64)
    }

    /// `Next(max)`.
    fn below(&mut self, max: i32) -> i32 {
        (self.sample() * max as f64) as i32
    }

    /// `Next(min, max)`.
    fn between(&mut self, min: i32, max: i32) -> i32 {
        (self.sample() * (max - min) as f64) as i32 + min
    }
}

// ---- The lexer

fn lex(source: &str) -> (Vec<Token>, DiagnosticBag, Rc<SourceFile>) {
    let file = Rc::new(SourceFile::new("test.asl", source));
    let mut diagnostics = DiagnosticBag::new();
    let tokens = Lexer::new(&file, &mut diagnostics).tokenize();
    (tokens, diagnostics, file)
}

fn kinds(source: &str) -> Vec<TokenKind> {
    lex(source).0.iter().map(|t| t.kind).collect()
}

fn text_of(token: &Token, file: &SourceFile) -> String {
    token.text_in(file).to_string()
}

fn has(diagnostics: &DiagnosticBag, id: DiagId) -> bool {
    diagnostics.items().iter().any(|d| d.id == id)
}

use TokenKind as K;

#[test]
fn lexer_facts() {
    unit("LexerTests.EveryStreamEndsWithExactlyOneEndOfFile", || {
        let tokens = lex("const x = 1;").0;
        assert_eq!(tokens.last().unwrap().kind, K::EndOfFile);
        assert_eq!(tokens.iter().filter(|t| t.kind == K::EndOfFile).count(), 1);
    });
    unit("LexerTests.KeywordsAndIdentifiersAreTold_Apart", || {
        assert_eq!(kinds("class Foo { }"), [K::Class, K::Identifier, K::LeftBrace, K::RightBrace, K::EndOfFile]);
    });
    unit("LexerTests.PunctuationTakesTheLongestMatch", || {
        assert_eq!(kinds("<<="), [K::LessLessEqual, K::EndOfFile]);
        assert_eq!(kinds("<<"), [K::LessLess, K::EndOfFile]);
        assert_eq!(kinds("<="), [K::LessEqual, K::EndOfFile]);
        assert_eq!(kinds("<"), [K::Less, K::EndOfFile]);
    });
    unit("LexerTests.ThereIsNoRightShiftToken", || {
        assert_eq!(kinds(">>"), [K::Greater, K::Greater, K::EndOfFile]);
    });
    unit("LexerTests.ADotOnlyStartsAFractionWhenADigitFollows", || {
        assert_eq!(kinds("1.toString()"), [K::IntLiteral, K::Dot, K::Identifier, K::LeftParen, K::RightParen, K::EndOfFile]);
        assert_eq!(kinds("1.5"), [K::DoubleLiteral, K::EndOfFile]);
    });
    unit("LexerTests.DigitSeparatorsAreAllowedBetweenDigitsButNotAtTheEnd", || {
        assert!(lex("1_000_000").1.items().is_empty());
        assert!(has(&lex("1_000_").1, DiagId::MalformedNumber));
    });
    unit("LexerTests.ATypoGluedToALiteralIsReportedRatherThanSplit", || {
        let (tokens, diagnostics, _) = lex("1two");
        assert_eq!(tokens[0].kind, K::IntLiteral);
        assert_eq!(tokens[1].kind, K::EndOfFile);
        assert!(has(&diagnostics, DiagId::MalformedNumber));
    });
    unit("LexerTests.AnExponentWithNoDigitsBacktracksAndThenReadsAsABadSuffix", || {
        let (tokens, diagnostics, file) = lex("1e");
        assert!(has(&diagnostics, DiagId::MalformedNumber));
        assert_eq!(text_of(&tokens[0], &file), "1e");
        assert_eq!(tokens[1].kind, K::EndOfFile);
    });
    unit("LexerTests.StringsAndCharactersCarryTheirQuotes", || {
        let (tokens, _, file) = lex("\"hi\" 'c'");
        assert_eq!(tokens[0].kind, K::StringLiteral);
        assert_eq!(text_of(&tokens[0], &file), "\"hi\"");
        assert_eq!(tokens[1].kind, K::CharLiteral);
    });
    unit("LexerTests.AnUnterminatedStringIsReportedAtTheOpeningQuote", || {
        assert!(has(&lex("\"never closed").1, DiagId::UnterminatedLiteral));
    });
    unit("LexerTests.BothUnicodeEscapeWidthsAreAccepted", || {
        assert!(lex("\"\\u00e9\"").1.items().is_empty());
        assert!(lex("\"\\U0001F600\"").1.items().is_empty());
        assert!(has(&lex("\"\\u12\"").1, DiagId::InvalidEscape));
    });
    unit("LexerTests.AnUnknownEscapeIsReportedButLexingContinues", || {
        let (tokens, diagnostics, _) = lex("\"a\\qb\"");
        assert!(has(&diagnostics, DiagId::InvalidEscape));
        assert_eq!(tokens[0].kind, K::StringLiteral);
    });
    unit("LexerTests.CommentsAreSkippedAndAnUnterminatedOneIsReported", || {
        assert_eq!(kinds("a // trailing\n"), [K::Identifier, K::EndOfFile]);
        assert_eq!(kinds("a /* gone */ b"), [K::Identifier, K::Identifier, K::EndOfFile]);
        assert!(has(&lex("/* never closed").1, DiagId::UnterminatedComment));
    });
    unit("LexerTests.ATokenKnowsWhetherALineBrokeBeforeIt", || {
        let tokens = lex("a\nb c").0;
        assert!(tokens[0].starts_line);
        assert!(tokens[1].starts_line);
        assert!(!tokens[2].starts_line);
    });
    unit("LexerTests.LessThanAfterAValueIsAComparisonNotAnElement", || {
        assert_eq!(kinds("a < b"), [K::Identifier, K::Less, K::Identifier, K::EndOfFile]);
        assert_eq!(kinds("List<int>"), [K::Identifier, K::Less, K::Int, K::Greater, K::EndOfFile]);
    });
    unit("LexerTests.AnElementsProseBecomesOneToken", || {
        let (tokens, _, file) = lex("return <Text>hello there</Text>;");
        let text = tokens.iter().find(|t| t.kind == K::TagText).unwrap();
        assert_eq!(text_of(text, &file), "hello there");
    });
    unit("LexerTests.AnEmbeddedExpressionInsideProseIsCodeAgain", || {
        let (tokens, _, file) = lex("return <Text>hi {name} there</Text>;");
        let texts: Vec<String> = tokens.iter().filter(|t| t.kind == K::TagText).map(|t| text_of(t, &file)).collect();
        assert_eq!(texts, ["hi ", " there"]);
        assert!(tokens.iter().any(|t| t.kind == K::Identifier && text_of(t, &file) == "name"));
    });
    unit("LexerTests.ASelfClosingElementLeavesChildrenModeImmediately", || {
        let tokens = lex("return <View/> + 1;").0;
        assert!(!tokens.iter().any(|t| t.kind == K::TagText));
        assert!(tokens.iter().any(|t| t.kind == K::Plus));
    });
    unit("LexerTests.AKeywordSpellingInsideATagIsAName", || {
        let (tokens, _, file) = lex("return <Button class={x}/>;");
        assert!(tokens.iter().any(|t| t.kind == K::Identifier && text_of(t, &file) == "class"));
        assert!(!tokens.iter().any(|t| t.kind == K::Class));
    });
    unit("LexerTests.NestedElementsAndBracesUnwindCorrectly", || {
        let (tokens, diagnostics, file) = lex("return <View width={f({a: 1})}><Text>x</Text></View>;");
        assert!(diagnostics.items().is_empty());
        let texts: Vec<String> = tokens.iter().filter(|t| t.kind == K::TagText).map(|t| text_of(t, &file)).collect();
        assert_eq!(texts, ["x"]);
    });
    unit("LexerTests.TheWholeCorpusLexesWithoutADiagnostic", || {
        let files = corpus_all();
        assert!(files.len() > 20, "expected the example corpus, found {} files", files.len());
        let mut failures = Vec::new();
        let mut token_count = 0;
        for path in &files {
            let file = file_of(path);
            let mut diagnostics = DiagnosticBag::new();
            let tokens = Lexer::new(&file, &mut diagnostics).tokenize();
            token_count += tokens.len();
            if diagnostics.count() > 0 {
                failures.push(format!("{}: {}", file.name(), diagnostics.items()[0].format(Some(&file))));
            }
            if tokens.iter().any(|t| t.kind == K::Unknown) {
                failures.push(format!("{}: produced an unknown token", file.name()));
            }
        }
        assert!(failures.is_empty(), "{}", failures.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
        assert!(token_count > 10_000, "only {token_count} tokens across the corpus");
    });
    unit("LexerTests.TheTokenSpansCoverTheSourceWithoutOverlapping", || {
        for path in corpus_examples().iter().take(10) {
            let file = file_of(path);
            let tokens = Lexer::new(&file, &mut DiagnosticBag::new()).tokenize();
            let mut previous_end = 0;
            for token in &tokens {
                assert!(token.span.start >= previous_end, "{}: {:?} at {:?} overlaps the token before it", file.name(), token.kind, token.span);
                assert!(token.span.end as usize <= file.text().len(), "{}: {:?} runs past the end", file.name(), token.kind);
                previous_end = token.span.end;
            }
        }
    });
}

#[test]
fn numeric_literals_take_their_kind_from_their_shape_and_suffix() {
    let file = CsFile::load("Unit/LexerTests.cs");
    theory("LexerTests.NumericLiteralsTakeTheirKindFromTheirShapeAndSuffix", inline_rows(&file, "NumericLiteralsTakeTheirKindFromTheirShapeAndSuffix"), |row| {
        let expected = row[1].str().rsplit('.').next().unwrap().trim().to_string();
        let got = lex(row[0].str()).0[0].kind;
        assert_eq!(format!("{got:?}"), expected, "{}", row[0].str());
    });
}

// ---- The parser

fn parse_unit(source: &str) -> (CompilationUnitSyntax, DiagnosticBag) {
    let file = Rc::new(SourceFile::new("test.asl", source));
    let mut diagnostics = DiagnosticBag::new();
    let unit = Parser::parse(&file, &mut diagnostics);
    (unit, diagnostics)
}

fn messages(diagnostics: &DiagnosticBag) -> String {
    diagnostics.items().iter().map(|d| d.to_string()).collect::<Vec<_>>().join("; ")
}

fn type_at(unit: &CompilationUnitSyntax, index: usize) -> &TypeDeclaration {
    match &unit.types[index] {
        MemberDeclaration::TypeDeclaration(declaration) => declaration,
        other => panic!("{} is not a type declaration", other.type_name()),
    }
}

fn method_at(declaration: &TypeDeclaration, index: usize) -> &MethodDeclaration {
    match &declaration.members[index] {
        MemberDeclaration::MethodDeclaration(method) => method,
        other => panic!("{} is not a method", other.type_name()),
    }
}

fn field_at(declaration: &TypeDeclaration, index: usize) -> &FieldDeclaration {
    match &declaration.members[index] {
        MemberDeclaration::FieldDeclaration(field) => field,
        other => panic!("{} is not a field", other.type_name()),
    }
}

fn body_of(method: &MethodDeclaration) -> &[Statement] {
    &method.body.as_ref().expect("a body").statements
}

fn parse_expr(expression: &str) -> Expression {
    let (unit, diagnostics) = parse_unit(&format!("class T {{ static function m() {{ let x = {expression}; }} }}"));
    assert!(diagnostics.count() == 0, "{}", messages(&diagnostics));
    let method = method_at(type_at(&unit, 0), 0);
    let Statement::LocalDeclarationStatement(declaration) = &body_of(method)[0] else { panic!("not a declaration") };
    declaration.declarators[0].initializer.clone().unwrap()
}

#[test]
fn parser_facts() {
    unit("ParserTests.AModuleItsImportsAndItsTypesAreRead", || {
        let (unit, diagnostics) = parse_unit(
            "module Game.Systems\nimport Game.Core;\nimport { Vector3, Quaternion } from Game.Math;\ntype Vec = Game.Math.Vector3;\n\npublic class Mover { }",
        );
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        assert_eq!(vec!["Game", "Systems"], unit.module_name);
        assert_eq!(2, unit.imports.len());
        assert_eq!(vec!["Vector3", "Quaternion"], unit.imports[1].names);
        assert_eq!("Vec", unit.types[0].name());
        assert_eq!("Mover", unit.types[1].name());
    });
    unit("ParserTests.ModifiersAreReadInAnyOrder", || {
        for source in ["public static class A { }", "static public class A { }"] {
            let (unit, _) = parse_unit(source);
            assert_eq!(Modifier::Public | Modifier::Static, unit.types[0].modifiers());
        }
    });
    unit("ParserTests.ClassMembersAreToldApartByTheirShape", || {
        let (unit, diagnostics) = parse_unit(
            "class Thing {\n    count: int;\n    name: string = \"x\";\n    Thing(n: int) { }\n    public function twice(v: int): int { return v * 2; }\n    static function nothing() { }\n}",
        );
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let members = &type_at(&unit, 0).members;
        assert!(matches!(members[0], MemberDeclaration::FieldDeclaration(_)));
        assert!(matches!(members[1], MemberDeclaration::FieldDeclaration(_)));
        assert!(matches!(members[2], MemberDeclaration::ConstructorDeclaration(_)));
        assert!(matches!(members[3], MemberDeclaration::MethodDeclaration(_)));
        assert!(matches!(members[4], MemberDeclaration::MethodDeclaration(_)));
    });
    unit("ParserTests.PrecedenceFollowsTheCallGraph", || {
        let Expression::BinaryExpression(sum) = parse_expr("a + b * c") else { panic!("not binary") };
        assert_eq!(TokenKind::Plus, sum.operator);
        assert!(matches!(sum.left, Some(Expression::NameExpression(_))));
        assert!(matches!(sum.right, Some(Expression::BinaryExpression(_))));
    });
    unit("ParserTests.BinaryOperatorsAreLeftAssociative", || {
        let Expression::BinaryExpression(outer) = parse_expr("a - b - c") else { panic!("not binary") };
        assert!(matches!(outer.left, Some(Expression::BinaryExpression(_))));
        assert!(matches!(outer.right, Some(Expression::NameExpression(_))));
    });
    unit("ParserTests.AssignmentIsRightAssociative", || {
        let Expression::AssignmentExpression(outer) = parse_expr("a = b = c") else { panic!("not an assignment") };
        assert!(matches!(outer.target, Some(Expression::NameExpression(_))));
        assert!(matches!(outer.value, Some(Expression::AssignmentExpression(_))));
    });
    unit("ParserTests.GenericArgumentsAndLessThanAreToldApart", || {
        let Expression::BinaryExpression(comparison) = parse_expr("a < b") else { panic!("not binary") };
        assert_eq!(TokenKind::Less, comparison.operator);
        let Expression::InvocationExpression(call) = parse_expr("Make<int>(1)") else { panic!("not a call") };
        let Some(Expression::NameExpression(target)) = &call.target else { panic!("not a name") };
        assert_eq!(1, target.type_arguments.len());
    });
    unit("ParserTests.AdjacentGreaterTokensBecomeARightShift", || {
        let Expression::BinaryExpression(shift) = parse_expr("a >> b") else { panic!("not binary") };
        assert_eq!(TokenKind::GreaterGreaterEqual, shift.operator);
    });
    unit("ParserTests.NestedGenericsClosingWithTwoBracketsAreNotAShift", || {
        let (unit, diagnostics) = parse_unit("class T { table: Map<string, List<int>>; }");
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        assert!(matches!(type_at(&unit, 0).members[0], MemberDeclaration::FieldDeclaration(_)));
    });
    unit("ParserTests.ArraysAndNullablesStackInTheOrderTheyWereWritten", || {
        let (unit, _) = parse_unit("class T { a: int[]?; b: int?[]; }");
        let declaration = type_at(&unit, 0);
        let Some(TypeSyntax::NullableTypeSyntax(nullable_array)) = &field_at(declaration, 0).r#type else { panic!("not nullable") };
        assert!(matches!(nullable_array.element, Some(TypeSyntax::ArrayTypeSyntax(_))));
        let Some(TypeSyntax::ArrayTypeSyntax(array_of_nullable)) = &field_at(declaration, 1).r#type else { panic!("not an array") };
        assert!(matches!(array_of_nullable.element, Some(TypeSyntax::NullableTypeSyntax(_))));
    });
    unit("ParserTests.ArrayCreationRemembersWhetherElementsWereWritten", || {
        let Expression::ArrayCreationExpression(sized) = parse_expr("new int[8]") else { panic!("not an array creation") };
        assert!(!sized.has_elements);
        let Expression::ArrayCreationExpression(listed) = parse_expr("new int[] { 1, 2 }") else { panic!("not an array creation") };
        assert!(listed.has_elements);
        assert_eq!(2, listed.elements.len());
        let Expression::ArrayCreationExpression(empty) = parse_expr("new int[] { }") else { panic!("not an array creation") };
        assert!(empty.has_elements);
        assert!(empty.elements.is_empty());
    });
    unit("ParserTests.EveryStatementFormIsRecognised", || {
        let (unit, diagnostics) = parse_unit(
            "class T {\n    static function m(xs: int[]) {\n        let i = 0;\n        if (i > 0) { i = 1; } else { i = 2; }\n        while (i < 3) { i++; }\n        do { i--; } while (i > 0);\n        for (let j = 0; j < 3; j++) { i += j; }\n        foreach (const x in xs) { i += x; }\n        switch (i) { case 1: break; case 2: case 3: continue; default: break; }\n        try { i = 1; } catch (Error e) { i = 2; } finally { i = 3; }\n        ;\n        return;\n    }\n}",
        );
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let body = body_of(method_at(type_at(&unit, 0), 0));
        assert!(matches!(body[0], Statement::LocalDeclarationStatement(_)));
        assert!(matches!(body[1], Statement::IfStatement(_)));
        assert!(matches!(body[2], Statement::WhileStatement(_)));
        assert!(matches!(body[3], Statement::DoWhileStatement(_)));
        assert!(matches!(body[4], Statement::ForStatement(_)));
        assert!(matches!(body[5], Statement::ForeachStatement(_)));
        assert!(matches!(body[6], Statement::SwitchStatement(_)));
        assert!(matches!(body[7], Statement::TryStatement(_)));
        assert!(matches!(body[8], Statement::EmptyStatement(_)));
        assert!(matches!(body[9], Statement::ReturnStatement(_)));
    });
    unit("ParserTests.SeveralCaseLabelsCanShareOneBody", || {
        let (unit, _) = parse_unit("class T { static void m(i: int) { switch (i) { case 1: case 2: return; } } }");
        let method = method_at(type_at(&unit, 0), 0);
        let Statement::SwitchStatement(switch_statement) = &body_of(method)[0] else { panic!("not a switch") };
        assert_eq!(1, switch_statement.sections.len());
        assert_eq!(2, switch_statement.sections[0].labels.len());
    });
    unit("ParserTests.ADeclarationAndAnExpressionStatementAreToldApart", || {
        let (unit, diagnostics) = parse_unit("class T { static function m(thing: Thing) { const other = thing; thing.Go(); } }");
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let statements = body_of(method_at(type_at(&unit, 0), 0));
        assert!(matches!(statements[0], Statement::LocalDeclarationStatement(_)));
        assert!(matches!(statements[1], Statement::ExpressionStatement(_)));
    });
    unit("ParserTests.EnumsFlagsAndFunctionTypesAreRead", || {
        let (unit, diagnostics) =
            parse_unit("enum Colour : int { Red = 1, Green, Blue }\nflags Access { None = 0, Read = 1, Write = 2 }\ntype Handler = (value: int) => void;");
        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let MemberDeclaration::EnumDeclaration(colour) = &unit.types[0] else { panic!("not an enum") };
        assert!(!colour.is_flags);
        assert_eq!(3, colour.members.len());
        let MemberDeclaration::EnumDeclaration(access) = &unit.types[1] else { panic!("not an enum") };
        assert!(access.is_flags);
        let MemberDeclaration::DelegateDeclaration(handler) = &unit.types[2] else { panic!("not a delegate") };
        assert_eq!(1, handler.parameters.len());
    });
    unit("ParserTests.AParseErrorDoesNotSwallowTheRestOfTheFile", || {
        let (unit, diagnostics) = parse_unit("class Broken { static void m() { int x = ; } }\nclass Fine { }");
        assert!(!diagnostics.items().is_empty());
        assert!(unit.types.iter().any(|t| t.name() == "Fine"));
    });
    // Each has one way to be written: `A(...)`, `function name(...)`, `(x) => { }`, `let x: int;`
    let file = CsFile::load("Unit/ParserTests.cs");
    theory("ParserTests.OneSpellingOfEachIsRefused", inline_rows(&file, "OneSpellingOfEachIsRefused"), |row| {
        let (_, diagnostics) = parse_unit(row[0].str());
        assert!(diagnostics.items().iter().any(|d| d.message == row[1].str()), "{}: {}", row[0].str(), messages(&diagnostics));
    });
    unit("ParserTests.TheWholeCorpusParsesWithoutADiagnostic", || {
        let files = corpus_all();
        assert!(files.len() > 20, "expected the example corpus, found {} files", files.len());
        let mut failures: Vec<String> = Vec::new();
        let mut types = 0;
        for path in &files {
            let file = file_of(path);
            let mut diagnostics = DiagnosticBag::new();
            let unit = Parser::parse(&file, &mut diagnostics);
            types += unit.types.len();
            if diagnostics.count() > 0 {
                failures.push(format!("{}: {}", file.name(), diagnostics.items()[0].format(Some(&*file))));
            }
        }
        assert!(failures.is_empty(), "{}/{} files failed:\n{}", failures.len(), files.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
        assert!(types > 30, "only {types} types across the corpus");
    });
}

// ---- Declarations

fn declared(sources: &[&str]) -> Compilation {
    let compilation = Compilation::new();
    for (i, source) in sources.iter().enumerate() {
        compilation.add_source_text(&format!("test{i}.asl"), source);
    }
    compilation.declare();
    compilation
}

fn found(compilation: &Compilation, name: &str) -> TypeSymbol {
    compilation.find_type(name, -1).unwrap_or_else(|| panic!("no type {name}"))
}

fn fields(r#type: &TypeSymbol) -> Vec<FieldSymbol> {
    r#type.members().iter().filter_map(|m| m.as_field().cloned()).collect()
}

fn methods(r#type: &TypeSymbol) -> Vec<MethodSymbol> {
    r#type.members().iter().filter_map(|m| m.as_method().cloned()).collect()
}

fn all_diagnostics(compilation: &Compilation) -> String {
    compilation.diagnostics().items().iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")
}

#[test]
fn declaration_facts() {
    unit("DeclarationTests.TypesAndTheirMembersAreDeclared", || {
        let compilation = declared(&["module Game\nclass Mover {\n    speed: int;\n    public function step(dt: int): int { return dt; }\n    Mover(s: int) { }\n}"]);
        assert!(compilation.diagnostics().items().is_empty(), "{}", all_diagnostics(&compilation));
        let r#type = found(&compilation, "Mover");
        assert_eq!(r#type.aggregate_kind(), AggregateKind::Class);
        assert_eq!(r#type.qualified_name(), "Game.Mover");
        assert_eq!(fields(&r#type).len(), 1);
        assert_eq!(methods(&r#type).iter().filter(|m| m.kind() == SymbolKind::Method).count(), 1);
        assert_eq!(methods(&r#type).iter().filter(|m| m.kind() == SymbolKind::Constructor).count(), 1);
    });
    unit("DeclarationTests.ATypeCanBeUsedBeforeItIsDeclared", || {
        let compilation = declared(&["module Game\nclass First { other: Second; }\nclass Second { }"]);
        assert!(compilation.diagnostics().items().is_empty(), "{}", all_diagnostics(&compilation));
        let field = found(&compilation, "First").members()[0].as_field().cloned().expect("a field");
        assert_eq!(field.r#type().to_string(), "Second");
    });
    unit("DeclarationTests.BasesAndInterfacesResolveWhicheverOrderTheyWereDeclaredIn", || {
        let compilation = declared(&["module Game\nclass Derived extends Base implements IThing { }\ninterface IThing { }\nclass Base { }"]);
        assert!(compilation.diagnostics().items().is_empty(), "{}", all_diagnostics(&compilation));
        let derived = found(&compilation, "Derived");
        assert_eq!(derived.base_type().expect("a base").to_string(), "Base");
        assert_eq!(derived.interfaces().len(), 1);
        assert!(derived.derives_from(&found(&compilation, "IThing")));
    });
    unit("DeclarationTests.AnInterfaceExtendingAnotherRecordsItAsAnInterface", || {
        let compilation = declared(&["module Game\ninterface IShape { }\ninterface IDrawable extends IShape { }"]);
        let drawable = found(&compilation, "IDrawable");
        assert!(drawable.base_type().is_none());
        assert_eq!(drawable.interfaces().len(), 1);
    });
    unit("DeclarationTests.GenericParametersAreInScopeForMembers", || {
        let compilation = declared(&["module Game\nclass Box<T> { item: T; public function get(): T { return self.item; } }"]);
        assert!(compilation.diagnostics().items().is_empty(), "{}", all_diagnostics(&compilation));
        let r#box = found(&compilation, "Box");
        assert_eq!(r#box.type_parameters().len(), 1);
        let fields = fields(&r#box);
        assert_eq!(fields.len(), 1);
        assert!(fields[0].r#type().as_type_parameter().is_some());
    });
    unit("DeclarationTests.AMethodsTypeParameterShadowsItsTypesOfTheSameName", || {
        let compilation = declared(&["module Game\nclass Box<T> { public function swap<T>(value: T) { } }"]);
        let r#box = found(&compilation, "Box");
        let methods = methods(&r#box);
        assert_eq!(methods.len(), 1);
        let swap = &methods[0];
        let parameter = swap.parameters()[0].r#type().as_type_parameter().expect("a type parameter");
        assert!(TypeParameterSymbol::ptr_eq(&swap.type_parameters()[0], &parameter.symbol()));
        assert!(!TypeParameterSymbol::ptr_eq(&r#box.type_parameters()[0], &parameter.symbol()));
    });
    unit("DeclarationTests.EnumMembersFollowOnFromTheOneBefore", || {
        let compilation = declared(&["module Game\nenum Colour { Red = 1, Green, Blue, Restart = 10, Next }"]);
        let values: Vec<i64> = found(&compilation, "Colour").members().iter().filter_map(|m| m.as_enum_member().map(|e| e.value())).collect();
        assert_eq!(values, [1, 2, 3, 10, 11]);
    });
    unit("DeclarationTests.ADelegateBecomesATypeWithOneMethod", || {
        let compilation = declared(&["module Game\ntype Transform = (value: int) => int;"]);
        let transform = found(&compilation, "Transform");
        let methods = methods(&transform);
        assert_eq!(methods.len(), 1);
        let invoke = &methods[0];
        assert_eq!(invoke.name(), "invoke");
        assert_eq!(invoke.parameters().len(), 1);
        assert!(ASLType::ptr_eq(&compilation.types().int(), &invoke.return_type()));
    });
    unit("DeclarationTests.GeneratedMethodsHaveCamelCaseNames", || {
        let script = <dyn ASLScript>::forge("const add: (n: int) => int = n => n + 5; return add(2);", None).unwrap_or_else(|e| panic!("{e}"));
        let mut names: Vec<String> = script
            .module()
            .functions
            .iter()
            .filter_map(|f| f.borrow().symbol().map(|s| s.name().to_string()))
            .filter(|n| matches!(n.as_str(), "Main" | "main" | "Invoke" | "invoke"))
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names, ["invoke", "main"]);
        assert_eq!(run_plain(&script).unwrap().as_deref(), Some("7"));
        script.dispose();
    });
    unit("DeclarationTests.ImportsBringInOnlyWhatTheyName", || {
        let compilation = declared(&["module Lib\nclass Shared { }\nclass Hidden { }", "module App\nimport { Shared } from Lib;\nclass Uses { ok: Shared; }"]);
        assert!(compilation.diagnostics().items().is_empty(), "{}", all_diagnostics(&compilation));
    });
    unit("DeclarationTests.AMisspelledTypeReportsOnceAndAbsorbsWhatFollows", || {
        let compilation = declared(&["module Game\nclass Uses { a: Missng; b: Missng; }"]);
        assert!(compilation.diagnostics().items().iter().all(|d| d.id == DiagId::UnresolvedName), "{}", all_diagnostics(&compilation));
        assert!(fields(&found(&compilation, "Uses")).iter().all(|f| f.r#type().is_error()));
    });
    unit("DeclarationTests.TwoTypesOfTheSameNameInOneModuleAreReported", || {
        let compilation = declared(&["module Game\nclass Same { }\nclass Same { }"]);
        assert!(compilation.diagnostics().items().iter().any(|d| d.id == DiagId::DuplicateDeclaration));
    });
    unit("DeclarationTests.TheStandardLibraryAndEveryExampleDeclareTogether", || {
        let files = corpus_all();
        let compilation = Compilation::new();
        for path in &files {
            compilation.add_source(file_of(path));
        }
        compilation.declare();
        let mut unresolved: Vec<String> = Vec::new();
        for d in compilation.diagnostics().items().iter().filter(|d| d.id == DiagId::UnresolvedName) {
            if !unresolved.contains(&d.message) {
                unresolved.push(d.message.clone());
            }
        }
        let modules: Vec<ModuleSymbol> = compilation.modules().values().cloned().collect();
        let types: i32 = modules.iter().map(|m| m.type_count()).sum();
        let members: usize = modules.iter().flat_map(|m| m.types()).map(|t| t.members().len()).sum();
        assert!(types > 60, "only {types} types declared across {} files", files.len());
        assert!(members > 400, "only {members} members declared");
        assert!(unresolved.is_empty(), "{} distinct unresolved names:\n{}", unresolved.len(), unresolved.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
    });
}

// ---- Binding

fn bind(extra: &[PathBuf]) -> Compilation {
    let compilation = Compilation::new();
    for path in corpus_library().iter().chain(extra) {
        compilation.add_source(file_of(path));
    }
    compilation.declare();
    compilation.bind_bodies();
    compilation
}

fn failures(compilation: &Compilation) -> String {
    let reported: Vec<String> =
        compilation.diagnostics().items().iter().filter(|d| d.severity >= Severity::Error).take(20).map(|d| format!("  {}", d.format(None))).collect();
    if reported.is_empty() {
        String::new()
    } else {
        format!("\n{}", reported.join("\n"))
    }
}

#[test]
fn binding_facts() {
    unit("BindingTests.TheStandardLibraryBindsOnItsOwn", || {
        let compilation = bind(&[]);
        assert!(compilation.bodies().len() > 300, "only {} bodies bound", compilation.bodies().len());
        assert!(!compilation.diagnostics().has_errors(), "the standard library does not bind:{}", failures(&compilation));
    });
    unit("BindingTests.EveryExampleBindsAgainstTheLibrary", || {
        let mut examples = corpus_examples();
        examples.sort();
        let mut broken = Vec::new();
        for example in &examples {
            let compilation = bind(std::slice::from_ref(example));
            if compilation.diagnostics().has_errors() {
                broken.push(format!("{}:{}", example.file_name().unwrap().to_string_lossy(), failures(&compilation)));
            }
        }
        assert!(broken.is_empty(), "{} example(s) do not bind:\n{}", broken.len(), broken.join("\n"));
    });
}

// ---- The type system

fn new_type(name: &str, kind: AggregateKind) -> TypeSymbol {
    TypeSymbol::new(name, kind)
}

#[test]
fn type_system_facts() {
    unit("TypeSystemTests.TheSameTypeIsTheSameInstance", || {
        let types = TypeSystem::new();
        let list = new_type("List", AggregateKind::Class);
        let a: ASLType = types.aggregate(&list, &[types.int()]).into();
        let b: ASLType = types.aggregate(&list, &[types.int()]).into();
        let c: ASLType = types.aggregate(&list, &[types.string()]).into();
        assert!(ASLType::ptr_eq(&a, &b));
        assert!(!ASLType::ptr_eq(&a, &c));
        assert!(ASLType::ptr_eq(&types.array(&types.int(), 1).into(), &types.array(&types.int(), 1).into()));
        assert!(!ASLType::ptr_eq(&types.array(&types.int(), 1).into(), &types.array(&types.int(), 2).into()));
    });
    unit("TypeSystemTests.PrimitivesAreClassifiedTheWayArithmeticNeeds", || {
        let types = TypeSystem::new();
        assert!(types.int().is_numeric());
        assert!(types.double().is_floating_point());
        assert!(types.char().is_integral());
        assert!(!types.bool().is_integral());
        assert!(!types.bool().is_numeric());
    });
    unit("TypeSystemTests.ValueAndReferenceFollowTheAggregateKind", || {
        let types = TypeSystem::new();
        assert!(types.aggregate(&new_type("Point", AggregateKind::Struct), &[]).is_value_type());
        assert!(types.aggregate(&new_type("Colour", AggregateKind::Enum), &[]).is_value_type());
        assert!(types.aggregate(&new_type("Entity", AggregateKind::Class), &[]).is_reference_type());
        assert!(types.array(&types.int(), 1).is_reference_type());
        assert!(types.int().is_value_type());
    });
    unit("TypeSystemTests.WrappingAReferenceInNullableGivesBackTheReference", || {
        let types = TypeSystem::new();
        let entity: ASLType = types.aggregate(&new_type("Entity", AggregateKind::Class), &[]).into();
        assert!(ASLType::ptr_eq(&entity, &types.nullable(&entity)));
        assert!(types.nullable(&types.int()).as_nullable().is_some());
    });
    unit("TypeSystemTests.SubstitutionReachesInsideArraysAndGenericArguments", || {
        let types = TypeSystem::new();
        let parameter = TypeParameterSymbol::new("T", 0);
        let t: ASLType = types.parameter(&parameter).into();
        let list: ASLType = types.aggregate(&new_type("List", AggregateKind::Class), &[t]).into();
        let declared: ASLType = types.array(&list, 1).into();
        let substituted = types.substitute(&declared, &[types.int()]);
        let array = substituted.as_array().expect("an array");
        let element = array.element();
        let list = element.as_aggregate().expect("an aggregate");
        assert!(ASLType::ptr_eq(&types.int(), &list.type_arguments()[0]));
    });
    unit("TypeSystemTests.SubstitutionReturnsTheSameInstanceWhenNothingChanged", || {
        let types = TypeSystem::new();
        let concrete: ASLType = types.array(&types.int(), 1).into();
        assert!(ASLType::ptr_eq(&concrete, &types.substitute(&concrete, &[types.string()])));
    });
    unit("TypeSystemTests.DerivedMembersHideBaseOnesOfTheSameName", || {
        let types = TypeSystem::new();
        let base = new_type("Base", AggregateKind::Class);
        base.members_mut().push(Symbol::Field(FieldSymbol::new("value", types.int())));
        let derived = new_type("Derived", AggregateKind::Class);
        derived.set_base_type(Some(types.aggregate(&base, &[]).into()));
        derived.members_mut().push(Symbol::Field(FieldSymbol::new("value", types.string())));
        let found = derived.lookup("value");
        assert_eq!(found.len(), 1);
        assert!(ASLType::ptr_eq(&types.string(), &found[0].as_field().expect("a field").r#type()));
    });
    unit("TypeSystemTests.LookupReachesTheBaseWhenTheDerivedTypeDoesNotDeclareTheName", || {
        let types = TypeSystem::new();
        let base = new_type("Base", AggregateKind::Class);
        base.members_mut().push(Symbol::Field(FieldSymbol::new("inherited", types.int())));
        let derived = new_type("Derived", AggregateKind::Class);
        derived.set_base_type(Some(types.aggregate(&base, &[]).into()));
        assert_eq!(derived.lookup("inherited").len(), 1);
        assert!(derived.lookup("missing").is_empty());
    });
    unit("TypeSystemTests.DerivesFromFollowsBothTheBaseChainAndInterfaces", || {
        let types = TypeSystem::new();
        let shape = new_type("IShape", AggregateKind::Interface);
        let base = new_type("Base", AggregateKind::Class);
        base.set_interfaces(vec![types.aggregate(&shape, &[]).into()]);
        let derived = new_type("Derived", AggregateKind::Class);
        derived.set_base_type(Some(types.aggregate(&base, &[]).into()));
        assert!(derived.derives_from(&base));
        assert!(derived.derives_from(&shape));
        assert!(derived.derives_from(&derived));
        assert!(!base.derives_from(&derived));
    });
    unit("TypeSystemTests.ASignatureIsNameAndParametersAndNotTheReturnType", || {
        let types = TypeSystem::new();
        let first = MethodSymbol::new(SymbolKind::Method, "get");
        first.set_return_type(types.int());
        first.set_parameters(vec![ParameterSymbol::new("i", types.int(), 0)]);
        let second = MethodSymbol::new(SymbolKind::Method, "get");
        second.set_return_type(types.string());
        second.set_parameters(vec![ParameterSymbol::new("i", types.int(), 0)]);
        assert_eq!(first.signature(), second.signature());
    });
    unit("TypeSystemTests.AQualifiedNameWalksTheContainers", || {
        let module = ModuleSymbol::new("Game.Systems");
        let r#type = new_type("Mover", AggregateKind::Class);
        r#type.set_container(Some(Symbol::Module(module)));
        let method = MethodSymbol::new(SymbolKind::Method, "step");
        method.set_container(Some(Symbol::Type(r#type)));
        assert_eq!(method.qualified_name(), "Game.Systems.Mover.step");
    });
}

// ---- ASLExpression

fn compiled(expression: &str, variables: &[&str]) -> ASLExpression {
    ASLExpression::compile(expression, variables).unwrap_or_else(|e| panic!("{expression}: {e}"))
}

#[test]
fn expression_theories() {
    let file = CsFile::load("Unit/ExpressionTests.cs");
    theory("ExpressionTests.ConstantsAndTheShortFormsGiveTheirValues", inline_rows(&file, "ConstantsAndTheShortFormsGiveTheirValues"), |row| {
        let compiled = compiled(row[0].str(), &[]);
        let got = compiled.evaluate0().unwrap();
        compiled.dispose();
        assert!(near(number(&row[1]), got, 9), "{}: {got}", row[0].str());
    });
    theory("ExpressionTests.SmoothstepAndLerpAreTheShaderOnes", inline_rows(&file, "SmoothstepAndLerpAreTheShaderOnes"), |row| {
        let (t, expected) = (number(&row[0]), number(&row[1]));
        let smooth = compiled("smoothstep(0, 1, t)", &["t"]);
        assert!(near(expected, smooth.evaluate1(t).unwrap(), 12));
        smooth.dispose();
        let mix = compiled("lerp(10, 20, t)", &["t"]);
        assert!(near(10.0 + 10.0 * t, mix.evaluate1(t).unwrap(), 12));
        mix.dispose();
    });
    theory("ExpressionTests.ANonsenseExpressionDoesNotCompile", inline_rows(&file, "ANonsenseExpressionDoesNotCompile"), |row| {
        assert!(ASLExpression::compile(row[0].str(), &[]).is_err(), "{} compiled", row[0].str());
    });
    theory("ExpressionTests.TheNamesAreTheVariablesItReads", inline_rows(&file, "TheNamesAreTheVariablesItReads"), |row| {
        let names = row[1].str();
        let expected: Vec<String> = if names.is_empty() { Vec::new() } else { names.split(',').map(str::to_string).collect() };
        assert_eq!(expected, ASLExpression::names(row[0].str()));
    });
    theory("ExpressionTests.AnErrorPointsAtTheExpressionAsWritten", inline_rows(&file, "AnErrorPointsAtTheExpressionAsWritten"), |row| {
        let expression = row[0].str();
        let column: i32 = row[1].str().parse().unwrap();
        let failed = ASLExpression::compile(expression, &["t"]).err().expect("it compiled");
        let first = &failed.errors()[0];
        let file = first.file.clone().expect("a file");
        assert_eq!(file.name(), "expression");
        assert_eq!(file.position_of(first.span.start), LineColumn::new(1, column));
        assert_eq!(&expression[first.span.start as usize..first.span.end as usize], row[2].str());
    });
}

#[test]
fn expression_facts() {
    unit("ExpressionTests.VariablesAreNamedAndPassedInOrder", || {
        let expression = compiled("a * 100 + b * 10 + c", &["a", "b", "c"]);
        assert_eq!(expression.evaluate3(1.0, 2.0, 3.0).unwrap(), 123.0);
        assert_eq!(expression.evaluate3(3.0, 2.0, 1.0).unwrap(), 321.0);
        assert_eq!(expression.variables(), ["a", "b", "c"]);
        expression.dispose();
    });
    unit("ExpressionTests.VexSpellingsWork", || {
        let hot = compiled("clamp((this.temp - 0.3) * 2, 0, 1) > 0.5 and this.y > 40", &["temp", "y"]);
        assert!(hot.is_condition());
        assert!(hot.is_true2(0.9, 50.0).unwrap());
        assert!(!hot.is_true2(0.9, 10.0).unwrap());
        assert!(!hot.is_true2(0.2, 50.0).unwrap());
        hot.dispose();
        let either = compiled("a > 5 or not (b > 5)", &["a", "b"]);
        assert_eq!(either.evaluate2(6.0, 9.0).unwrap(), 1.0);
        assert_eq!(either.evaluate2(1.0, 1.0).unwrap(), 1.0);
        assert_eq!(either.evaluate2(1.0, 9.0).unwrap(), 0.0);
        either.dispose();
    });
    unit("ExpressionTests.TrigonometryMatchesDotNet", || {
        let wave = compiled("sin(t * 3) * 0.5 + 0.5 + cos(t) + tan(t / 4) + atan2(t, 2)", &["t"]);
        let mut t = -3.0f64;
        while t <= 3.0 {
            let expected = (t * 3.0).sin() * 0.5 + 0.5 + t.cos() + (t / 4.0).tan() + t.atan2(2.0);
            assert!(near(expected, wave.evaluate1(t).unwrap(), 12), "at {t}");
            t += 0.37;
        }
        wave.dispose();
    });
    unit("ExpressionTests.ManyVariablesGoThroughASpan", || {
        let sum = compiled("a + b + c + d + e + f", &["a", "b", "c", "d", "e", "f"]);
        assert_eq!(sum.evaluate(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap(), 21.0);
        sum.dispose();
    });
    unit("ExpressionTests.RealDivisionByZeroIsInfinityNotAFault", || {
        let divide = compiled("x / y", &["x", "y"]);
        assert_eq!(divide.evaluate2(1.0, 0.0).unwrap(), f64::INFINITY);
        assert!(divide.evaluate2(0.0, 0.0).unwrap().is_nan());
        divide.dispose();
    });
    unit("ExpressionTests.TheWrongNumberOfValuesIsRefused", || {
        let expression = compiled("a + b", &["a", "b"]);
        // The C#'s ArgumentException: a panic
        assert!(catch_unwind(AssertUnwindSafe(|| expression.evaluate1(1.0))).is_err());
        expression.dispose();
    });
    unit("ExpressionTests.FlagsAreYesOrNoPassedAsNumbers", || {
        let night = ASLExpression::compile_with_flags("not is_day and random < 0.5", &["is_day", "random"], &["is_day"]).unwrap();
        assert!(night.is_condition());
        assert!(night.is_true2(0.0, 0.2).unwrap());
        assert!(!night.is_true2(1.0, 0.2).unwrap());
        assert!(!night.is_true2(0.0, 0.7).unwrap());
        night.dispose();
        let lift = ASLExpression::compile_with_flags("on_ground ? 0 : 20 + speed", &["on_ground", "speed"], &["on_ground"]).unwrap();
        assert!(!lift.is_condition());
        assert_eq!(lift.evaluate2(1.0, 3.0).unwrap(), 0.0);
        assert_eq!(lift.evaluate2(0.0, 3.0).unwrap(), 23.0);
        assert_eq!(lift.evaluate2(5.0, 3.0).unwrap(), 0.0);
        lift.dispose();
    });
    unit("ExpressionTests.ABrokenConditionSaysWhatIsWrongInIt", || {
        let expression = "not on_ground and nope";
        let failed = ASLExpression::compile_with_flags(expression, &["on_ground"], &["on_ground"]).err().expect("it compiled");
        assert_eq!(failed.errors().len(), 1, "{failed}");
        let span = failed.errors()[0].span;
        assert_eq!(&expression[span.start as usize..span.end as usize], "nope");
    });
}

// ---- Production

fn is_number3(text: &str) -> bool {
    text.len() == 6 && text.starts_with("ASL") && text[3..].bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn production_facts() {
    unit("ProductionTests.EveryDiagnosticHasANumberInItsCategorysHundred", || {
        let mut seen = HashSet::new();
        for info in DiagTable::all() {
            assert!(is_number3(&info.number3()), "{}", info.number3());
            assert!(seen.insert(info.number3()), "{} used twice", info.number3());
            let expected = match info.category {
                DiagCategory::Build => 0,
                DiagCategory::Lex => 1,
                DiagCategory::Parse => 2,
                DiagCategory::Name => 3,
                DiagCategory::Type => 4,
                DiagCategory::Generic => 5,
                DiagCategory::Flow => 6,
                DiagCategory::Lint => 8,
                DiagCategory::Il => 7,
                _ => 9,
            };
            assert_eq!(expected, info.number / 100, "{:?}", info.id);
        }
    });
    unit("ProductionTests.ScriptsOnSeveralThreadsGetTheirOwnAnswers", || {
        const SOURCE: &str = "import { List } from System.Collections;\nfunction work(seed: int): long\n{\n    const values = new List<int>();\n    for (let i = 0; i < 2000; i++) { values.add((i * 31 + seed) % 1000); }\n    let total: long = 0;\n    for (let i = 0; i < values.count(); i++) { total = total + values[i]; }\n    return total;\n}\nreturn 0;";
        fn expected(seed: i32) -> i64 {
            (0..2000).map(|i| ((i * 31 + seed) % 1000) as i64).sum()
        }
        let workers: Vec<_> = (0..4)
            .map(|worker| {
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn(move || {
                        let mut failures = Vec::new();
                        let script = <dyn ASLScript>::forge(SOURCE, Some(options(&format!("worker{worker}.asl"), &[]))).unwrap_or_else(|e| panic!("{e}"));
                        let work = script.function1::<i32, i64>("work");
                        for round in 0..25 {
                            let seed = worker * 100 + round;
                            let got = work(seed).unwrap_or_else(|e| panic!("{e}")).unwrap_or(-1);
                            if got != expected(seed) {
                                failures.push(format!("worker {worker} round {round}: {got} != {}", expected(seed)));
                            }
                        }
                        drop(work);
                        script.dispose();
                        failures
                    })
                    .unwrap()
            })
            .collect();
        let failures: Vec<String> = workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|_| vec!["a worker died".into()])).collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    });
    unit("ProductionTests.RandomGarbageIsRefusedNotCrashedOn", || {
        let mut random = NetRandom::new(1234);
        let alphabet: Vec<char> = "abcxyz0123{}()[];=+-*/<>!&|\"'.,: \n\tclass int return if while for new".chars().collect();
        for _ in 0..200 {
            let length = random.between(1, 80);
            let text: String = (0..length).map(|_| alphabet[random.below(alphabet.len() as i32) as usize]).collect();
            let mut options = ASLOptions::new();
            options.time_limit = Duration::from_millis(50);
            if let Ok(script) = <dyn ASLScript>::forge(&text, Some(options)) {
                script.dispose();
            }
        }
    });
    unit("ProductionTests.TheHostIsToldClearlyWhenItAsksWrong", || {
        let script = <dyn ASLScript>::forge("function add(a: int, b: int): int { return a + b; }\nreturn 0;", None).unwrap_or_else(|e| panic!("{e}"));
        let one: Option<asl::runtime::foreign::HostObject> = Some(Rc::new(1i32));
        let two: Option<asl::runtime::foreign::HostObject> = Some(Rc::new(2i32));
        // The C#'s ArgumentException: a panic
        assert!(catch_unwind(AssertUnwindSafe(|| script.call("Missing", &[]))).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| script.call("add", std::slice::from_ref(&one)))).is_err());
        assert_eq!(script.call_as::<i32>("add", &[one, two]).unwrap(), Some(3));
        assert!(catch_unwind(AssertUnwindSafe(|| script.create("Nope", &[]))).is_err());
        script.dispose();
    });
}

#[test]
fn production_theories() {
    let file = CsFile::load("Unit/ProductionTests.cs");
    theory("ProductionTests.ErrorsSayTheirNumberTheLineAndWhere", inline_rows(&file, "ErrorsSayTheirNumberTheLineAndWhere"), |row| {
        let failed = match <dyn ASLScript>::forge(row[0].str(), None) {
            Err(ASLScriptError::Compile(failed)) => failed,
            Err(other) => panic!("not a compile error: {other}"),
            Ok(_) => panic!("it compiled"),
        };
        let text = failed.message().to_string();
        assert!(text.contains(&format!("error {}", row[1].str())), "{text}");
        assert!(text.contains(&format!("| {}", row[2].str())), "{text}");
        assert!(text.contains('^'), "{text}");
        assert!(failed.errors().iter().all(|e| is_number3(&e.number())), "{text}");
    });
    theory("ProductionTests.FaultsAtRunTimeHaveNumbersToo", inline_rows(&file, "FaultsAtRunTimeHaveNumbersToo"), |row| {
        let script = <dyn ASLScript>::forge(row[0].str(), None).unwrap_or_else(|e| panic!("{e}"));
        let ran = script.run(&[]);
        script.dispose();
        match ran {
            Err(thrown) => assert_eq!(thrown.code(), row[1].str(), "{}", thrown.message()),
            Ok(v) => panic!("it ran: {:?}", v.map(|v| show(&v))),
        }
    });
    theory("ProductionTests.BadOrOddSourceNeverCrashesTheCompiler", inline_rows(&file, "BadOrOddSourceNeverCrashesTheCompiler"), |row| {
        let mut options = ASLOptions::new();
        options.time_limit = Duration::from_millis(100);
        match <dyn ASLScript>::forge(row[0].str(), Some(options)) {
            Ok(script) => {
                // A fault or a limit (an Err) is an answer; so is having no entry point (the C#'s InvalidOperationException)
                let ran = catch_unwind(AssertUnwindSafe(|| script.run(&[]).map(|_| ())));
                script.dispose();
                if let Err(panic) = ran {
                    let says = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    assert!(says.contains("run or main"), "running crashed: {says}");
                }
            }
            Err(ASLScriptError::Compile(failed)) => assert!(!failed.errors().is_empty()),
            Err(other) => panic!("neither a script nor errors: {other}"),
        }
    });
}

// ---- Syntax

/// What compiling a source against the library reports, warnings too.
fn diagnose(source: &str) -> Vec<Diagnostic> {
    let compilation = Compilation::with_library(StandardLibrary::compiled());
    compilation.add_source(Rc::new(SourceFile::new("sample.asl", source)));
    compilation.declare();
    compilation.bind_bodies();
    let items = compilation.diagnostics().items().to_vec();
    items
}

fn listed(found: &[Diagnostic]) -> String {
    found.iter().map(|d| format!("{} {}", d.id, d.message)).collect::<Vec<_>>().join("; ")
}

/// SyntaxTests.cs, its `[DiagId.X]` keys made `["X"]` so its samples read as a table.
fn syntax_file() -> CsFile {
    let text = std::fs::read_to_string(tests_dir().join("Unit/SyntaxTests.cs")).expect("SyntaxTests.cs");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("[DiagId.") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "[DiagId.".len()..];
        let name_length = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        if after[name_length..].starts_with(']') {
            out.push_str(&format!("[\"{}\"]", &after[..name_length]));
            rest = &after[name_length + 1..];
        } else {
            out.push_str("[DiagId.");
            rest = after;
        }
    }
    out.push_str(rest);
    CsFile::parse(&out)
}

fn diag_id(name: &str) -> DiagId {
    *DiagId::ALL.iter().find(|id| id.name() == name).unwrap_or_else(|| panic!("no DiagId {name}"))
}

fn never_reported(id: DiagId) -> bool {
    id == DiagId::None || id == DiagId::InternalError
}

#[test]
fn syntax_samples() {
    let file = syntax_file();
    let samples: Vec<(String, (DiagId, String))> =
        file.dict("Samples").iter().map(|(name, items)| (name.clone(), (diag_id(name), items[0].str().to_string()))).collect();
    let ids: Vec<DiagId> = samples.iter().map(|(_, (id, _))| *id).collect();
    fact(&label("SyntaxTests.EveryDiagnosticHasASampleOrIsKnownNeverToBeReported"), move || {
        let missing: Vec<String> = DiagId::ALL.iter().filter(|id| !ids.contains(id) && !never_reported(**id)).map(|id| id.name().to_string()).collect();
        if !missing.is_empty() {
            return Err(format!("no sample for: {}", missing.join(", ")));
        }
        if let Some(both) = ids.iter().find(|id| never_reported(**id)) {
            return Err(format!("{} has a sample and is never reported", both.name()));
        }
        Ok(())
    });
    theory("SyntaxTests.EachDiagnosticIsReportedForItsMistake", samples, |(id, source)| {
        let found = diagnose(source);
        assert!(found.iter().any(|d| d.id == *id), "{} not reported; got: {}", id.name(), listed(&found));
    });
}

#[test]
fn syntax_cases() {
    let file = syntax_file();
    let cases = support::cases::settled(&file, "Cases", "", &[]);
    assert!(!cases.is_empty());
    run_table(&label("SyntaxTests.EachCaseGivesItsAnswer"), cases, support::cases::check);
}

#[test]
fn syntax_theories() {
    let file = syntax_file();
    theory("SyntaxTests.AnIgnoreCommentQuietsTheLintItCovers", inline_rows(&file, "AnIgnoreCommentQuietsTheLintItCovers"), |row| {
        let found = diagnose(row[0].str());
        assert!(!found.iter().any(|d| DiagTable::of(d.id).category == DiagCategory::Lint), "reported: {}", listed(&found));
    });
    theory("SyntaxTests.AStateReadLaterInAnEffectNeedsNoListing", inline_rows(&file, "AStateReadLaterInAnEffectNeedsNoListing"), |row| {
        let found = diagnose(&format!(
            "import {{ Tag }} from React; import {{ View }} from React.Native; import {{ useState, useEffect }} from React.Hooks;\nfunction C(): Tag {{\n    const n = useState(0);\n    useEffect(() => {{ {} }}, []);\n    return <View />;\n}}",
            row[0].str()
        ));
        assert_eq!(boolean(&row[1]), found.iter().any(|d| d.id == DiagId::HookMissingDeps), "{}", listed(&found));
    });
    theory("SyntaxTests.AnUnusedLocalIsReportedAsTypeScriptDoes", inline_rows(&file, "AnUnusedLocalIsReportedAsTypeScriptDoes"), |row| {
        let found = diagnose(row[0].str());
        assert_eq!(boolean(&row[1]), found.iter().any(|d| d.id == DiagId::UnusedLocal), "{}", listed(&found));
    });
    theory("SyntaxTests.OnlyAFlagsEnumCombinesAndOnlyOneEnumIsOrdered", inline_rows(&file, "OnlyAFlagsEnumCombinesAndOnlyOneEnumIsOrdered"), |row| {
        let source = format!("enum Color {{ Red, Green }} enum Size {{ Small }} flags Perm {{ Read = 1, Write = 2 }}\n{}\nreturn 0;", row[0].str());
        match <dyn ASLScript>::forge(&source, None) {
            Err(ASLScriptError::Compile(failed)) => assert!(failed.message().contains(row[1].str()), "{}", failed.message()),
            Err(other) => panic!("not a compile error: {other}"),
            Ok(_) => panic!("it compiled"),
        }
    });
    theory("SyntaxTests.TextRightAfterATagIsTextWhateverItsCharacters", inline_rows(&file, "TextRightAfterATagIsTextWhateverItsCharacters"), |row| {
        let source = format!("const v = {};", row[0].str());
        let (tokens, _, _) = lex(&source);
        let texts: String = tokens.iter().filter(|t| t.kind == K::TagText).map(|t| &source[t.span.start as usize..t.span.end as usize]).collect();
        assert_eq!(texts, row[1].str());
        assert_eq!(tokens[tokens.len() - 2].kind, K::Semicolon);
    });
    theory("SyntaxTests.UnknownDeclarationsAreRejected", inline_rows(&file, "UnknownDeclarationsAreRejected"), |row| {
        match <dyn ASLScript>::forge(row[0].str(), None) {
            Err(ASLScriptError::Compile(_)) => {}
            Err(other) => panic!("not a compile error: {other}"),
            Ok(_) => panic!("it compiled"),
        }
    });
}

#[test]
fn syntax_facts() {
    unit("SyntaxTests.AScriptsOwnVariableReadByItsFunctionsIsUsed", || {
        let found = diagnose("const ids = [1, 2];\nfunction count(): int { return ids.length; }\nconst unused = 3;\nreturn count();");
        assert!(!found.iter().any(|d| d.id == DiagId::UnusedLocal && d.message.contains("'ids'")), "{}", listed(&found));
        assert!(found.iter().any(|d| d.id == DiagId::UnusedLocal && d.message.contains("'unused'")), "{}", listed(&found));
    });
    unit("SyntaxTests.AFunctionsOwnVariableOfTheSameNameIsNotTheScripts", || {
        let found = diagnose("const ids = [1, 2];\nfunction count(): int { const ids = 3; return ids; }\nreturn count();");
        assert_eq!(found.iter().filter(|d| d.id == DiagId::UnusedLocal && d.message.contains("'ids'")).count(), 1, "{}", listed(&found));
    });
    unit("SyntaxTests.AnIgnoreCommentNamingAnotherRuleQuietsNothing", || {
        let found = diagnose("function f(a: bool, b: bool): int {\n    // asl-ignore unused-local\n    return a ? 1 : b ? 2 : 3;\n}");
        assert!(found.iter().any(|d| d.id == DiagId::NestedTernary), "{}", listed(&found));
    });
    unit("SyntaxTests.BrokenRealSourceIsReportedNeverCrashedOn", || {
        // Every program of the corpus, each with tokens dropped, doubled or swapped: the compiler answers with
        // diagnostics, and nothing else ever comes out of it
        let mut random = NetRandom::new(7);
        let files = corpus_examples();
        assert!(!files.is_empty());
        for path in &files {
            let source = std::fs::read_to_string(path).unwrap();
            let tokens = lex(&source).0;
            for round in 0..12 {
                let mut broken = source.clone();
                let picked = &tokens[random.below(tokens.len() as i32 - 1) as usize];
                let (start, end) = (picked.span.start as usize, picked.span.end as usize);
                let text = source[start..end].to_string();
                match round % 3 {
                    0 => broken.replace_range(start..end, ""),
                    1 => broken.insert_str(start, &format!("{text} ")),
                    _ => {
                        let other = &tokens[random.below(tokens.len() as i32 - 1) as usize];
                        broken.insert_str(start, &format!("{} ", &source[other.span.start as usize..other.span.end as usize]));
                    }
                }
                if let Err(crash) = catch_unwind(AssertUnwindSafe(|| diagnose(&broken))) {
                    let says = crash.downcast_ref::<String>().cloned().or_else(|| crash.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    panic!("{} broken at {start} ('{text}', round {round}) crashed: {says}", path.file_name().unwrap().to_string_lossy());
                }
            }
        }
    });
}
