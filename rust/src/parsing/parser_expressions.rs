//! Its fields (`_typeInExpression`, `_noArrows`) are on the `Parser` struct in `parser.rs`.

use std::rc::Rc;

use super::parser::Parser;
use crate::diagnostics::DiagId;
use crate::lexing::lexer::Lexer;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use crate::source::Span;
use crate::syntax::declarations::*;
use crate::syntax::expressions::*;
use crate::syntax::node::*;
use crate::syntax::statements::*;

/// Expressions, in precedence order.
///
/// One method per level, each calling the level above it and looping while its own operator is
/// present. That shape gives left associativity for free and puts the precedence table in the call
/// graph, where it can be read, rather than in an array of numbers that has to be trusted.
impl<'a> Parser<'a> {
    pub(super) fn parse_expression(&mut self) -> Expression {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> Expression {
        let start = self.index;
        let left = self.parse_conditional();

        if !Self::is_assignment_operator(self.kind()) {
            return left;
        }

        let op = self.advance().kind;

        // Right associative, so `a = b = c` assigns c to b and then b to a. Recursing on this level
        // rather than the one above is the whole of that rule.
        let value = self.parse_assignment();
        Expression::from(self.finish(
            AssignmentExpression { operator: op, target: Some(left), value: Some(value), ..Default::default() },
            start,
        ))
    }

    fn is_assignment_operator(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Equal
                | TokenKind::PlusEqual
                | TokenKind::MinusEqual
                | TokenKind::StarEqual
                | TokenKind::SlashEqual
                | TokenKind::PercentEqual
                | TokenKind::AmpersandEqual
                | TokenKind::PipeEqual
                | TokenKind::CaretEqual
                | TokenKind::LessLessEqual
                | TokenKind::GreaterGreaterEqual
                | TokenKind::GreaterGreaterGreaterEqual
                | TokenKind::QuestionQuestionEqual
        )
    }

    fn parse_conditional(&mut self) -> Expression {
        let start = self.index;
        let condition = self.parse_coalesce();

        if !self.match_(TokenKind::Question) {
            return condition;
        }

        let when_true = self.parse_assignment();
        self.expect(TokenKind::Colon, "':'");
        let when_false = self.parse_assignment();

        Expression::from(self.finish(
            ConditionalExpression {
                condition: Some(condition),
                when_true: Some(when_true),
                when_false: Some(when_false),
                span: Span::default(),
            },
            start,
        ))
    }

