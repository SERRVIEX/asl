//! Its fields (`_following`, `_destructured`) are on the `Parser` struct in `parser.rs`.

use std::rc::Rc;

use super::parser::Parser;
use crate::diagnostics::DiagId;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::source::Span;
use crate::syntax::expressions::*;
use crate::syntax::node::*;
use crate::syntax::statements::*;

/// Statements.
impl<'a> Parser<'a> {
    pub(super) fn parse_block(&mut self) -> Rc<BlockStatement> {
        let start = self.index;
        self.expect(TokenKind::LeftBrace, "'{'");

        let mut statements: Vec<Statement> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let before = self.index;
            let statement = self.parse_statement();
            statements.push(statement);

            // A statement that is two (a function that calls itself: its variable, then the function put in it)
            if let Some(following) = self.following.take() {
                statements.push(following);
            }

            if self.index == before {
                // Nothing consumed: skip the token so the block cannot loop on it forever. The
                // statement parser has already reported why.
                self.advance();
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
        Rc::new(self.finish(BlockStatement { statements, span: Span::default() }, start))
    }

    pub(super) fn parse_statement(&mut self) -> Statement {
        match self.kind() {
            TokenKind::LeftBrace => Statement::from(self.parse_block()),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::Do => self.parse_do_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Foreach => self.parse_foreach(),
            TokenKind::Switch => self.parse_switch(),
            TokenKind::Return => self.parse_return(),
            TokenKind::Yield => self.parse_yield(),
            TokenKind::Break => self.parse_simple(|span| Statement::from(BreakStatement { span })),
            TokenKind::Continue => self.parse_simple(|span| Statement::from(ContinueStatement { span })),
            TokenKind::Throw => self.parse_throw(),
            TokenKind::Try => self.parse_try(),
            TokenKind::Using => self.parse_using_statement(),
            TokenKind::Semicolon => self.parse_empty(),
            _ => self.parse_declaration_or_expression(),
        }
    }

    /// C#'s `ParseSimple<T>() where T : Statement, new()`: the statement is made by `make`, given its span.
    fn parse_simple(&mut self, make: fn(Span) -> Statement) -> Statement {
        let start = self.index;
        self.advance();
        self.match_(TokenKind::Semicolon);
        make(self.from(start))
    }

    fn parse_empty(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        Statement::from(self.finish(EmptyStatement { span: Span::default() }, start))
    }

    fn parse_if(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");
        let condition = self.parse_expression();
        self.expect(TokenKind::RightParen, "')'");

        let then_branch = self.parse_statement();
        let mut statement = IfStatement {
            condition: Some(condition),
            then_branch: Some(then_branch),
            ..Default::default()
        };
        if self.match_(TokenKind::Else) {
            statement.else_branch = Some(self.parse_statement());
        }

        Statement::from(self.finish(statement, start))
    }

    fn parse_while(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");
        let condition = self.parse_expression();
        self.expect(TokenKind::RightParen, "')'");
        let body = self.parse_statement();
        Statement::from(self.finish(
            WhileStatement { condition: Some(condition), body: Some(body), ..Default::default() },
            start,
        ))
    }

    fn parse_do_while(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        let body = self.parse_statement();
        self.expect(TokenKind::While, "'while'");
        self.expect(TokenKind::LeftParen, "'('");
        let condition = self.parse_expression();
        self.expect(TokenKind::RightParen, "')'");
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(
            DoWhileStatement { body: Some(body), condition: Some(condition), ..Default::default() },
            start,
        ))
    }

