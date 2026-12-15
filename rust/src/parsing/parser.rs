//! `Parser` is a partial class in C#, spread over `Parser.cs`, `ParserDeclarations.cs`, `ParserElements.cs`,
//! `ParserExpressions.cs`, `ParserStatements.cs` and `ParserTypes.cs`. The struct is defined here, with every
//! field of every part (this file's first, then the others' in that order), and each other file adds an
//! `impl` block.
//!
//! The C# parser holds the file and the diagnostic bag by reference for as long as it lives; here it shares the
//! file (`Rc<SourceFile>`, as a lexer and a diagnostic hold it) and borrows the bag (`&'a mut DiagnosticBag`). An
//! interpolated string's hole is read by a parser of its own over the same file and bag, which reborrows the bag
//! for as long as it reads.

use crate::diagnostics::{DiagId, DiagnosticBag, Note};
use crate::lexing::lexer::Lexer;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use std::cell::Cell;
use std::rc::Rc;

use crate::source::{SourceFile, Span};
use crate::syntax::declarations::*;
use crate::syntax::expressions::*;
use crate::syntax::node::*;
use crate::syntax::statements::*;

/// Turns tokens into a syntax tree.
///
/// Recursive descent, one method per level of the grammar. A table-driven parser is smaller and
/// produces diagnostics nobody can act on, because the state it fails in has no name a person would
/// recognise. Here a failure happens inside a method called `parse_for`, and it can say so.
///
/// Errors do not stop the parse. A construct that cannot be read is abandoned and the parser
/// resynchronises, so one missing brace reports one error rather than turning the rest of the file
/// into noise.
pub struct Parser<'a> {
    pub(super) file: Rc<SourceFile>,
    pub(super) diagnostics: &'a mut DiagnosticBag,
    pub(super) tokens: Vec<Token>,
    pub(super) index: usize,

    // ParserDeclarations.cs
    /// The type being read, for the members a property has to synthesise.
    pub(super) type_name: String,

    // Reading a function written in place's parameters: a name alone takes its type from the delegate, not `any`
    pub(super) in_function_parameters: bool,

    /// Whether the type being read is an interface, where `get;` IS the declaration.
    ///
    /// There is no body to write and no field to write it over, so the auto lowering must not run:
    /// an interface's property is a requirement, not storage.
    pub(super) in_interface: bool,

    // ParserExpressions.cs
    pub(super) type_in_expression: bool,

    // Inside a switch arm's pattern, `Name =>` is the pattern and its arrow, not a function
    pub(super) no_arrows: bool,

    // ParserStatements.cs
    // The statement that goes right after the one just parsed, in the same block
    pub(super) following: Option<Statement>,

    // The names a destructuring declaration has made for the values it holds, numbered through the file
    pub(super) destructured: i32,
}

impl<'a> Parser<'a> {
    pub(super) fn current(&self) -> Token {
        self.tokens[self.index]
    }

    pub(super) fn kind(&self) -> TokenKind {
        self.tokens[self.index].kind
    }

    pub(super) fn at_end(&self) -> bool {
        self.kind() == TokenKind::EndOfFile
    }