    fn parse_coalesce(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_or_else, &[TokenKind::QuestionQuestion])
    }

    fn parse_or_else(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_and_also, &[TokenKind::PipePipe])
    }

    fn parse_and_also(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_bitwise_or, &[TokenKind::AmpersandAmpersand])
    }

    fn parse_bitwise_or(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_bitwise_xor, &[TokenKind::Pipe])
    }

    fn parse_bitwise_xor(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_bitwise_and, &[TokenKind::Caret])
    }

    fn parse_bitwise_and(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_equality, &[TokenKind::Ampersand])
    }

    fn parse_equality(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_relational, &[TokenKind::EqualEqual, TokenKind::BangEqual])
    }

    fn parse_additive(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_multiplicative, &[TokenKind::Plus, TokenKind::Minus])
    }

    fn parse_multiplicative(&mut self) -> Expression {
        self.parse_binary_level(Self::parse_unary, &[TokenKind::Star, TokenKind::Slash, TokenKind::Percent])
    }

    fn parse_binary_level(&mut self, next: fn(&mut Self) -> Expression, operators: &[TokenKind]) -> Expression {
        let start = self.index;
        let mut left = next(self);

        while operators.contains(&self.kind()) {
            let op = self.advance().kind;
            let right = next(self);
            left = Expression::from(self.finish(
                BinaryExpression { operator: op, left: Some(left), right: Some(right), span: Span::default() },
                start,
            ));
        }

        left
    }

    fn parse_relational(&mut self) -> Expression {
        let start = self.index;
        let mut left = self.parse_shift();

        loop {
            if self.at(TokenKind::Is) || self.at(TokenKind::As) {
                let is_test = self.at(TokenKind::Is);
                self.advance();
                self.type_in_expression = true;
                let r#type = self.parse_type();
                self.type_in_expression = false;

                // `x is Dog d`: a name straight after the type holds it
                let mut designation: Option<String> = None;
                let mut designation_span = Span::default();
                if is_test && self.at(TokenKind::Identifier) {
                    let named = self.advance();
                    designation = Some(self.text_of(named));
                    designation_span = named.span;
                }

                left = if is_test {
                    Expression::from(self.finish(
                        TypeTestExpression {
                            operand: Some(left),
                            r#type: Some(r#type),
                            designation,
                            designation_span,
                            span: Span::default(),
                        },
                        start,
                    ))
                } else {
                    Expression::from(self.finish(
                        TypeCastExpression { operand: Some(left), r#type: Some(r#type), span: Span::default() },
                        start,
                    ))
                };
                continue;
            }

            if self.at(TokenKind::Less) || self.at(TokenKind::Greater) || self.at(TokenKind::LessEqual) || self.at(TokenKind::GreaterEqual) {
                let op = self.advance().kind;
                let right = self.parse_shift();
                left = Expression::from(self.finish(
                    BinaryExpression { operator: op, left: Some(left), right: Some(right), span: Span::default() },
                    start,
                ));
                continue;
            }

            return left;
        }
    }

    pub(super) fn parse_shift(&mut self) -> Expression {
        let start = self.index;
        let mut left = self.parse_additive();

        loop {
            if self.at(TokenKind::LessLess) {
                self.advance();
                let right = self.parse_additive();
                left = Expression::from(self.finish(
                    BinaryExpression {
                        operator: TokenKind::LessLess,
                        left: Some(left),
                        right: Some(right),
                        span: Span::default(),
                    },
                    start,
                ));
                continue;
            }

            // An unsigned right shift is three, the same way
            if self.at(TokenKind::Greater)
                && self.peek(1).kind == TokenKind::Greater
                && self.peek(2).kind == TokenKind::Greater
                && self.current().span.end == self.peek(1).span.start
                && self.peek(1).span.end == self.peek(2).span.start
            {
                self.advance();
                self.advance();
                self.advance();
                let right = self.parse_additive();
                left = Expression::from(self.finish(
                    BinaryExpression {
                        operator: TokenKind::GreaterGreaterGreater,
                        left: Some(left),
                        right: Some(right),
                        span: Span::default(),
                    },
                    start,
                ));
                continue;
            }

            // A right shift is two Greater tokens with nothing between them. The lexer cannot join
            // them, because `List<List<int>>` ends in the same two characters and closes two type
            // argument lists — only here, where an expression is being read, is the answer knowable.
            // The adjacency test is what tells `a >> b` from `Foo<Bar<int> > x`.
            if self.at(TokenKind::Greater) && self.peek(1).kind == TokenKind::Greater && self.current().span.end == self.peek(1).span.start {
                self.advance();
                self.advance();
                let right = self.parse_additive();

                // There is no `>>` token to name, so the compound form stands for it. The bytecode
                // generator has to agree, and it does; it is a wart, and it is the source language's.
                left = Expression::from(self.finish(
                    BinaryExpression {
                        operator: TokenKind::GreaterGreaterEqual,
                        left: Some(left),
                        right: Some(right),
                        span: Span::default(),
                    },
                    start,
                ));
                continue;
            }

            return left;
        }
    }

    fn parse_unary(&mut self) -> Expression {
        let start = self.index;

        if self.at(TokenKind::Await) {
            self.advance();
            let operand = self.parse_unary();
            return Expression::from(self.finish(AwaitExpression { operand: Some(operand), span: Span::default() }, start));
        }

        if self.at(TokenKind::Minus)
            || self.at(TokenKind::Plus)
            || self.at(TokenKind::Bang)
            || self.at(TokenKind::Tilde)
            || self.at(TokenKind::PlusPlus)
            || self.at(TokenKind::MinusMinus)
        {
            let op = self.advance().kind;
            let operand = self.parse_unary();
            return Expression::from(self.finish(UnaryExpression { operator: op, operand: Some(operand), span: Span::default() }, start));
        }

        // A parenthesised cast and a parenthesised expression begin identically, so the contents are
        // read as a type and kept only if what follows could be an operand. `(a) + b` is addition;
        // `(int) + b` is a cast of a unary plus.
        // `(int value) { … }` — a parameter list with a block after it and no keyword in front.
        // Telling it from a parenthesised expression needs a scan to the matching bracket, which is
        // bounded and happens only at a '('.
        // `x => x * 2`, `(a, b) => a - b`, `(a: int) => { … }`
        if !self.no_arrows && self.looks_like_arrow() {
            return self.parse_arrow(start);
        }

        // `async () => { await ... }`, `async x => ...`
        if !self.no_arrows && self.at(TokenKind::Async) && matches!(self.peek(1).kind, TokenKind::LeftParen | TokenKind::Identifier) {
            self.advance();
            if self.looks_like_arrow() {
                let mut arrow = self.parse_arrow(start);
                if let Expression::AnonymousMethodExpression(made) = &mut arrow {
                    Rc::get_mut(made).expect("a node is filled in before it is shared").is_async = true;
                }
                return arrow;
            }

            self.index -= 1;
        }

        // `(x: int) { ... }`: a function written in place takes `=>`; read on as one, so its body is checked
        if self.at(TokenKind::LeftParen) && self.looks_like_anonymous_method() {
            let at = self.current().span;
            let parameters = self.parse_function_parameters();
            self.error_at(DiagId::UnexpectedToken, at, "a function written in place takes '=>'", "write '(x: int) => { ... }'");
            let mut lambda = AnonymousMethodExpression { parameters, ..Default::default() };
            lambda.body = Some(self.parse_block());
            return Expression::from(self.finish(lambda, start));
        }

        if self.at(TokenKind::LeftParen) && self.looks_like_cast() {
            self.advance();
            let r#type = self.parse_type();
            self.expect(TokenKind::RightParen, "')'");
            let operand = self.parse_unary();
            return Expression::from(self.finish(
                CastExpression { r#type: Some(r#type), operand: Some(operand), span: Span::default() },
                start,
            ));
        }

        self.parse_postfix()
    }

    pub(super) fn starts_operand(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Identifier
                | TokenKind::IntLiteral
                | TokenKind::FloatLiteral
                | TokenKind::DoubleLiteral
                | TokenKind::StringLiteral
                | TokenKind::CharLiteral
                | TokenKind::InterpolatedString
                | TokenKind::LeftParen
                | TokenKind::Self_
                | TokenKind::New
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Null
                | TokenKind::Bang
                | TokenKind::Minus
                | TokenKind::Tilde
        )
    }

    /// Whether an arrow function starts here: a name, or a bracketed list, then `=>`.
    fn looks_like_arrow(&self) -> bool {
        if self.at(TokenKind::Identifier) {
            return self.peek(1).kind == TokenKind::EqualGreater;
        }

        if !self.at(TokenKind::LeftParen) {
            return false;
        }

        // Braces may sit inside the parentheses: a parameter destructured, `({ width, pad }: Size) => ...`
        let mut depth = 0;
        let mut braces = 0;
        for i in self.index..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if kind == TokenKind::LeftParen {
                depth += 1;
            } else if kind == TokenKind::RightParen && {
                depth -= 1;
                depth == 0
            } {
                let after = self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind;
                return after == TokenKind::EqualGreater || after == TokenKind::Colon && self.return_type_then_arrow(i + 2);
            } else if kind == TokenKind::LeftBrace {
                braces += 1;
            } else if matches!(kind, TokenKind::EndOfFile | TokenKind::Semicolon)
                || kind == TokenKind::RightBrace && {
                    braces -= 1;
                    braces < 0
                }
            {
                return false;
            }
        }

        false
    }

    // `(x: int): string => ...`: after the colon, a type and then the arrow (not `c ? (a) : b;`)
    fn return_type_then_arrow(&self, from: usize) -> bool {
        let mut depth = 0;
        for i in from..self.tokens.len() {
            match self.tokens[i].kind {
                TokenKind::LeftParen | TokenKind::LeftBracket => depth += 1,
                TokenKind::RightParen | TokenKind::RightBracket => {
                    depth -= 1;
                    if depth < 0 {
                        return false;
                    }
                }
                TokenKind::EqualGreater if depth == 0 => return true,
                TokenKind::Semicolon | TokenKind::LeftBrace | TokenKind::RightBrace | TokenKind::EndOfFile | TokenKind::Equal => return false,
                TokenKind::Comma if depth == 0 => return false,
                _ => {}
            }
        }

        false
    }

    fn parse_arrow(&mut self, start: usize) -> Expression {
        let mut parameters: Vec<Rc<ParameterSyntax>> = Vec::new();
        if self.at(TokenKind::Identifier) {
            let name = self.advance();
            parameters.push(self.untyped(name));
        } else if self.peek(1).kind == TokenKind::Identifier && matches!(self.peek(2).kind, TokenKind::Comma | TokenKind::RightParen) {
            // Names alone: their types come from the delegate the function is given to
            self.advance();
            while self.at(TokenKind::Identifier) {
                let name = self.advance();
                parameters.push(self.untyped(name));
                if !self.match_(TokenKind::Comma) {
                    break;
                }
            }

            self.expect(TokenKind::RightParen, "')'");
        } else {
            parameters.extend(self.parse_function_parameters());
        }

        let returns = if self.match_(TokenKind::Colon) { Some(self.parse_type()) } else { None };
        self.expect(TokenKind::EqualGreater, "'=>'");
        let mut lambda = AnonymousMethodExpression { parameters, return_type: returns, ..Default::default() };
        if self.at(TokenKind::LeftBrace) {
            lambda.body = Some(self.parse_block());
        } else {
            let body_start = self.index;
            let value = self.parse_assignment();
            let returned = Statement::from(self.finish(ReturnStatement { value: Some(value), span: Span::default() }, body_start));
            lambda.body = Some(Rc::new(self.finish(BlockStatement { statements: vec![returned], span: Span::default() }, body_start)));
            lambda.is_arrow = true;
        }

        Expression::from(self.finish(lambda, start))
    }

    // A function written in place's parameters: one with no type written takes the delegate's
    pub(super) fn parse_function_parameters(&mut self) -> Vec<Rc<ParameterSyntax>> {
        let outer = self.in_function_parameters;
        self.in_function_parameters = true;
        let parameters = self.parse_parameter_list();
        self.in_function_parameters = outer;
        parameters
    }

    fn untyped(&self, name: Token) -> Rc<ParameterSyntax> {
        Rc::new(ParameterSyntax { name: self.text_of(name), name_span: name.span, span: name.span, ..Default::default() })
    }

    /// Whether a parenthesised run is a parameter list with a body after it.
    fn looks_like_anonymous_method(&self) -> bool {
        let mut depth = 0;
        for i in self.index..self.tokens.len() {
            let kind = self.tokens[i].kind;

            if kind == TokenKind::LeftParen {
                depth += 1;
            } else if kind == TokenKind::RightParen {
                depth -= 1;
                if depth == 0 {
                    return self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind == TokenKind::LeftBrace;
                }
            } else if kind == TokenKind::EndOfFile {
                return false;
            }
        }

        false
    }

    fn looks_like_cast(&mut self) -> bool {
        let mark = self.index;
        let errors_before = self.diagnostics.count();

        self.advance();
        if !self.starts_type() {
            self.index = mark;
            return false;
        }

        let keyword = Self::is_predefined_type(self.kind());
        self.parse_type();
        let closed = self.at(TokenKind::RightParen);
        let following = self.peek(1).kind;

        self.index = mark;
        self.diagnostics.truncate_to(errors_before);

        if !closed {
            return false;
        }

        // `(int)-3.99`: a type's keyword in parentheses is never a value, so the sign is the operand's
        if keyword && matches!(following, TokenKind::Minus | TokenKind::Plus | TokenKind::MinusMinus | TokenKind::PlusPlus) {
            return true;
        }

        matches!(
            following,
            TokenKind::Identifier
                | TokenKind::IntLiteral
                | TokenKind::FloatLiteral
                | TokenKind::DoubleLiteral
                | TokenKind::StringLiteral
                | TokenKind::CharLiteral
                | TokenKind::InterpolatedString
                | TokenKind::LeftParen
                | TokenKind::Self_
                | TokenKind::Super
                | TokenKind::New
                | TokenKind::Typeof
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Null
                | TokenKind::Bang
                | TokenKind::Tilde
        )
    }

    fn parse_postfix(&mut self) -> Expression {
        let start = self.index;
        let primary = self.parse_primary();
        self.parse_postfix_on(primary, start)
    }

    // The member accesses, indexes, calls and `++`/`--` after an operand. A `?.` takes the rest of
    // the chain as its access, so `a?.B.C()` is skipped whole when `a` is null.
    fn parse_postfix_on(&mut self, mut expression: Expression, start: usize) -> Expression {
        loop {
            if self.at(TokenKind::Switch) && self.peek(1).kind == TokenKind::LeftBrace {
                expression = self.parse_switch_expression(expression, start);
                continue;
            }

            if self.at(TokenKind::QuestionDot) {
                let rest_start = self.index;
                self.advance();
                let name = self.member_name();
                let receiver = Expression::from(ConditionalReceiverExpression { span: expression.span() });
                let type_arguments = self.parse_type_arguments();
                let first = Expression::from(self.finish(
                    MemberAccessExpression {
                        target: Some(receiver),
                        name: self.text_of(name),
                        name_span: name.span,
                        type_arguments,
                        span: Span::default(),
                    },
                    rest_start,
                ));
                let access = self.parse_postfix_on(first, rest_start);
                return Expression::from(self.finish(
                    ConditionalAccessExpression { target: Some(expression), access: Some(access), span: Span::default() },
                    start,
                ));
            }

            if self.at(TokenKind::Dot) {
                self.advance();
                let name = self.member_name();
                let type_arguments = self.parse_type_arguments();
                expression = Expression::from(self.finish(
                    MemberAccessExpression {
                        target: Some(expression),
                        name: self.text_of(name),
                        name_span: name.span,
                        type_arguments,
                        span: Span::default(),
                    },
                    start,
                ));
                continue;
            }

            if self.at(TokenKind::LeftBracket) {
                self.advance();
                let mut indices: Vec<Expression> = Vec::new();
                while !self.at(TokenKind::RightBracket) && !self.at_end() {
                    indices.push(self.parse_expression());
                    if !self.match_(TokenKind::Comma) {
                        break;
                    }
                }

                self.expect(TokenKind::RightBracket, "']'");
                expression = Expression::from(self.finish(
                    ElementAccessExpression { target: Some(expression), indices, span: Span::default() },
                    start,
                ));
                continue;
            }

            if self.at(TokenKind::LeftParen) {
                let arguments = self.parse_arguments();
                expression = Expression::from(self.finish(
                    InvocationExpression { target: Some(expression), arguments, ..Default::default() },
                    start,
                ));
                continue;
            }

            if self.at(TokenKind::PlusPlus) || self.at(TokenKind::MinusMinus) {
                let op = self.advance().kind;
                expression = Expression::from(self.finish(
                    PostfixExpression { operator: op, operand: Some(expression), span: Span::default() },
                    start,
                ));
                continue;
            }

            // `value!`: the non-null assertion (not followed by what would start another value)
            if self.at(TokenKind::Bang)
                && !matches!(
                    self.peek(1).kind,
                    TokenKind::Identifier
                        | TokenKind::IntLiteral
                        | TokenKind::DoubleLiteral
                        | TokenKind::FloatLiteral
                        | TokenKind::StringLiteral
                        | TokenKind::CharLiteral
                        | TokenKind::True
                        | TokenKind::False
                        | TokenKind::Null
                        | TokenKind::Bang
                        | TokenKind::Self_
                        | TokenKind::New
                        | TokenKind::Equal
                )
            {
                self.advance();
                expression = Expression::from(self.finish(
                    PostfixExpression { operator: TokenKind::Bang, operand: Some(expression), span: Span::default() },
                    start,
                ));
                continue;
            }

            return expression;
        }
    }

    fn parse_arguments(&mut self) -> Vec<Rc<ArgumentSyntax>> {
        self.expect(TokenKind::LeftParen, "'('");
        let mut arguments: Vec<Rc<ArgumentSyntax>> = Vec::new();

        while !self.at(TokenKind::RightParen) && !self.at_end() {
            let start = self.index;
            let mut argument = ArgumentSyntax::default();

            // `f(...items)`: its items, each an argument
            if self.match_(TokenKind::Ellipsis) {
                argument.is_spread = true;
            } else if self.match_(TokenKind::Ref) {
                argument.mode = ParameterMode::Ref;
            } else if self.match_(TokenKind::Out) {
                argument.mode = ParameterMode::Out;
            } else if self.match_(TokenKind::In) {
                argument.mode = ParameterMode::In;
            }

            if self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Colon {
                let name = self.advance();
                argument.name = self.text_of(name);
                argument.name_span = name.span;
                self.advance();
            }

            argument.value = Some(self.parse_expression());
            arguments.push(Rc::new(self.finish(argument, start)));

            if !self.match_(TokenKind::Comma) || self.stuck(start) {
                break;
            }
        }

        self.expect(TokenKind::RightParen, "')'");
        arguments
    }

    fn parse_primary(&mut self) -> Expression {
        let start = self.index;

        match self.kind() {
            TokenKind::IntLiteral
            | TokenKind::FloatLiteral
            | TokenKind::DoubleLiteral
            | TokenKind::StringLiteral
            | TokenKind::CharLiteral
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Null => {
                let token = self.advance();
                let text = self.text_of(token);
                Expression::from(self.finish(LiteralExpression { literal: token.kind, text, span: Span::default() }, start))
            }

            TokenKind::InterpolatedString => self.parse_interpolated(start),

            TokenKind::Self_ => {
                self.advance();
                Expression::from(self.finish(SelfExpression { span: Span::default() }, start))
            }

            TokenKind::Super => {
                self.advance();
                Expression::from(self.finish(SuperExpression { span: Span::default() }, start))
            }

            TokenKind::New => self.parse_new(start),

            TokenKind::Typeof => {
                self.advance();
                self.expect(TokenKind::LeftParen, "'('");
                let r#type = self.parse_type();
                self.expect(TokenKind::RightParen, "')'");
                Expression::from(self.finish(TypeofExpression { r#type: Some(r#type), span: Span::default() }, start))
            }

            TokenKind::LeftParen => {
                self.advance();
                let inner = self.parse_expression();
                self.expect(TokenKind::RightParen, "')'");
                Expression::from(self.finish(ParenthesizedExpression { inner: Some(inner), span: Span::default() }, start))
            }

            TokenKind::LeftBrace => self.parse_object_literal(start),

            TokenKind::LeftBracket => self.parse_array_literal(start),

            TokenKind::Less => self.parse_element(),

            TokenKind::Identifier => {
                let name = self.advance();
                let type_arguments = self.parse_type_arguments();
                Expression::from(self.finish(NameExpression { name: self.text_of(name), type_arguments, span: Span::default() }, start))
            }

            _ => {
                if Self::is_predefined_type(self.kind()) {
                    // A built-in type's name where a value is expected: `int.Parse(...)`.
                    let keyword = self.advance();
                    return Expression::from(self.finish(NameExpression { name: self.text_of(keyword), ..Default::default() }, start));
                }

                self.error(&format!("expected an expression, found {}", Tokens::name_of(self.kind())));
                Expression::from(self.finish(
                    LiteralExpression { literal: TokenKind::Null, text: "null".to_string(), span: Span::default() },
                    start,
                ))
            }
        }
    }

    fn parse_new(&mut self, start: usize) -> Expression {
        self.advance();

        // `new int[8]` puts a length where the type parser expects an empty bracket pair, so the
        // element type is read without its array suffix and the bracket handled here.
        let mut r#type = self.parse_type_without_array_suffix();

        if self.at(TokenKind::LeftBracket) && self.peek(1).kind != TokenKind::RightBracket {
            self.advance();
            let length = self.parse_expression();
            self.expect(TokenKind::RightBracket, "']'");

            // `new int[5][]` makes five int ARRAYS. Only the first bracket pair carries a length —
            // a jagged array's rows are made one at a time, which is the whole difference between it
            // and a rectangular one — so every pair after it deepens the element type.
            while self.at(TokenKind::LeftBracket) && self.peek(1).kind == TokenKind::RightBracket {
                self.advance();
                self.advance();
                r#type = TypeSyntax::from(ArrayTypeSyntax { element: Some(r#type), rank: 1, span: Span::default() });
            }

            return Expression::from(self.finish(
                ArrayCreationExpression { element_type: Some(r#type), length: Some(length), ..Default::default() },
                start,
            ));
        }

        if self.at(TokenKind::LeftBracket) {
            self.advance();
            self.expect(TokenKind::RightBracket, "']'");
            let mut listed = ArrayCreationExpression { element_type: Some(r#type), ..Default::default() };

            if self.match_(TokenKind::LeftBrace) {
                let mut elements: Vec<Expression> = Vec::new();
                while !self.at(TokenKind::RightBrace) && !self.at_end() {
                    elements.push(self.parse_expression());
                    if !self.match_(TokenKind::Comma) {
                        break;
                    }
                }

                self.expect(TokenKind::RightBrace, "'}'");
                listed.elements = elements;
                listed.has_elements = true;
            }

            return Expression::from(self.finish(listed, start));
        }

        // `new int[8]` and `new int[] { … }` both parse the brackets as part of the type, so the
        // array case is recognised by what the type came back as rather than by lookahead.
        let arguments = if self.at(TokenKind::LeftParen) { self.parse_arguments() } else { Vec::new() };
        let mut creation = ObjectCreationExpression { r#type: Some(r#type), arguments, ..Default::default() };

        if self.at(TokenKind::LeftBrace) {
            creation.initializers = self.parse_object_initializer();
        }

        Expression::from(self.finish(creation, start))
    }

    // `{ Name = "rex", [key] = value, 1, { "a", 2 } }`: each an assignment to the new object or an
    // `Add` on it
    fn parse_object_initializer(&mut self) -> Vec<Expression> {
        self.expect(TokenKind::LeftBrace, "'{'");
        let mut actions: Vec<Expression> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let start = self.index;
            let made = Expression::from(ConditionalReceiverExpression { span: self.current().span });
            if self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Equal {
                let name = self.advance();
                self.advance();
                let target = Expression::from(MemberAccessExpression {
                    target: Some(made),
                    name: self.text_of(name),
                    name_span: name.span,
                    span: name.span,
                    ..Default::default()
                });
                let value = self.parse_expression();
                actions.push(Expression::from(self.finish(
                    AssignmentExpression {
                        operator: TokenKind::Equal,
                        target: Some(target),
                        value: Some(value),
                        ..Default::default()
                    },
                    start,
                )));
            } else if self.at(TokenKind::LeftBracket) {
                self.advance();
                let mut indices = vec![self.parse_expression()];
                while self.match_(TokenKind::Comma) {
                    indices.push(self.parse_expression());
                }

                self.expect(TokenKind::RightBracket, "']'");
                self.expect(TokenKind::Equal, "'='");
                let target = Expression::from(ElementAccessExpression { target: Some(made), indices, span: self.from(start) });
                let value = self.parse_expression();
                actions.push(Expression::from(self.finish(
                    AssignmentExpression {
                        operator: TokenKind::Equal,
                        target: Some(target),
                        value: Some(value),
                        ..Default::default()
                    },
                    start,
                )));
            } else {
                // `{ a, b }` is one Add with two arguments, as a map's entries are written
                let mut values: Vec<Rc<ArgumentSyntax>> = Vec::new();
                if self.at(TokenKind::LeftBrace) {
                    self.advance();
                    while !self.at(TokenKind::RightBrace) && !self.at_end() {
                        let at = self.index;
                        let value = self.parse_expression();
                        values.push(Rc::new(self.finish(ArgumentSyntax { value: Some(value), ..Default::default() }, at)));
                        if !self.match_(TokenKind::Comma) || self.stuck(at) {
                            break;
                        }
                    }

                    self.expect(TokenKind::RightBrace, "'}'");
                } else {
                    let value = self.parse_expression();
                    values.push(Rc::new(self.finish(ArgumentSyntax { value: Some(value), ..Default::default() }, start)));
                }

                let add = Expression::from(MemberAccessExpression {
                    target: Some(made),
                    name: "add".to_string(),
                    name_span: self.from(start),
                    span: self.from(start),
                    ..Default::default()
                });
                actions.push(Expression::from(self.finish(
                    InvocationExpression { target: Some(add), arguments: values, ..Default::default() },
                    start,
                )));
            }

            if !self.match_(TokenKind::Comma) || self.stuck(start) {
                break;
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
        actions
    }

    // `value switch { pattern => result, ... }`. A pattern is a constant (`1`, `"a"`, `Color.Red`,
    // `null`), a comparison (`< 0`, `>= 10`), `_`, several joined with `or`, and an optional
    // `when condition`; each becomes a test on the value
    fn parse_switch_expression(&mut self, value: Expression, start: usize) -> Expression {
        self.advance();
        self.expect(TokenKind::LeftBrace, "'{'");
        let mut arms: Vec<Rc<SwitchArm>> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let arm_start = self.index;
            let mut condition = self.parse_pattern();
            if self.at(TokenKind::Identifier) && self.text_of(self.current()) == "when" {
                self.advance();

                // `_ when boss => "boss"`: the guard is a value, and `boss => ...` after it the arm's arrow, not a function
                let arrows_before = self.no_arrows;
                self.no_arrows = true;
                let guard = self.parse_coalesce();
                self.no_arrows = arrows_before;
                condition = Some(match condition {
                    None => guard,
                    Some(condition) => Expression::from(BinaryExpression {
                        operator: TokenKind::AmpersandAmpersand,
                        left: Some(condition),
                        right: Some(guard),
                        span: self.from(arm_start),
                    }),
                });
            }

            self.expect(TokenKind::EqualGreater, "'=>'");
            let result = self.parse_expression();
            arms.push(Rc::new(self.finish(SwitchArm { condition, result: Some(result), span: Span::default() }, arm_start)));
            if !self.match_(TokenKind::Comma) || self.stuck(arm_start) {
                break;
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
        Expression::from(self.finish(SwitchExpression { value: Some(value), arms, span: Span::default() }, start))
    }

    // A pattern as a test on the matched value, null for one that matches anything (`_`): patterns joined by `or`, those
    // by `and` (`> 90 and < 100`), each maybe `not` (`not null`)
    pub(super) fn parse_pattern(&mut self) -> Option<Expression> {
        let start = self.index;
        let mut either = self.parse_pattern_both();
        while self.at(TokenKind::Identifier) && self.text_of(self.current()) == "or" {
            self.advance();
            let other = self.parse_pattern_both();
            either = match (either, other) {
                (Some(either), Some(other)) => Some(Expression::from(BinaryExpression {
                    operator: TokenKind::PipePipe,
                    left: Some(either),
                    right: Some(other),
                    span: self.from(start),
                })),
                _ => None,
            };
        }

        either
    }

    fn parse_pattern_both(&mut self) -> Option<Expression> {
        let start = self.index;
        let mut both = self.parse_pattern_test();
        while self.at(TokenKind::Identifier) && self.text_of(self.current()) == "and" {
            self.advance();
            let other = self.parse_pattern_test();
            both = match (both, other) {
                (None, other) => other,
                (both, None) => both,
                (Some(both), Some(other)) => Some(Expression::from(BinaryExpression {
                    operator: TokenKind::AmpersandAmpersand,
                    left: Some(both),
                    right: Some(other),
                    span: self.from(start),
                })),
            };
        }

        both
    }

    // One pattern as a test on the matched value; null for `_`
    fn parse_pattern_test(&mut self) -> Option<Expression> {
        let start = self.index;
        if self.at(TokenKind::Identifier) && self.text_of(self.current()) == "_" {
            self.advance();
            return None;
        }

        // `not pattern`: the value is not that (`not null`, `not string`); `not _` matches nothing
        if self.at(TokenKind::Identifier)
            && self.text_of(self.current()) == "not"
            && !matches!(self.peek(1).kind, TokenKind::EqualGreater | TokenKind::Colon)
        {
            self.advance();
            let inner = match self.parse_pattern_test() {
                Some(inner) => inner,
                None => Expression::from(LiteralExpression { literal: TokenKind::True, text: "true".to_string(), span: self.from(start) }),
            };
            return Some(Expression::from(self.finish(
                UnaryExpression { operator: TokenKind::Bang, operand: Some(inner), span: Span::default() },
                start,
            )));
        }

        // A built-in type alone (`int =>`, `string or double =>`): the value tested as one
        if Self::is_predefined_type(self.kind())
            && (matches!(self.peek(1).kind, TokenKind::EqualGreater | TokenKind::Colon | TokenKind::RightParen)
                || self.peek(1).kind == TokenKind::Identifier && matches!(self.text_of(self.peek(1)).as_str(), "when" | "or" | "and"))
        {
            let alone = self.parse_type();
            let receiver = Expression::from(ConditionalReceiverExpression { span: self.from(start) });
            return Some(Expression::from(self.finish(
                TypeTestExpression {
                    operand: Some(receiver),
                    r#type: Some(alone),
                    designation: None,
                    designation_span: Span::default(),
                    span: Span::default(),
                },
                start,
            )));
        }

        // A type and a name (`int n => ...`, `Dog d when d.big => ...`): the value tested as that type, named as one
        if (Self::is_predefined_type(self.kind()) || self.at(TokenKind::Identifier)) && self.type_pattern_ahead() {
            let r#type = self.parse_type();
            let name = self.advance();
            let receiver = Expression::from(ConditionalReceiverExpression { span: self.from(start) });
            return Some(Expression::from(self.finish(
                TypeTestExpression {
                    operand: Some(receiver),
                    r#type: Some(r#type),
                    designation: Some(self.text_of(name)),
                    designation_span: name.span,
                    span: Span::default(),
                },
                start,
            )));
        }

        let mut op = TokenKind::EqualEqual;
        if self.at(TokenKind::Less) || self.at(TokenKind::LessEqual) || self.at(TokenKind::Greater) || self.at(TokenKind::GreaterEqual) {
            op = self.advance().kind;
        } else if self.at(TokenKind::Bang) && self.peek(1).kind == TokenKind::Equal {
            self.advance();
            self.advance();
            op = TokenKind::BangEqual;
        }

        let arrows = self.no_arrows;
        self.no_arrows = true;
        let constant = self.parse_shift();
        self.no_arrows = arrows;
        let receiver = Expression::from(ConditionalReceiverExpression { span: self.from(start) });
        Some(Expression::from(self.finish(
            BinaryExpression { operator: op, left: Some(receiver), right: Some(constant), span: Span::default() },
            start,
        )))
    }

    // A type then a name then what follows an arm's pattern (`=>`, `when`, `or`): `string s =>`, not a constant
    fn type_pattern_ahead(&mut self) -> bool {
        let mark = self.index;
        let errors_before = self.diagnostics.count();
        let mut type_pattern = false;
        if self.starts_type() {
            self.parse_type();
            type_pattern = self.at(TokenKind::Identifier)
                && !matches!(self.text_of(self.current()).as_str(), "when" | "or" | "and")
                && (matches!(self.peek(1).kind, TokenKind::EqualGreater | TokenKind::Colon)
                    || self.peek(1).kind == TokenKind::Identifier && matches!(self.text_of(self.peek(1)).as_str(), "when" | "or" | "and"));
        }

        self.index = mark;
        self.diagnostics.truncate_to(errors_before);
        type_pattern
    }

    // A member's name after a dot: any word, a keyword too
    pub(super) fn member_name(&mut self) -> Token {
        if Tokens::is_keyword(self.kind()) {
            self.advance()
        } else {
            self.expect(TokenKind::Identifier, "a member name")
        }
    }

    fn parse_object_literal(&mut self, start: usize) -> Expression {
        self.advance();
        let mut members: Vec<Rc<ObjectMemberSyntax>> = Vec::new();

        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let member_start = self.index;

            // `...other`: its fields spread in
            if self.at(TokenKind::Ellipsis) {
                let dots = self.advance();
                let value = self.parse_expression();
                members.push(Rc::new(self.finish(
                    ObjectMemberSyntax { spread: true, key_span: dots.span, value: Some(value), ..Default::default() },
                    member_start,
                )));
                if !self.match_(TokenKind::Comma) {
                    break;
                }

                continue;
            }

            // `[key]: value`: a key worked out when it runs
            if self.at(TokenKind::LeftBracket) {
                let open = self.advance();
                let computed = self.parse_expression();
                self.expect(TokenKind::RightBracket, "']'");
                self.expect(TokenKind::Colon, "':'");
                let value = self.parse_expression();
                members.push(Rc::new(self.finish(
                    ObjectMemberSyntax {
                        computed_key: Some(computed),
                        key_span: open.span,
                        value: Some(value),
                        ..Default::default()
                    },
                    member_start,
                )));
                if !self.match_(TokenKind::Comma) {
                    break;
                }

                continue;
            }

            // `async load() { ... }`
            let is_async = self.at(TokenKind::Async) && self.peek(2).kind == TokenKind::LeftParen && self.match_(TokenKind::Async);
            let key = self.advance();

            let mut member = ObjectMemberSyntax {
                key: if key.kind == TokenKind::StringLiteral { Self::unquote(&self.text_of(key)) } else { self.text_of(key) },
                key_span: key.span,
                ..Default::default()
            };

            // `{ greet(name: string): string { ... } }`: a method, a function held by its key
            if self.at(TokenKind::LeftParen) {
                let parameters = self.parse_function_parameters();
                let returns = if self.match_(TokenKind::Colon) { Some(self.parse_type()) } else { None };
                let body = self.parse_block();
                member.value = Some(Expression::from(self.finish(
                    AnonymousMethodExpression {
                        parameters,
                        body: Some(body),
                        is_async,
                        return_type: returns,
                        ..Default::default()
                    },
                    member_start,
                )));
            }
            // `{ title, price }`: a name for itself, as `{ title: title, price: price }`
            else if key.kind == TokenKind::Identifier && (self.at(TokenKind::Comma) || self.at(TokenKind::RightBrace)) {
                member.value = Some(Expression::from(self.finish(
                    NameExpression { name: member.key.clone(), ..Default::default() },
                    member_start,
                )));
            } else {
                self.expect(TokenKind::Colon, "':'");
                member.value = Some(self.parse_expression());
            }

            members.push(Rc::new(self.finish(member, member_start)));

            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
        Expression::from(self.finish(ObjectLiteralExpression { members, span: Span::default() }, start))
    }

    fn parse_array_literal(&mut self, start: usize) -> Expression {
        self.advance();
        let mut elements: Vec<Expression> = Vec::new();
        let mut spreads: Vec<bool> = Vec::new();

        while !self.at(TokenKind::RightBracket) && !self.at_end() {
            spreads.push(self.match_(TokenKind::Ellipsis));
            elements.push(self.parse_expression());

            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        self.expect(TokenKind::RightBracket, "']'");
        let spreads = if spreads.contains(&true) { spreads } else { Vec::new() };
        Expression::from(self.finish(ArrayLiteralExpression { elements, spreads, ..Default::default() }, start))
    }

    /// `$"hp {hp} of {max}"`: the pieces joined, as `"hp " + hp + " of " + max` would
    /// be, each hole an expression of its own.
    ///
    /// The text is walked by byte offsets (the spans' unit); every character it looks for is ASCII, and the
    /// bytes between are copied as they are.
    fn parse_interpolated(&mut self, start: usize) -> Expression {
        let token = self.advance();
        let file = self.file.clone();
        let source = file.text().clone();
        let text: &[u8] = source.as_bytes();
        let end = (token.span.end - 1) as usize;
        let mut joined: Option<Expression> = None;
        let mut piece: Vec<u8> = Vec::new();
        let first = token.span.start as usize;
        let verbatim = text[first] == b'@' || text[first + 1] == b'@';
        let mut at = first + if verbatim { 3 } else { 2 };

        fn join(joined: &mut Option<Expression>, part: Expression, span: Span) {
            *joined = Some(match joined.take() {
                None => part,
                Some(left) => Expression::from(BinaryExpression {
                    operator: TokenKind::Plus,
                    left: Some(left),
                    right: Some(part),
                    span,
                }),
            });
        }

        fn flush(joined: &mut Option<Expression>, piece: &mut Vec<u8>, always: bool, span: Span) {
            if !piece.is_empty() || always {
                let literal = format!("\"{}\"", String::from_utf8_lossy(piece));
                join(joined, Expression::from(LiteralExpression { literal: TokenKind::StringLiteral, text: literal, span }), span);
                piece.clear();
            }
        }

        while at < end {
            let c = text[at];
            if verbatim && matches!(c, b'\\' | b'"' | b'\n' | b'\r') {
                // `$@"..."`'s text as written: each piece is a plain literal, so what it holds is escaped for one
                piece.extend_from_slice(match c {
                    b'\\' => b"\\\\",
                    b'"' => b"\\\"",
                    b'\n' => b"\\n",
                    _ => b"\\r",
                });
                at += if c == b'"' { 2 } else { 1 };
                continue;
            }

            if c == b'\\' && at + 1 < end {
                piece.push(c);
                piece.push(text[at + 1]);
                at += 2;
                continue;
            }

            if (c == b'{' || c == b'}') && at + 1 < end && text[at + 1] == c {
                piece.push(c);
                at += 2;
                continue;
            }

            if c != b'{' {
                piece.push(c);
                at += 1;
                continue;
            }

            // The hole: from after its '{' to its matching '}'. The text before it goes first, and
            // the very first piece is always text, so `+` joins text rather than adding numbers.
            let always = joined.is_none();
            flush(&mut joined, &mut piece, always, token.span);
            let hole_start = at + 1;
            let hole_end = Self::hole_end(text, hole_start, end);

            // `{value,width:format}`: both after the expression, outside its brackets
            let value_end = Self::hole_split(text, hole_start, hole_end);
            let mut width: Option<String> = None;
            let mut format: Option<String> = None;
            if value_end < hole_end {
                let colon: Option<usize> = if text[value_end] == b':' {
                    Some(value_end)
                } else {
                    text[value_end..hole_end].iter().position(|&b| b == b':').map(|p| value_end + p)
                };
                if text[value_end] == b',' {
                    let until = colon.unwrap_or(hole_end);
                    width = Some(String::from_utf8_lossy(&text[value_end + 1..until]).trim().to_string());
                }

                if let Some(colon) = colon {
                    format = Some(String::from_utf8_lossy(&text[colon + 1..hole_end]).to_string());
                }
            }

            let tokens: Vec<Token> = Lexer::with_range(&file, &mut *self.diagnostics, hole_start as i32, value_end as i32).tokenize();
            let hole: Option<Expression> = {
                let mut parser = Parser::new(&file, tokens, &mut *self.diagnostics);
                if parser.at_end() {
                    parser.diagnostics.error(
                        DiagId::UnexpectedToken,
                        Span::new(at as i32, hole_end as i32 + 1),
                        "an empty '{}' in an interpolated string",
                        Some(&file),
                    );
                    None
                } else {
                    let hole = parser.parse_expression();
                    if !parser.at_end() {
                        let message = format!("expected '}}' to close the hole, found {}", Tokens::name_of(parser.kind()));
                        parser.error(&message);
                    }

                    Some(hole)
                }
            };

            if let Some(hole) = hole {
                let shaped = self.shaped(hole, width, format, Span::new(hole_start as i32, hole_end as i32));
                join(&mut joined, shaped, token.span);
            }

            at = hole_end + 1;
        }

        let always = joined.is_none();
        flush(&mut joined, &mut piece, always, token.span);
        Expression::from(self.finish(ParenthesizedExpression { inner: joined, span: token.span }, start))
    }

    // A hole's value, given its width and format: `System.Format.Of(value, "0.00")`, then
    // `System.Format.Aligned(text, 8)`
    fn shaped(&mut self, value: Expression, width: Option<String>, format: Option<String>, span: Span) -> Expression {
        let format_call = |member: &str, first: Expression, second: Expression| -> Expression {
            Expression::from(InvocationExpression {
                target: Some(Expression::from(MemberAccessExpression {
                    target: Some(Expression::from(MemberAccessExpression {
                        target: Some(Expression::from(NameExpression { name: "System".to_string(), span, ..Default::default() })),
                        name: "Format".to_string(),
                        name_span: span,
                        span,
                        ..Default::default()
                    })),
                    name: member.to_string(),
                    name_span: span,
                    span,
                    ..Default::default()
                })),
                arguments: vec![
                    Rc::new(ArgumentSyntax { value: Some(first), span, ..Default::default() }),
                    Rc::new(ArgumentSyntax { value: Some(second), span, ..Default::default() }),
                ],
                span,
                ..Default::default()
            })
        };

        let value_span = value.span();
        let mut shaped = Expression::from(ParenthesizedExpression { inner: Some(value), span: value_span });
        if let Some(format) = &format {
            let quoted = format!("\"{}\"", format.replace('\\', "\\\\").replace('"', "\\\""));
            shaped = format_call("of", shaped, Expression::from(LiteralExpression { literal: TokenKind::StringLiteral, text: quoted, span }));
        }

        if let Some(width) = &width {
            let negative = width.starts_with('-');
            let digits: String = if negative { width[1..].trim().to_string() } else { width.clone() };
            if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                self.diagnostics.error(DiagId::UnexpectedToken, span, format!("a hole's width is a whole number, not '{}'", width), Some(&self.file));
                return shaped;
            }

            let mut amount = Expression::from(LiteralExpression { literal: TokenKind::IntLiteral, text: digits, span });
            if negative {
                amount = Expression::from(UnaryExpression { operator: TokenKind::Minus, operand: Some(amount), span });
            }

            let text = if format.is_none() {
                Expression::from(BinaryExpression {
                    operator: TokenKind::Plus,
                    left: Some(Expression::from(LiteralExpression {
                        literal: TokenKind::StringLiteral,
                        text: "\"\"".to_string(),
                        span,
                    })),
                    right: Some(shaped),
                    span,
                })
            } else {
                shaped
            };
            shaped = format_call("aligned", text, amount);
        }

        shaped
    }

    // Where a hole's value ends: at its first ',' or ':' outside brackets and strings, else at its end
    fn hole_split(text: &[u8], mut at: usize, end: usize) -> usize {
        let mut depth: i32 = 0;
        while at < end {
            let c = text[at];
            if c == b'"' || c == b'\'' {
                at += 1;
                while at < end && text[at] != c {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }

                at += 1;
                continue;
            }

            if c == b'(' || c == b'[' || c == b'{' {
                depth += 1;
            } else if c == b')' || c == b']' || c == b'}' {
                depth = std::cmp::max(0, depth - 1);
            } else if depth == 0 && (c == b',' || (c == b':' && (at + 1 >= end || text[at + 1] != b':'))) {
                return at;
            }

            at += 1;
        }

        end
    }

    // Where a hole that starts here ends: its matching '}', past strings inside it
    fn hole_end(text: &[u8], mut at: usize, end: usize) -> usize {
        let mut depth = 1;
        while at < end {
            let c = text[at];
            if c == b'"' || c == b'\'' {
                at += 1;
                while at < end && text[at] != c {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }

                at += 1;
                continue;
            }

            if c == b'{' {
                depth += 1;
            } else if c == b'}' && {
                depth -= 1;
                depth == 0
            } {
                return at;
            }

            at += 1;
        }

        end
    }

    pub(super) fn unquote(text: &str) -> String {
        if text.starts_with('@') {
            return crate::semantics::literals::Literals::text(text);
        }

        // C#'s `text[1..^1]` (the quotes are one byte each)
        if text.len() >= 2 {
            text[1..text.len() - 1].to_string()
        } else {
            text.to_string()
        }
    }
}