    fn parse_for(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");

        let mut statement = ForStatement::default();
        if !self.at(TokenKind::Semicolon) {
            statement.initializer = Some(self.parse_declaration_or_expression());
        } else {
            self.advance();
        }

        if !self.at(TokenKind::Semicolon) {
            statement.condition = Some(self.parse_expression());
        }

        self.expect(TokenKind::Semicolon, "';'");

        let mut increments: Vec<Expression> = Vec::new();
        while !self.at(TokenKind::RightParen) && !self.at_end() {
            increments.push(self.parse_expression());
            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        self.expect(TokenKind::RightParen, "')'");
        statement.increments = increments;
        statement.body = Some(self.parse_statement());
        Statement::from(self.finish(statement, start))
    }

    fn parse_foreach(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");

        let mut statement = ForeachStatement::default();
        let mut names: Vec<VariableDeclarator> = Vec::new();

        // `foreach (const [key, value] in map)` unpacks each element; `let` and `const` infer its type
        if !self.match_(TokenKind::Let) {
            self.expect(TokenKind::Const, "'const' or 'let'");
        }

        // `foreach (const [key, value] in map)` unpacks each element. Brackets rather than
        // parentheses, so the pattern cannot be mistaken for a parenthesised expression.
        if self.match_(TokenKind::LeftBracket) {
            statement.is_destructuring = true;
            while !self.at(TokenKind::RightBracket) && !self.at_end() {
                let name = self.expect(TokenKind::Identifier, "a name");
                names.push(VariableDeclarator::new(self.text_of(name), name.span, None));
                if !self.match_(TokenKind::Comma) {
                    break;
                }
            }

            self.expect(TokenKind::RightBracket, "']'");
        } else {
            let name = self.expect(TokenKind::Identifier, "a name");
            names.push(VariableDeclarator::new(self.text_of(name), name.span, None));
        }

        self.expect(TokenKind::In, "'in'");
        statement.names = names;
        statement.collection = Some(self.parse_expression());
        self.expect(TokenKind::RightParen, "')'");
        statement.body = Some(self.parse_statement());
        Statement::from(self.finish(statement, start))
    }

    // `case 3:`, `case "a":`, `case Mood.Calm:` stay constants (a jump table where they are numbers); anything else a
    // switch expression's arm takes is a pattern: `case int n when n < 0:`, `case > 10 and < 20:`, `case string:`
    fn parse_case_label(&mut self) -> Expression {
        let start = self.index;
        let mut condition = self.parse_pattern();
        if self.at(TokenKind::Identifier) && self.text_of(self.current()) == "when" {
            self.advance();
            let guard = self.parse_expression();
            condition = Some(match condition {
                None => guard,
                Some(condition) => Expression::from(BinaryExpression {
                    operator: TokenKind::AmpersandAmpersand,
                    left: Some(condition),
                    right: Some(guard),
                    span: self.from(start),
                }),
            });
        } else if let Some(Expression::BinaryExpression(binary)) = &condition {
            if binary.operator == TokenKind::EqualEqual
                && matches!(binary.left, Some(Expression::ConditionalReceiverExpression(_)))
                && binary.right.is_some()
            {
                return binary.right.clone().unwrap();
            }
        }

        Expression::from(self.finish(
            PatternLabelExpression { condition, span: Span::default() },
            start,
        ))
    }

    fn parse_switch(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");
        let value = self.parse_expression();
        self.expect(TokenKind::RightParen, "')'");
        self.expect(TokenKind::LeftBrace, "'{'");

        let mut sections: Vec<Rc<SwitchSection>> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let section_start = self.index;
            let mut section = SwitchSection::default();
            let mut labels: Vec<Expression> = Vec::new();

            // Labels stack up until a statement appears, so several cases can share one body without
            // a rule about falling through.
            while self.at(TokenKind::Case) || self.at(TokenKind::Default) {
                if self.match_(TokenKind::Default) {
                    section.has_default = true;
                } else {
                    self.advance();
                    labels.push(self.parse_case_label());
                }

                self.expect(TokenKind::Colon, "':'");
            }

            let mut statements: Vec<Statement> = Vec::new();
            while !self.at(TokenKind::Case) && !self.at(TokenKind::Default) && !self.at(TokenKind::RightBrace) && !self.at_end() {
                let before = self.index;
                statements.push(self.parse_statement());
                if self.index == before {
                    self.advance();
                }
            }

            section.labels = labels;
            section.statements = statements;
            sections.push(Rc::new(self.finish(section, section_start)));
        }

        self.expect(TokenKind::RightBrace, "'}'");
        Statement::from(self.finish(
            SwitchStatement { value: Some(value), sections, ..Default::default() },
            start,
        ))
    }

