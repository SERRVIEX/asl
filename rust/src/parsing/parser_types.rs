use super::parser::Parser;
use crate::diagnostics::DiagId;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::source::Span;
use crate::syntax::node::*;

/// Types as they are written.
impl<'a> Parser<'a> {
    pub(super) fn is_predefined_type(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Any
                | TokenKind::ObjectKeyword
                | TokenKind::Void
                | TokenKind::Bool
                | TokenKind::Char
                | TokenKind::Byte
                | TokenKind::Int
                | TokenKind::Long
                | TokenKind::Float
                | TokenKind::Double
                | TokenKind::String
        )
    }

    // A function type (`() => int`) starts one too, as a type argument: `List<() => int>`
    pub(super) fn starts_type(&self) -> bool {
        self.at(TokenKind::Identifier)
            || Self::is_predefined_type(self.kind())
            || self.function_type_ahead()
            || self.parenthesized_type_ahead()
    }

    // `((x: int) => int)[]`: a type in parentheses, which is what lets a function type take an array suffix
    fn parenthesized_type_ahead(&self) -> bool {
        self.at(TokenKind::LeftParen) && !self.type_in_expression
    }

    /// Reads a type, including its array and nullable suffixes.
    ///
    /// The suffixes bind left to right, so `int[]?` is a nullable array and `int?[]` is an
    /// array of nullables. Reading them in a loop is what keeps that true for any depth without a
    /// rule per combination.
    ///
    /// `A | B` is a union, except right after `is` or `as`, where a bar is the operator.
    pub(super) fn parse_type(&mut self) -> TypeSyntax {
        let start = self.index;
        let first = self.parse_intersection();
        if self.type_in_expression || !self.at(TokenKind::Pipe) {
            return first;
        }

        let mut members = vec![first];
        while self.match_(TokenKind::Pipe) {
            members.push(self.parse_intersection());
        }

        TypeSyntax::from(self.finish(UnionTypeSyntax { members, ..Default::default() }, start))
    }

    // `A & B`: binds tighter than `|`, as TypeScript's (`A & B | C` is `(A & B) | C`)
    fn parse_intersection(&mut self) -> TypeSyntax {
        let start = self.index;
        let first = self.parse_type_core(true);
        if self.type_in_expression || !self.at(TokenKind::Ampersand) {
            return first;
        }

        let mut members = vec![first];
        while self.match_(TokenKind::Ampersand) {
            members.push(self.parse_type_core(true));
        }

        TypeSyntax::from(self.finish(IntersectionTypeSyntax { members, ..Default::default() }, start))
    }

    /// A field's name in an object type: a word (a keyword too), or a string for one no word spells (`"aria-label"`).
    /// (C#'s `out Token token` is the second of the pair.)
    pub(super) fn field_name(&mut self) -> (String, Token) {
        if self.at(TokenKind::StringLiteral) {
            let token = self.advance();
            return (Self::unquote(&self.text_of(token)), token);
        }

        let token = self.member_name();
        (self.text_of(token), token)
    }

    /// Reads a type but leaves any trailing bracket alone.
    ///
    /// For `new`, where the bracket after the element type may hold a length rather than being the
    /// empty pair that makes an array type.
    pub(super) fn parse_type_without_array_suffix(&mut self) -> TypeSyntax {
        self.parse_type_core(false)
    }

    /// `(a: T, b?: U) => R` where a type is wanted: the library's `Func<T, U, R>`, or `Action<T, U>`
    /// when it returns void. The parameters' names say what they are for and nothing more; a parameter written
    /// with no type is an `any`.
    fn parse_inline_function_type(&mut self, start: usize) -> TypeSyntax {
        self.expect(TokenKind::LeftParen, "'('");
        let mut arguments: Vec<TypeSyntax> = Vec::new();
        while !self.at(TokenKind::RightParen) && !self.at_end() {
            let at = self.index;
            let name = self.expect(TokenKind::Identifier, "a parameter's name");
            self.match_(TokenKind::Question);
            let argument = if self.match_(TokenKind::Colon) {
                self.parse_type()
            } else {
                TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: name.span })
            };
            arguments.push(argument);
            if !self.match_(TokenKind::Comma) || self.stuck(at) {
                break;
            }
        }

        self.expect(TokenKind::RightParen, "')'");
        self.expect(TokenKind::EqualGreater, "'=>'");
        let returns = self.parse_type();
        let none = matches!(&returns, TypeSyntax::PredefinedTypeSyntax(p) if p.keyword == TokenKind::Void);
        if !none {
            arguments.push(returns);
        }

        let span = Span::new(self.tokens[start].span.start, self.tokens[std::cmp::max(start, self.index - 1)].span.end);
        let segment = NameSegment::new(if none { "Action" } else { "Func" }.to_string(), span, arguments);
        TypeSyntax::from(self.finish(NamedTypeSyntax { segments: vec![segment], ..Default::default() }, start))
    }

    pub(super) fn parse_type_core(&mut self, allow_array_suffix: bool) -> TypeSyntax {
        let start = self.index;
        let mut r#type: TypeSyntax;

        if Self::is_predefined_type(self.kind()) {
            let keyword = self.advance().kind;
            r#type = TypeSyntax::from(self.finish(PredefinedTypeSyntax { keyword, span: Span::default() }, start));
        } else if self.at(TokenKind::Identifier)
            && self.text_of(self.current()) == "keyof"
            && matches!(self.peek(1).kind, TokenKind::Identifier | TokenKind::LeftBrace)
        {
            // `keyof Card`: its fields' names
            self.advance();
            let inner = self.parse_type_core(false);
            r#type = TypeSyntax::from(self.finish(KeyofTypeSyntax { r#type: Some(inner), span: Span::default() }, start));
        } else if !self.type_in_expression && self.function_type_ahead() {
            // A function type written in place: `(x: int) => int` is a Func<int, int>, `() => void` an Action
            return self.parse_inline_function_type(start);
        } else if self.parenthesized_type_ahead() {
            // A type in parentheses: `((x: int) => int)[]` an array of functions
            self.advance();
            r#type = self.parse_type();
            self.expect(TokenKind::RightParen, "')'");
        } else if matches!(
            self.kind(),
            TokenKind::StringLiteral
                | TokenKind::IntLiteral
                | TokenKind::DoubleLiteral
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Null
        ) {
            // A literal as a type: "row", 12, true, null
            let literal = self.advance();
            let text = self.text_of(literal);
            r#type = TypeSyntax::from(self.finish(LiteralTypeSyntax { literal: literal.kind, text, span: Span::default() }, start));
        } else if self.at(TokenKind::LeftBracket) {
            // A tuple: [int, string]
            self.advance();
            let mut items: Vec<TypeSyntax> = Vec::new();
            while !self.at(TokenKind::RightBracket) && !self.at_end() {
                items.push(self.parse_type());
                if !self.match_(TokenKind::Comma) {
                    break;
                }
            }

            self.expect(TokenKind::RightBracket, "']'");
            r#type = TypeSyntax::from(self.finish(TupleTypeSyntax { items, ..Default::default() }, start));
        } else if self.at(TokenKind::LeftBrace) {
            // An object type: { x: int, label?: string }
            self.advance();
            let mut fields: Vec<(String, bool, TypeSyntax)> = Vec::new();
            let mut indexed: Option<NamedTypeSyntax> = None;
            while !self.at(TokenKind::RightBrace) && !self.at_end() {
                // `{ [key: string]: int }`, an index signature: fields named when it runs, each an int, Record<string, int>
                if self.at(TokenKind::LeftBracket)
                    && self.peek(1).kind == TokenKind::Identifier
                    && self.peek(2).kind == TokenKind::Colon
                {
                    let signature = self.index;
                    self.advance();
                    self.advance();
                    self.advance();
                    let key = self.parse_type();
                    self.expect(TokenKind::RightBracket, "']'");
                    self.expect(TokenKind::Colon, "':' and the type of every field");
                    let value = self.parse_type();
                    indexed = Some(NamedTypeSyntax {
                        segments: vec![NameSegment::new("Record".to_string(), self.from(signature), vec![key, value])],
                        ..Default::default()
                    });
                    if !self.match_(TokenKind::Comma) && !self.match_(TokenKind::Semicolon) {
                        break;
                    }

                    continue;
                }

                let (field_name, field) = self.field_name();
                let optional = self.match_(TokenKind::Question);
                let field_type = if self.match_(TokenKind::Colon) {
                    self.parse_type()
                } else {
                    TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: field.span })
                };
                fields.push((field_name, optional, field_type));
                if !self.match_(TokenKind::Comma) && !self.match_(TokenKind::Semicolon) {
                    break;
                }
            }

            self.expect(TokenKind::RightBrace, "'}'");
            if let Some(indexed) = &indexed {
                if !fields.is_empty() {
                    let span = indexed.segments[0].name_span;
                    self.error_at(
                        DiagId::UnexpectedToken,
                        span,
                        "an object type with an index signature has no other fields",
                        "make it 'Record<string, T>' alone, or name every field",
                    );
                }
            }

            r#type = match indexed {
                Some(indexed) => TypeSyntax::from(self.finish(indexed, start)),
                None => TypeSyntax::from(self.finish(ObjectTypeSyntax { fields, ..Default::default() }, start)),
            };
        } else {
            let mut segments: Vec<NameSegment> = Vec::new();
            loop {
                let name = self.expect(TokenKind::Identifier, "a type name");
                let arguments = self.parse_type_arguments();
                segments.push(NameSegment::new(self.text_of(name), name.span, arguments));
                if !self.match_(TokenKind::Dot) {
                    break;
                }
            }

            r#type = TypeSyntax::from(self.finish(NamedTypeSyntax { segments, ..Default::default() }, start));
        }

        loop {
            if self.at(TokenKind::LeftBracket) && allow_array_suffix {
                self.advance();
                let mut rank = 1;
                while self.match_(TokenKind::Comma) {
                    rank += 1;
                }

                self.expect(TokenKind::RightBracket, "']'");
                r#type = TypeSyntax::from(self.finish(
                    ArrayTypeSyntax { element: Some(r#type), rank, span: Span::default() },
                    start,
                ));
                continue;
            }

            // After `is` or `as`, a `?` with an expression after it is the conditional:
            // `x is string ? a : b`
            if self.at(TokenKind::Question) && !(self.type_in_expression && Self::starts_operand(self.peek(1).kind)) {
                self.advance();
                r#type = TypeSyntax::from(self.finish(
                    NullableTypeSyntax { element: Some(r#type), span: Span::default() },
                    start,
                ));
                continue;
            }

            return r#type;
        }
    }

    /// Reads a type argument list, or nothing when the angle bracket turns out to be a comparison.
    ///
    /// The one place the parser must speculate. `a < b` and `List<int>` begin
    /// identically and stay identical for as long as the argument list is valid, so the only way to
    /// decide is to try reading one and rewind if it does not close. Bounded and rare, which is why
    /// backtracking is affordable here and nowhere else.
    pub(super) fn parse_type_arguments(&mut self) -> Vec<TypeSyntax> {
        if !self.at(TokenKind::Less) {
            return Vec::new();
        }

        let mark = self.index;
        self.advance();

        let mut arguments: Vec<TypeSyntax> = Vec::new();
        let errors_before = self.diagnostics.count();

        while !self.at(TokenKind::Greater) && !self.at_end() {
            // A literal or an object type is a type argument too: `Omit<ViewProps, "style" | "children">`, `Partial<{ a: int }>`
            if !self.starts_type() && !self.at(TokenKind::StringLiteral) && !self.at(TokenKind::LeftBrace) {
                self.index = mark;
                return Vec::new();
            }

            arguments.push(self.parse_type());

            if !self.match_(TokenKind::Comma) {
                break;
            }
        }

        if !self.at(TokenKind::Greater) || arguments.is_empty() || self.diagnostics.count() != errors_before {
            // It did not close, or reading it reported something. Either way this was not a type
            // argument list, so put the tokens back and let the expression parser see the operator.
            self.index = mark;
            self.diagnostics.truncate_to(errors_before);
            return Vec::new();
        }

        self.advance();
        arguments
    }
}