    /// Creates a parser over an already-lexed file.
    ///
    /// * `file` - The file.
    /// * `tokens` - Its tokens.
    /// * `diagnostics` - Where to report problems.
    pub fn new(file: &Rc<SourceFile>, mut tokens: Vec<Token>, diagnostics: &'a mut DiagnosticBag) -> Parser<'a> {
        Self::contextual(&mut tokens);
        Parser {
            file: file.clone(),
            diagnostics,
            tokens,
            index: 0,
            type_name: String::new(),
            in_function_parameters: false,
            in_interface: false,
            type_in_expression: false,
            no_arrows: false,
            following: None,
            destructured: 0,
        }
    }

    /// Lexes and parses a file in one step.
    ///
    /// * `file` - The file.
    /// * `diagnostics` - Where to report problems.
    ///
    /// Returns the parsed unit.
    pub fn parse(file: &Rc<SourceFile>, diagnostics: &mut DiagnosticBag) -> CompilationUnitSyntax {
        Self::parse_lint(file, diagnostics, false)
    }

    /// Lexes and parses a file in one step, linting it or not. (C#'s `Parse(file, diagnostics, lint)`.)
    ///
    /// * `file` - The file.
    /// * `diagnostics` - Where to report problems.
    /// * `lint` - Whether the language's lint judges it (not the standard library: it is what implements the hooks).
    ///
    /// Returns the parsed unit.
    pub fn parse_lint(file: &Rc<SourceFile>, diagnostics: &mut DiagnosticBag, lint: bool) -> CompilationUnitSyntax {
        let tokens: Vec<Token> = Lexer::new(file, diagnostics).tokenize();
        let mut parser = Parser::new(file, tokens, diagnostics);
        let unit = parser.parse_compilation_unit();
        let tokens = std::mem::take(&mut parser.tokens);
        drop(parser);
        // The language's lint (bad code that runs): every file, as it is parsed
        if lint {
            crate::semantics::linter::Linter::check(file, &tokens, &unit, diagnostics);
        }

        unit
    }

    /// Reads a whole file.
    ///
    /// Returns the compilation unit.
    pub fn parse_compilation_unit(&mut self) -> CompilationUnitSyntax {
        let start = self.index;
        let mut unit = CompilationUnitSyntax::default();

        if self.match_(TokenKind::Module) {
            let (parts, span) = self.parse_dotted_name();
            unit.module_name = parts;
            unit.module_span = span;
            self.match_(TokenKind::Semicolon);
        }

        let mut imports: Vec<Rc<ImportSyntax>> = Vec::new();

        while self.at(TokenKind::Import) || self.is_using_alias() {
            if self.at(TokenKind::Import) {
                imports.push(self.parse_import());
            } else {
                self.refuse_using_alias();
            }
        }

        // A module's body may be braced or may simply run to the end of the file. Both spellings are
        // in the examples, and neither changes what the members mean.
        let braced = self.match_(TokenKind::LeftBrace);

        let mut types: Vec<MemberDeclaration> = Vec::new();
        let mut script: Vec<Statement> = Vec::new();
        let script_start = self.index;
        while !self.at_end() && !(braced && self.at(TokenKind::RightBrace)) {
            let before = self.index;

            // Imports may also appear inside a braced module body, which is where most of the
            // examples put them.
            if self.at(TokenKind::Import) {
                imports.push(self.parse_import());
                continue;
            }

            if self.is_using_alias() {
                self.refuse_using_alias();
                continue;
            }

            // A statement straight in the file is the script itself: `const a = 2; return a * 3;`. In a
            // module, a variable is the module's own field instead (`const days = count(150);`),
            // set when the module loads, as one written with `public` or `private` is.
            if self.starts_script_statement() {
                let statement = self.parse_statement();
                // `let` and `const` with no type written: the field's type is its value's
                let becomes_field = !unit.module_name.is_empty()
                    && matches!(&statement, Statement::LocalDeclarationStatement(local)
                        if !local.is_ref && ((!local.is_auto && local.r#type.is_some()) || local.declarators.iter().all(|d| d.initializer.is_some())));
                if becomes_field {
                    let Statement::LocalDeclarationStatement(local) = statement else { unreachable!() };
                    let name = local.declarators[0].name.clone();
                    let name_span = local.declarators[0].name_span;
                    types.push(MemberDeclaration::from(FieldDeclaration {
                        inferred: local.r#type.is_none(),
                        r#type: local.r#type.clone(),
                        declarators: local.declarators.clone(),
                        // A `const` is read once set (final), whatever its value
                        modifiers: Cell::new(if !local.is_const {
                            Modifier::None
                        } else if local.is_let_or_const {
                            Modifier::Final
                        } else {
                            Modifier::Const
                        }),
                        module_name: unit.module_name.clone(),
                        name,
                        name_span,
                        span: local.span,
                        ..Default::default()
                    }));
                    continue;
                }

                script.push(statement);
                if self.index == before {
                    self.advance();
                }

                continue;
            }

            let module_name = unit.module_name.clone();
            self.parse_member_declaration(&module_name, &mut types);

            if self.index == before {
                // Nothing was consumed, so this token can start no declaration. Skipping it is what
                // stops the loop spinning on it and reporting the same thing forever.
                self.error(&format!("expected a declaration, found {}", Tokens::name_of(self.kind())));
                self.advance();
            }
        }

        if braced {
            self.expect(TokenKind::RightBrace, "'}'");
        }

        unit.imports = imports;

        if !script.is_empty() {
            let module_name = unit.module_name.clone();
            let body = self.script_body(&module_name, script, script_start, &mut types);
            types.push(body);
        }

        unit.types = types;
        self.finish(unit, start)
    }

    /// The keywords that only start a declaration (`flags`, `module`,
    /// `implicit`, `explicit`), and the parameter modifiers `ref` and `out`, are names everywhere
    /// else: `const flags = new bool[2];`, `let out = "";`.
    ///
    /// Each declares only when the token after it is what its declaration goes on with — a name (`operator` for a conversion) — which a name used as a value is never followed by.
    fn contextual(tokens: &mut Vec<Token>) {
        for i in 0..tokens.len() {
            let next = if i + 1 < tokens.len() { tokens[i + 1].kind } else { TokenKind::EndOfFile };
            let declares = match tokens[i].kind {
                TokenKind::Flags | TokenKind::Module => next == TokenKind::Identifier,
                TokenKind::Implicit | TokenKind::Explicit => next == TokenKind::Operator,

                // `out a: int`, `ref total`, `ref final p`, `out const made` (and `ref 3`, to be told it is no variable): a modifier has
                // on its line what it modifies, where a name has an operator, punctuation or nothing
                TokenKind::Ref | TokenKind::Out => {
                    i + 1 < tokens.len()
                        && !tokens[i + 1].starts_line
                        && matches!(
                            next,
                            TokenKind::Identifier
                                | TokenKind::Self_
                                | TokenKind::Super
                                | TokenKind::Let
                                | TokenKind::Const
                                | TokenKind::Final
                                | TokenKind::IntLiteral
                                | TokenKind::FloatLiteral
                                | TokenKind::DoubleLiteral
                                | TokenKind::StringLiteral
                                | TokenKind::CharLiteral
                                | TokenKind::True
                                | TokenKind::False
                                | TokenKind::Null
                                | TokenKind::LeftParen
                                | TokenKind::New
                        )
                }
                _ => true,
            };

            if !declares {
                tokens[i] = Token { kind: TokenKind::Identifier, ..tokens[i] };
            }
        }
    }

    pub(super) fn peek(&self, ahead: usize) -> Token {
        self.tokens[std::cmp::min(self.index + ahead, self.tokens.len() - 1)]
    }

    pub(super) fn at(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }

    pub(super) fn advance(&mut self) -> Token {
        let token = self.tokens[self.index];
        if self.index < self.tokens.len() - 1 {
            self.index += 1;
        }

        token
    }

    /// C#'s `Match` (`match` is a Rust keyword).
    pub(super) fn match_(&mut self, kind: TokenKind) -> bool {
        if !self.at(kind) {
            return false;
        }

        self.advance();
        true
    }

    pub(super) fn text_of(&self, token: Token) -> String {
        token.text_in(&self.file).to_string()
    }

    /// Consumes the expected token, or reports its absence without consuming anything.
    ///
    /// Not consuming on failure is what makes recovery work. The token actually there is usually the
    /// start of the next construct, and eating it takes the parser further from where it can
    /// resynchronise rather than closer.
    pub(super) fn expect(&mut self, kind: TokenKind, what: &str) -> Token {
        if self.at(kind) {
            return self.advance();
        }

        self.error(&format!("expected {}, found {}", what, Tokens::name_of(self.kind())));
        Token::new(kind, self.current().span, false)
    }

    /// Reports that a loop consumed nothing, and consumes a token so it cannot spin.
    ///
    /// `expect` reports without consuming, which is what lets the next construct start
    /// at the token actually there. The cost is that every loop calling it must guarantee its own
    /// progress: a loop whose exit condition is a token it never reaches, calling something that
    /// never advances, is an infinite loop rather than a parse error. Routing that through one
    /// helper is what stops it being rediscovered once per loop.
    ///
    /// * `before` - The index the iteration started at.
    ///
    /// Returns true when the loop should stop.
    pub(super) fn stuck(&mut self, before: usize) -> bool {
        if self.index != before {
            return false;
        }

        if self.at_end() {
            return true;
        }

        self.advance();
        false
    }

    /// Reports a named problem at a given place, with one line of advice. (C#'s `Error(id, span, message, advice)`.)
    pub(super) fn error_at(&mut self, id: DiagId, span: Span, message: &str, advice: &str) {
        self.diagnostics.error(id, span, message, Some(&self.file)).push(Note::new(Span::default(), advice));
    }

    pub(super) fn error(&mut self, message: &str) {
        let span = self.current().span;
        self.diagnostics.error(DiagId::UnexpectedToken, span, message, Some(&self.file));
    }

    pub(super) fn from(&self, start: usize) -> Span {
        Span::new(self.tokens[start].span.start, self.tokens[std::cmp::max(self.index.saturating_sub(1), start)].span.end)
    }

    pub(super) fn finish<T: HasSpan>(&self, mut node: T, start: usize) -> T {
        node.set_span(self.from(start));
        node
    }

    /// Whether the file goes on with a statement rather than a declaration.
    ///
    /// A declaration starts with an attribute, a modifier or a declaring keyword, or is a type and a
    /// name followed by `(`, `<` or `{` (a function or a property). Everything else —
    /// `const a = 2;`, `add(2, 3);`, `if`, `return` — is a statement.
    fn starts_script_statement(&self) -> bool {
        // A shape: `type Card = { ... };`
        if self.starts_shape() {
            return false;
        }

        // `const name = value;` / `const name: Type = value;`
        if self.at(TokenKind::Const)
            && self.peek(1).kind == TokenKind::Identifier
            && matches!(self.peek(2).kind, TokenKind::Equal | TokenKind::Colon)
        {
            return true;
        }

        // `const { a, b } = o;` / `const [x, y] = xs;`
        if self.at(TokenKind::Const) && matches!(self.peek(1).kind, TokenKind::LeftBrace | TokenKind::LeftBracket) {
            return true;
        }

        match self.kind() {
            TokenKind::At
            | TokenKind::Class
            | TokenKind::Struct
            | TokenKind::Interface
            | TokenKind::Enum
            | TokenKind::Flags
            | TokenKind::Operator
            | TokenKind::Implicit
            | TokenKind::Explicit
            | TokenKind::Public
            | TokenKind::Private
            | TokenKind::Protected
            | TokenKind::Internal
            | TokenKind::Static
            | TokenKind::Abstract
            | TokenKind::Virtual
            | TokenKind::Override
            | TokenKind::Final
            | TokenKind::Const
            | TokenKind::Extern
            | TokenKind::Async
            | TokenKind::Import => return false,
            _ => {}
        }

        !(self.at(TokenKind::Identifier) && self.text_of(self.current()) == "function")
    }

    /// The script's statements as its `Main`, which hands back what it returns.
    ///
    /// It returns `any`: a script says what it gives back with `return`, and one that runs off
    /// its end gives back nothing.
    ///
    /// A variable the script declares at its top is the FILE's, not the body's: `let count = 0;` is
    /// a variable every function in the file reads and writes, set to 0 where the line stands. So
    /// `function bump() { count = count + 1; }` changes the very `count` the script then prints —
    /// the closure a script's functions have over it. One declared inside a block, a loop or a function
    /// stays that block's own.
    fn script_body(
        &self,
        module_name: &[String],
        statements: Vec<Statement>,
        start: usize,
        types: &mut Vec<MemberDeclaration>,
    ) -> MemberDeclaration {
        // C# rewrites the list in place, replacing each declaration with what sets it; this builds the rewritten list.
        let mut rewritten: Vec<Statement> = Vec::with_capacity(statements.len());
        for statement in statements {
            let declared = match statement {
                Statement::LocalDeclarationStatement(declared) => declared,
                other => {
                    rewritten.push(other);
                    continue;
                }
            };

            // a `let` or a `const` is the file's own variable, set where its line stands as the script runs (its
            // value says its type); a `const` read-only after that (a ref local stays the script's own: it names a
            // variable, and is none a field could hold)
            if declared.is_let_or_const && !declared.is_ref {
                let constant = declared.is_const;
                types.push(MemberDeclaration::from(FieldDeclaration {
                    r#type: declared.r#type.clone(),
                    inferred: declared.r#type.is_none(),
                    set_by_script: true,
                    declarators: declared.declarators.clone(),
                    modifiers: Cell::new(if constant { Modifier::Final } else { Modifier::None }),
                    module_name: module_name.to_vec(),
                    name: declared.declarators[0].name.clone(),
                    name_span: declared.declarators[0].name_span,
                    span: declared.span,
                    ..Default::default()
                }));

                for declarator in &declared.declarators {
                    if let Some(value) = &declarator.initializer {
                        rewritten.push(Statement::from(ExpressionStatement {
                            expression: Some(Expression::from(AssignmentExpression {
                                target: Some(Expression::from(NameExpression {
                                    name: declarator.name.clone(),
                                    span: declarator.name_span,
                                    ..Default::default()
                                })),
                                value: Some(value.clone()),
                                span: declared.span,
                                initializes: constant,
                                ..Default::default()
                            })),
                            span: declared.span,
                        }));
                    }
                }

                continue;
            }

            let local = declared;
            let r#type = match (&local.r#type, local.is_auto) {
                (Some(r#type), false) => r#type.clone(),
                _ => {
                    rewritten.push(Statement::LocalDeclarationStatement(local));
                    continue;
                }
            };

            types.push(MemberDeclaration::from(FieldDeclaration {
                r#type: Some(r#type),
                declarators: if local.is_const {
                    local.declarators.clone()
                } else {
                    local
                        .declarators
                        .iter()
                        .map(|d| VariableDeclarator { initializer: None, ..d.clone() })
                        .collect()
                },
                modifiers: Cell::new(if local.is_const { Modifier::Const } else { Modifier::None }),
                module_name: module_name.to_vec(),
                name: local.declarators[0].name.clone(),
                name_span: local.declarators[0].name_span,
                span: local.span,
                ..Default::default()
            }));

            // Set where the line stands, in the order the script runs
            for declarator in &local.declarators {
                if !local.is_const {
                    if let Some(value) = &declarator.initializer {
                        rewritten.push(Statement::from(ExpressionStatement {
                            expression: Some(Expression::from(AssignmentExpression {
                                target: Some(Expression::from(NameExpression {
                                    name: declarator.name.clone(),
                                    span: declarator.name_span,
                                    ..Default::default()
                                })),
                                value: Some(value.clone()),
                                span: local.span,
                                ..Default::default()
                            })),
                            span: local.span,
                        }));
                    }
                }
            }
        }

        let mut statements = rewritten;
        if statements.is_empty() || !matches!(statements.last(), Some(Statement::ReturnStatement(_))) {
            let last = match statements.last() {
                Some(statement) => statement.span(),
                None => self.from(start),
            };
            statements.push(Statement::from(ReturnStatement {
                value: Some(Expression::from(LiteralExpression {
                    literal: TokenKind::Null,
                    text: "null".to_string(),
                    span: last,
                })),
                span: last,
            }));
        }

        let span = self.from(start);
        let mut name = "main".to_string();
        let mut suffix = 1;
        while self.tokens.iter().any(|t| t.kind == TokenKind::Identifier && self.text_of(*t) == name) {
            name = format!("main{}", suffix);
            suffix += 1;
        }

        let first = statements[0].span();
        MemberDeclaration::from(MethodDeclaration {
            name,
            is_script_body: true,
            name_span: first,
            return_type: Some(TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: first })),
            body: Some(Rc::new(BlockStatement { statements, span })),
            module_name: module_name.to_vec(),
            span,
            ..Default::default()
        })
    }

    fn parse_import(&mut self) -> Rc<ImportSyntax> {
        let start = self.index;
        self.expect(TokenKind::Import, "'import'");

        let mut import = ImportSyntax::default();
        let mut names: Vec<String> = Vec::new();

        // Two spellings: `import M.N;` brings in a module, `import { A, B } from M.N;` brings in
        // names. The brace is what tells them apart, and it is the first token either way.
        if self.at(TokenKind::LeftBrace) {
            let names_start = self.index;
            self.advance();

            while !self.at(TokenKind::RightBrace) && !self.at_end() {
                let name = self.expect(TokenKind::Identifier, "a name");
                names.push(self.text_of(name));
                if !self.match_(TokenKind::Comma) {
                    break;
                }
            }

            self.expect(TokenKind::RightBrace, "'}'");
            import.names_span = self.from(names_start);
            self.expect(TokenKind::Identifier, "'from'");
        }

        let (parts, _) = self.parse_dotted_name();
        self.match_(TokenKind::Semicolon);
        import.parts = parts;
        import.names = names;
        Rc::new(self.finish(import, start))
    }

    // `using Name = Some.Type;`, and not the statement `using (resource) { }`
    fn is_using_alias(&self) -> bool {
        self.at(TokenKind::Using) && self.peek(1).kind == TokenKind::Identifier && self.peek(2).kind == TokenKind::Equal
    }

    // `using Clock = System.DateTime;` is C#'s; a type is named with `type`, which also reaches past the file
    fn refuse_using_alias(&mut self) {
        self.expect(TokenKind::Using, "'using'");
        let name = self.expect(TokenKind::Identifier, "an alias name");
        let text = self.text_of(name);
        self.error_at(DiagId::UnexpectedToken, name.span, "a type is named with 'type'", &format!("write 'type {text} = ...;'"));
        self.expect(TokenKind::Equal, "'='");
        self.parse_type();
        self.match_(TokenKind::Semicolon);
    }

    fn parse_dotted_name(&mut self) -> (Vec<String>, Span) {
        let start = self.index;
        let first = self.expect(TokenKind::Identifier, "a name");
        let mut parts = vec![self.text_of(first)];

        while self.match_(TokenKind::Dot) {
            let part = self.expect(TokenKind::Identifier, "a name");
            parts.push(self.text_of(part));
        }

        (parts, self.from(start))
    }
}

/// Turning tokens into a syntax tree.
#[cfg(test)]
mod tests {
    use super::*;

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
        let (unit, diagnostics) = parse_unit(&format!("class T {{ static function m() {{ let x = {}; }} }}", expression));

        assert!(diagnostics.count() == 0, "{}", messages(&diagnostics));

        let method = method_at(type_at(&unit, 0), 0);
        let Statement::LocalDeclarationStatement(declaration) = &body_of(method)[0] else { panic!("not a declaration") };
        declaration.declarators[0].initializer.clone().unwrap()
    }

    #[test]
    fn a_module_its_imports_and_its_types_are_read() {
        let (unit, diagnostics) = parse_unit(
            "module Game.Systems\n\
             import Game.Core;\n\
             import { Vector3, Quaternion } from Game.Math;\n\
             type Vec = Game.Math.Vector3;\n\
             \n\
             public class Mover { }\n",
        );

        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        assert_eq!(vec!["Game", "Systems"], unit.module_name);
        assert_eq!(2, unit.imports.len());
        assert_eq!(vec!["Vector3", "Quaternion"], unit.imports[1].names);
        assert_eq!("Vec", unit.types[0].name());
        assert_eq!("Mover", unit.types[1].name());
    }

    #[test]
    fn modifiers_are_read_in_any_order() {
        // Rejecting one order would enforce a house style rather than a rule of the language.
        for source in ["public static class A { }", "static public class A { }"] {
            let (unit, _) = parse_unit(source);
            assert_eq!(Modifier::Public | Modifier::Static, unit.types[0].modifiers());
        }
    }

    #[test]
    fn class_members_are_told_apart_by_their_shape() {
        let (unit, diagnostics) = parse_unit(
            "class Thing {\n\
                 count: int;\n\
                 name: string = \"x\";\n\
                 Thing(n: int) { }\n\
                 public function twice(v: int): int { return v * 2; }\n\
                 static function nothing() { }\n\
             }\n",
        );

        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let members = &type_at(&unit, 0).members;

        assert!(matches!(members[0], MemberDeclaration::FieldDeclaration(_)));
        assert!(matches!(members[1], MemberDeclaration::FieldDeclaration(_)));
        assert!(matches!(members[2], MemberDeclaration::ConstructorDeclaration(_)));
        assert!(matches!(members[3], MemberDeclaration::MethodDeclaration(_)));
        assert!(matches!(members[4], MemberDeclaration::MethodDeclaration(_)));
    }

    #[test]
    fn precedence_follows_the_call_graph() {
        // a + b * c groups the multiplication, because the additive level calls the multiplicative
        // one and not the other way round.
        let Expression::BinaryExpression(sum) = parse_expr("a + b * c") else { panic!("not binary") };
        assert_eq!(TokenKind::Plus, sum.operator);
        assert!(matches!(sum.left, Some(Expression::NameExpression(_))));
        assert!(matches!(sum.right, Some(Expression::BinaryExpression(_))));
    }

    #[test]
    fn binary_operators_are_left_associative() {
        // a - b - c is (a - b) - c. Right association would quietly change what arithmetic means.
        let Expression::BinaryExpression(outer) = parse_expr("a - b - c") else { panic!("not binary") };
        assert!(matches!(outer.left, Some(Expression::BinaryExpression(_))));
        assert!(matches!(outer.right, Some(Expression::NameExpression(_))));
    }

    #[test]
    fn assignment_is_right_associative() {
        let Expression::AssignmentExpression(outer) = parse_expr("a = b = c") else { panic!("not an assignment") };
        assert!(matches!(outer.target, Some(Expression::NameExpression(_))));
        assert!(matches!(outer.value, Some(Expression::AssignmentExpression(_))));
    }

    #[test]
    fn generic_arguments_and_less_than_are_told_apart() {
        // The parser reads a type argument list and rewinds when it does not close, which is the one
        // place it speculates.
        let Expression::BinaryExpression(comparison) = parse_expr("a < b") else { panic!("not binary") };
        assert_eq!(TokenKind::Less, comparison.operator);

        let Expression::InvocationExpression(call) = parse_expr("Make<int>(1)") else { panic!("not a call") };
        let Some(Expression::NameExpression(target)) = &call.target else { panic!("not a name") };
        assert_eq!(1, target.type_arguments.len());
    }

    #[test]
    fn adjacent_greater_tokens_become_a_right_shift() {
        // Two Greater tokens with nothing between them; the lexer cannot join them because
        // List<List<int>> ends the same way.
        let Expression::BinaryExpression(shift) = parse_expr("a >> b") else { panic!("not binary") };
        assert_eq!(TokenKind::GreaterGreaterEqual, shift.operator);
    }

    #[test]
    fn nested_generics_closing_with_two_brackets_are_not_a_shift() {
        let (unit, diagnostics) = parse_unit("class T { table: Map<string, List<int>>; }");

        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        assert!(matches!(type_at(&unit, 0).members[0], MemberDeclaration::FieldDeclaration(_)));
    }

    #[test]
    fn arrays_and_nullables_stack_in_the_order_they_were_written() {
        let (unit, _) = parse_unit("class T { a: int[]?; b: int?[]; }");
        let declaration = type_at(&unit, 0);

        let Some(TypeSyntax::NullableTypeSyntax(nullable_array)) = &field_at(declaration, 0).r#type else { panic!("not nullable") };
        assert!(matches!(nullable_array.element, Some(TypeSyntax::ArrayTypeSyntax(_))));

        let Some(TypeSyntax::ArrayTypeSyntax(array_of_nullable)) = &field_at(declaration, 1).r#type else { panic!("not an array") };
        assert!(matches!(array_of_nullable.element, Some(TypeSyntax::NullableTypeSyntax(_))));
    }

    #[test]
    fn array_creation_remembers_whether_elements_were_written() {
        let Expression::ArrayCreationExpression(sized) = parse_expr("new int[8]") else { panic!("not an array creation") };
        assert!(!sized.has_elements);

        let Expression::ArrayCreationExpression(listed) = parse_expr("new int[] { 1, 2 }") else { panic!("not an array creation") };
        assert!(listed.has_elements);
        assert_eq!(2, listed.elements.len());

        let Expression::ArrayCreationExpression(empty) = parse_expr("new int[] { }") else { panic!("not an array creation") };
        assert!(empty.has_elements);
        assert!(empty.elements.is_empty());
    }

    #[test]
    fn every_statement_form_is_recognised() {
        let (unit, diagnostics) = parse_unit(
            "class T {\n\
                 static function m(xs: int[]) {\n\
                     let i = 0;\n\
                     if (i > 0) { i = 1; } else { i = 2; }\n\
                     while (i < 3) { i++; }\n\
                     do { i--; } while (i > 0);\n\
                     for (let j = 0; j < 3; j++) { i += j; }\n\
                     foreach (const x in xs) { i += x; }\n\
                     switch (i) { case 1: break; case 2: case 3: continue; default: break; }\n\
                     try { i = 1; } catch (Error e) { i = 2; } finally { i = 3; }\n\
                     ;\n\
                     return;\n\
                 }\n\
             }\n",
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
    }

    #[test]
    fn several_case_labels_can_share_one_body() {
        let (unit, _) = parse_unit("class T { static void m(i: int) { switch (i) { case 1: case 2: return; } } }");

        let method = method_at(type_at(&unit, 0), 0);
        let Statement::SwitchStatement(switch_statement) = &body_of(method)[0] else { panic!("not a switch") };

        assert_eq!(1, switch_statement.sections.len());
        assert_eq!(2, switch_statement.sections[0].labels.len());
    }

    #[test]
    fn a_declaration_and_an_expression_statement_are_told_apart() {
        let (unit, diagnostics) = parse_unit("class T { static function m(thing: Thing) { const other = thing; thing.Go(); } }");

        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));
        let statements = body_of(method_at(type_at(&unit, 0), 0));

        assert!(matches!(statements[0], Statement::LocalDeclarationStatement(_)));
        assert!(matches!(statements[1], Statement::ExpressionStatement(_)));
    }

    #[test]
    fn enums_flags_and_function_types_are_read() {
        let (unit, diagnostics) = parse_unit(
            "enum Colour : int { Red = 1, Green, Blue }\n\
             flags Access { None = 0, Read = 1, Write = 2 }\n\
             type Handler = (value: int) => void;\n",
        );

        assert!(diagnostics.items().is_empty(), "{}", messages(&diagnostics));

        let MemberDeclaration::EnumDeclaration(colour) = &unit.types[0] else { panic!("not an enum") };
        assert!(!colour.is_flags);
        assert_eq!(3, colour.members.len());

        let MemberDeclaration::EnumDeclaration(access) = &unit.types[1] else { panic!("not an enum") };
        assert!(access.is_flags);
        let MemberDeclaration::DelegateDeclaration(handler) = &unit.types[2] else { panic!("not a delegate") };
        assert_eq!(1, handler.parameters.len());
    }

    #[test]
    fn a_parse_error_does_not_swallow_the_rest_of_the_file() {
        // One missing brace should report one problem, not turn everything after it into noise.
        let (unit, diagnostics) = parse_unit(
            "class Broken { static void m() { int x = ; } }\n\
             class Fine { }\n",
        );

        assert!(!diagnostics.items().is_empty());
        assert!(unit.types.iter().any(|t| t.name() == "Fine"));
    }

    #[test]
    fn the_whole_corpus_parses_without_a_diagnostic() {
        // The examples compile under the C++ implementation, so anything reported here is this
        // parser being wrong rather than the source being wrong.
        fn collect(directory: &std::path::Path, into: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(directory) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, into);
                } else if path.extension().is_some_and(|e| e == "asl") {
                    into.push(path);
                }
            }
        }

        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../csharp/Tests/corpus");
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        collect(&corpus, &mut files);

        assert!(files.len() > 20, "expected the example corpus, found {} files", files.len());

        let mut failures: Vec<String> = Vec::new();
        let mut types = 0;

        for path in &files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let file = Rc::new(SourceFile::new(name.clone(), std::fs::read_to_string(path).unwrap()));
            let mut diagnostics = DiagnosticBag::new();
            let unit = Parser::parse(&file, &mut diagnostics);
            types += unit.types.len();

            if diagnostics.count() > 0 {
                failures.push(format!("{}: {}", name, diagnostics.items()[0].format(Some(&*file))));
            }
        }

        assert!(
            failures.is_empty(),
            "{}/{} files failed:\n{}",
            failures.len(),
            files.len(),
            failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
        );

        assert!(types > 30, "only {} types across the corpus", types);
    }
}