    fn parse_return(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        let value = if self.at(TokenKind::Semicolon) { None } else { Some(self.parse_expression()) };
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(ReturnStatement { value, span: Span::default() }, start))
    }

    fn parse_yield(&mut self) -> Statement {
        let start = self.index;
        self.advance();

        if self.match_(TokenKind::Break) {
            self.match_(TokenKind::Semicolon);
            return Statement::from(self.finish(YieldBreakStatement { span: Span::default() }, start));
        }

        self.match_(TokenKind::Return);
        let value = self.parse_expression();
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(YieldReturnStatement { value: Some(value), span: Span::default() }, start))
    }

    fn parse_throw(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        let value = if self.at(TokenKind::Semicolon) { None } else { Some(self.parse_expression()) };
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(ThrowStatement { value, span: Span::default() }, start))
    }

    fn parse_try(&mut self) -> Statement {
        let start = self.index;
        self.advance();

        let mut statement = TryStatement { body: Some(self.parse_block()), ..Default::default() };
        let mut catches: Vec<Rc<CatchClause>> = Vec::new();

        while self.at(TokenKind::Catch) {
            let catch_start = self.index;
            self.advance();
            let mut clause = CatchClause::default();

            if self.match_(TokenKind::LeftParen) {
                clause.exception_type = Some(self.parse_type());
                if self.at(TokenKind::Identifier) {
                    let name = self.advance();
                    clause.name = self.text_of(name);
                    clause.name_span = name.span;
                }

                self.expect(TokenKind::RightParen, "')'");
            }

            clause.body = Some(self.parse_block());
            catches.push(Rc::new(self.finish(clause, catch_start)));
        }

        if self.match_(TokenKind::Finally) {
            statement.finally_block = Some(self.parse_block());
        }

        statement.catches = catches;
        Statement::from(self.finish(statement, start))
    }

    fn parse_using_statement(&mut self) -> Statement {
        let start = self.index;
        self.advance();
        self.expect(TokenKind::LeftParen, "'('");

        let mut statement = UsingStatement::default();
        let mark = self.index;

        // `using (Stream s = open())` declares; `using (existing)` does not. Telling them apart needs
        // only a look for a name followed by '=' after a type.
        if self.match_(TokenKind::Let) || self.match_(TokenKind::Const) {
            statement.declares = true;
        } else if self.starts_type() {
            self.parse_type();
            if self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Equal {
                statement.declares = true;
            }

            self.index = mark;
            if statement.declares {
                statement.r#type = Some(self.parse_type());
            }
        }

        if statement.declares {
            let name = self.expect(TokenKind::Identifier, "a name");
            statement.name = self.text_of(name);
            statement.name_span = name.span;
            self.expect(TokenKind::Equal, "'='");
        }

        statement.resource = Some(self.parse_expression());
        self.expect(TokenKind::RightParen, "')'");
        statement.body = Some(self.parse_statement());
        Statement::from(self.finish(statement, start))
    }

    /// Reads either a local declaration or an expression statement.
    ///
    /// The two begin identically — `Foo bar` declares, `foo.bar` does not — so the
    /// declaration is attempted first and abandoned if what follows the type is not a name. The
    /// speculation is bounded to a type and one identifier, which is why it is affordable.
    pub(super) fn parse_declaration_or_expression(&mut self) -> Statement {
        let start = self.index;

        // `function name(a: int): Type { ... }` inside a function: a function of its own, its locals in reach
        if self.at(TokenKind::Identifier)
            && self.text_of(self.current()) == "function"
            && self.peek(1).kind == TokenKind::Identifier
            && matches!(self.peek(2).kind, TokenKind::LeftParen | TokenKind::Less)
            || self.at(TokenKind::Async)
                && self.peek(1).kind == TokenKind::Identifier
                && self.text_of(self.peek(1)) == "function"
                && self.peek(2).kind == TokenKind::Identifier
        {
            return self.parse_local_function(start);
        }

        if self.at(TokenKind::Const) || self.at(TokenKind::Let) {
            return self.parse_local_declaration(start);
        }

        if self.at(TokenKind::Ref) {
            return self.parse_ref_local(start);
        }

        let expression = self.parse_expression();
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(ExpressionStatement { expression: Some(expression), span: Span::default() }, start))
    }

    /// A function declared inside another: `const name = (a: int): Type => { ... };`, its locals captured as an
    /// arrow's are. One that calls itself is a variable of its function type first, the arrow put in it after
    /// (`let name: (a: int) => Type; name = ...;`), so the arrow has the name to call.
    fn parse_local_function(&mut self, start: usize) -> Statement {
        let is_async = self.match_(TokenKind::Async);
        self.advance();
        let name = self.advance();
        let named = self.text_of(name);
        if self.at(TokenKind::Less) {
            let span = self.current().span;
            self.error_at(
                DiagId::UnexpectedToken,
                span,
                "a function declared inside another is not generic",
                "declare it in the module, beside the function it is in",
            );
            self.parse_type_parameters();
        }

        let parameters = self.parse_function_parameters();
        let returns = if self.match_(TokenKind::Colon) { Some(self.parse_type()) } else { None };
        let body_start = self.index;
        let body = self.parse_block();

        let mut calls_itself = false;
        let mut gives_value = false;
        for i in body_start..self.index {
            if self.tokens[i].kind == TokenKind::Identifier && self.text_of(self.tokens[i]) == named && self.tokens[i - 1].kind != TokenKind::Dot {
                calls_itself = true;
            }
            if self.tokens[i].kind == TokenKind::Return && self.tokens[i + 1].kind != TokenKind::Semicolon {
                gives_value = true;
            }
        }

        let takes_rest_or_defaults = parameters.iter().any(|p| p.is_varargs || p.default_value.is_some());
        let types: Vec<TypeSyntax> = parameters
            .iter()
            .map(|p| p.r#type.clone().unwrap_or_else(|| TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: p.span })))
            .collect();
        let arrow = Expression::from(self.finish(
            AnonymousMethodExpression {
                parameters,
                body: Some(body),
                is_async,
                return_type: returns.clone(),
                ..Default::default()
            },
            start,
        ));

        if !calls_itself {
            return Statement::from(self.finish(
                LocalDeclarationStatement {
                    is_const: true,
                    is_let_or_const: true,
                    is_auto: true,
                    declarators: vec![VariableDeclarator::new(named, name.span, Some(arrow))],
                    ..Default::default()
                },
                start,
            ));
        }

        // Its type, for the variable it is put in: what it takes and what it gives
        if returns.is_none() && (gives_value || is_async) || takes_rest_or_defaults {
            let advice = if takes_rest_or_defaults {
                "a function declared inside another that calls itself takes no '...' and no defaults".to_string()
            } else {
                format!("write what it returns: 'function {}(...): Type'", named)
            };
            self.error_at(DiagId::UnexpectedToken, name.span, &format!("'{}' calls itself, so its type is written in full", named), &advice);
        }

        let mut types = types;
        let none = match &returns {
            None => true,
            Some(TypeSyntax::PredefinedTypeSyntax(predefined)) => predefined.keyword == TokenKind::Void,
            Some(_) => false,
        };
        if !none {
            types.push(returns.unwrap());
        }
        let r#type = TypeSyntax::from(NamedTypeSyntax {
            segments: vec![NameSegment::new(if none { "Action" } else { "Func" }.to_string(), name.span, types)],
            span: name.span,
        });

        let assignment = Expression::from(self.finish(
            AssignmentExpression {
                target: Some(Expression::from(NameExpression { name: named.clone(), span: name.span, ..Default::default() })),
                value: Some(arrow),
                ..Default::default()
            },
            start,
        ));
        self.following = Some(Statement::from(self.finish(
            ExpressionStatement { expression: Some(assignment), span: Span::default() },
            start,
        )));
        Statement::from(self.finish(
            LocalDeclarationStatement {
                is_let_or_const: true,
                r#type: Some(r#type),
                declarators: vec![VariableDeclarator::new(named, name.span, None)],
                ..Default::default()
            },
            start,
        ))
    }

    /// `ref p = ref items[i];`, `ref final p: Point = ref items[i];`: a ref local, C#'s `ref var`. One name, and what
    /// it names after `= ref`.
    fn parse_ref_local(&mut self, start: usize) -> Statement {
        self.advance();
        let mut statement = LocalDeclarationStatement { is_ref: true, is_let_or_const: true, ..Default::default() };
        if self.match_(TokenKind::Final) {
            statement.is_ref_final = true;
        }

        let name = self.expect(TokenKind::Identifier, "a variable name");
        if self.match_(TokenKind::Colon) {
            statement.r#type = Some(self.parse_type());
        }

        self.expect(TokenKind::Equal, "'= ref' and the variable it names");
        self.expect(TokenKind::Ref, "'ref' and the variable it names");
        let value = self.parse_expression();
        statement.is_auto = statement.r#type.is_none();
        statement.declarators = vec![VariableDeclarator::new(self.text_of(name), name.span, Some(value))];
        self.match_(TokenKind::Semicolon);
        Statement::from(self.finish(statement, start))
    }

    fn parse_local_declaration(&mut self, start: usize) -> Statement {
        let read_only = self.at(TokenKind::Const);
        self.advance();
        self.parse_let_or_const(LocalDeclarationStatement::default(), start, read_only)
    }

    /// `let` / `const` declarators after the keyword: `name = value`, or `name: Type = value`, separated
    /// by commas. Inferred unless a type is written; the first written type is the declaration's.
    fn parse_let_or_const(&mut self, mut statement: LocalDeclarationStatement, start: usize, read_only: bool) -> Statement {
        statement.is_const = read_only;
        statement.is_let_or_const = true;
        let mut declarators: Vec<VariableDeclarator> = Vec::new();
        loop {
            // `const { a, b } = o;`, `const [x, y] = xs;`: a name for the value, and one for each name the pattern takes
            if self.at(TokenKind::LeftBrace) || self.at(TokenKind::LeftBracket) {
                let pattern_start = self.index;
                let mut pattern = self.parse_destructuring();
                if self.match_(TokenKind::Colon) {
                    pattern.r#type = Some(self.parse_type());
                }

                self.expect(TokenKind::Equal, "'=' and the value it takes apart");
                let value = self.parse_expression();
                let held = format!("$destructured{}", self.destructured);
                self.destructured += 1;
                let r#where = self.from(pattern_start);
                let initializer = match &pattern.r#type {
                    None => value,
                    Some(whole) => Expression::from(DestructuredExpression {
                        source: Some(value),
                        whole_as: Some(whole.clone()),
                        span: r#where,
                        ..Default::default()
                    }),
                };
                declarators.push(VariableDeclarator::new(held.clone(), r#where, Some(initializer)));
                self.lower(&pattern, &held, r#where, &mut declarators);
                if !self.match_(TokenKind::Comma) {
                    break;
                }
                continue;
            }

            let name = self.expect(TokenKind::Identifier, "a variable name");
            if self.match_(TokenKind::Colon) {
                let r#type = self.parse_type();
                if statement.r#type.is_none() {
                    statement.r#type = Some(r#type);
                }
            }

            let initializer = if self.match_(TokenKind::Equal) { Some(self.parse_expression()) } else { None };
            // `let x;` says nothing of what x is: C#'s `var x;` is refused too (`let x: int;` is C#'s `int x;`)
            if initializer.is_none() && statement.r#type.is_none() && name.kind == TokenKind::Identifier {
                let text = self.text_of(name);
                self.error_at(
                    DiagId::UnexpectedToken,
                    name.span,
                    &format!("'{text}' has no type and no value"),
                    &format!("write its type ('let {text}: int;') or give it a value"),
                );
            }

            declarators.push(VariableDeclarator::new(self.text_of(name), name.span, initializer));
            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        statement.is_auto = statement.r#type.is_none();
        self.match_(TokenKind::Semicolon);
        statement.declarators = declarators;
        Statement::from(self.finish(statement, start))
    }

    fn parse_destructuring(&mut self) -> Pattern {
        let mut pattern = Pattern { is_array: self.at(TokenKind::LeftBracket), entries: Vec::new(), r#type: None };
        let close = if pattern.is_array { TokenKind::RightBracket } else { TokenKind::RightBrace };
        self.advance();
        let mut index = 0;
        while !self.at(close) && !self.at_end() {
            // `[a, , b]`: an item left out
            if pattern.is_array && self.at(TokenKind::Comma) {
                self.advance();
                index += 1;
                continue;
            }

            if self.match_(TokenKind::Ellipsis) {
                let rest = self.expect(TokenKind::Identifier, "the name the rest is given");
                pattern.entries.push(PatternEntry::new(None, index, self.text_of(rest), rest.span, None, None, true));
                break;
            }

            let mut key: Option<String> = None;
            if !pattern.is_array {
                let written = if self.at(TokenKind::StringLiteral) { self.advance() } else { self.member_name() };
                let text = if written.kind == TokenKind::StringLiteral {
                    Self::unquote(&self.text_of(written))
                } else {
                    self.text_of(written)
                };
                key = Some(text.clone());
                // `{ title }` gives the field's name; `{ title: heading }` another; `{ "aria-label": label }` has to
                if !self.match_(TokenKind::Colon) {
                    if written.kind == TokenKind::StringLiteral {
                        self.expect(TokenKind::Colon, "':' and the name it is given");
                    }
                    let given = if self.match_(TokenKind::Equal) { Some(self.parse_expression()) } else { None };
                    pattern.entries.push(PatternEntry::new(Some(text.clone()), index, text, written.span, None, given, false));
                    if !self.match_(TokenKind::Comma) {
                        break;
                    }
                    continue;
                }
            }

            let mut nested: Option<Pattern> = None;
            let mut name = Token::default();
            if self.at(TokenKind::LeftBrace) || self.at(TokenKind::LeftBracket) {
                nested = Some(self.parse_destructuring());
            } else {
                name = self.expect(TokenKind::Identifier, "a variable name");
            }

            let fallback = if self.match_(TokenKind::Equal) { Some(self.parse_expression()) } else { None };
            let given_name = if nested.is_none() { self.text_of(name) } else { String::new() };
            pattern.entries.push(PatternEntry::new(key, index, given_name, name.span, nested, fallback, false));
            index += 1;
            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        self.expect(close, if pattern.is_array { "']'" } else { "'}'" });
        pattern
    }

    // A pattern as declarators: each name read from the value held by `source`, a nested pattern from a name of its own
    fn lower(&mut self, pattern: &Pattern, source: &str, r#where: Span, into: &mut Vec<VariableDeclarator>) {
        let taken: Vec<String> = pattern.entries.iter().filter(|e| !e.is_rest && e.key.is_some()).map(|e| e.key.clone().unwrap()).collect();
        for entry in &pattern.entries {
            let at = if entry.nested.is_none() { entry.name_span } else { r#where };
            let read = Expression::from(DestructuredExpression {
                source: Some(Expression::from(NameExpression { name: source.to_string(), span: at, ..Default::default() })),
                key: entry.key.clone(),
                index: entry.index,
                is_item: pattern.is_array,
                is_rest: entry.is_rest,
                taken: if entry.is_rest { taken.clone() } else { Vec::new() },
                default: entry.default.clone(),
                span: at,
                ..Default::default()
            });

            let Some(nested) = &entry.nested else {
                into.push(VariableDeclarator::new(entry.name.clone(), entry.name_span, Some(read)));
                continue;
            };

            let held = format!("$destructured{}", self.destructured);
            self.destructured += 1;
            into.push(VariableDeclarator::new(held.clone(), at, Some(read)));
            self.lower(nested, &held, at, into);
        }
    }
}

/// A destructuring pattern: `{ a, b: c, d = 1, "aria-label": label, e: { f }, ...rest }` or
/// `[x, , y = 2, [z], ...more]`.
struct Pattern {
    is_array: bool,
    entries: Vec<PatternEntry>,
    r#type: Option<TypeSyntax>,
}

// One entry: the field (or the item's index) it takes, the name it gives or the pattern it is taken apart by, its default
struct PatternEntry {
    key: Option<String>,
    index: i32,
    name: String,
    name_span: Span,
    nested: Option<Pattern>,
    default: Option<Expression>,
    is_rest: bool,
}

impl PatternEntry {
    fn new(
        key: Option<String>,
        index: i32,
        name: String,
        name_span: Span,
        nested: Option<Pattern>,
        default: Option<Expression>,
        is_rest: bool,
    ) -> PatternEntry {
        PatternEntry { key, index, name, name_span, nested, default, is_rest }
    }
}
