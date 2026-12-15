use std::rc::Rc;

use super::parser::Parser;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use crate::source::Span;
use crate::syntax::expressions::*;
use crate::syntax::node::*;
use crate::syntax::statements::*;

/// Element expressions.
///
/// `<View width={200}>hello {name}</View>` becomes a call: the element's name is
/// what is invoked, its attributes are arguments marked as attributes, and its children are one more
/// named argument holding an array of them. Nothing downstream needs a concept of an element — the
/// binder resolves a call, the generator emits a call.
///
/// The lexer has already decided where the prose is, so this only has to assemble what it produced.
/// That division is the reason the two can disagree about nothing: there is only one place that
/// knows an element is being read.
impl<'a> Parser<'a> {
    pub(super) fn parse_element(&mut self) -> Expression {
        let start = self.index;
        self.expect(TokenKind::Less, "'<'");

        // `<>…</>` is a fragment: several children with no element around them, for a function that
        // must return one value and has more than one thing to say.
        let fragment = self.at(TokenKind::Greater);
        let mut name_span = self.current().span;
        let name = if fragment { String::new() } else { self.parse_element_name() };
        if !fragment {
            // As C#: `new Span(start, end - start)`, the end written as a length
            name_span = Span::new(name_span.start, self.tokens[self.index - 1].span.end - name_span.start);
        }

        let mut arguments: Vec<Rc<ArgumentSyntax>> = Vec::new();
        while !self.at(TokenKind::Greater) && !self.at(TokenKind::Slash) && !self.at_end() {
            let attribute_start = self.index;

            // `{...rest}`: every field of a value given as a prop, in its place among the attributes (a later one wins)
            if self.at(TokenKind::LeftBrace) && self.peek(1).kind == TokenKind::Ellipsis {
                self.advance();
                let dots = self.advance();
                let value = self.parse_expression();
                let spread = ArgumentSyntax {
                    placement: ArgumentPlacement::Attribute,
                    is_spread: true,
                    name_span: dots.span,
                    value: Some(value),
                    ..Default::default()
                };
                self.expect(TokenKind::RightBrace, "'}'");
                arguments.push(Rc::new(self.finish(spread, attribute_start)));
                continue;
            }

            let mut attribute_name = self.expect_attribute_name();

            if self.stuck(attribute_start) {
                break;
            }

            // `border.width={2}` names a member of a labelled group. The group is the part before
            // the dot, which is what lets two groups both have a `width` and stay unambiguous.
            let mut label = String::new();
            if self.match_(TokenKind::Dot) {
                label = self.text_of(attribute_name);
                attribute_name = self.expect_attribute_name();
            }

            let mut argument = ArgumentSyntax {
                // An attribute, labelled or not. The label narrows which group it means; saying
                // "group" here would fix it to the FIRST one, so `border.width` and `shadow.width`
                // would both land there and read as one name given twice.
                placement: ArgumentPlacement::Attribute,
                name: self.text_of(attribute_name),
                label,
                name_span: attribute_name.span,
                ..Default::default()
            };

            if self.match_(TokenKind::Equal) {
                if self.match_(TokenKind::LeftBrace) {
                    argument.value = Some(self.parse_expression());
                    self.expect(TokenKind::RightBrace, "'}'");
                } else {
                    let literal = self.advance();
                    argument.value = Some(Expression::from(LiteralExpression {
                        literal: literal.kind,
                        text: self.text_of(literal),
                        span: literal.span,
                    }));
                }
            } else {
                // A bare attribute is true, so `<input disabled>` says what it looks like it says.
                argument.value = Some(Expression::from(LiteralExpression {
                    literal: TokenKind::True,
                    text: "true".to_string(),
                    span: attribute_name.span,
                }));
            }

            arguments.push(Rc::new(self.finish(argument, attribute_start)));
        }

        if self.match_(TokenKind::Slash) {
            self.expect(TokenKind::Greater, "'>'");
            let element = Self::make_element(&name, name_span, arguments);
            return self.finish(element, start);
        }

        self.expect(TokenKind::Greater, "'>'");

        let mut children: Vec<Expression> = Vec::new();

        while !self.at_end() {
            if self.at(TokenKind::Less) && self.peek(1).kind == TokenKind::Slash {
                break;
            }

            if self.at(TokenKind::TagText) {
                let text = self.advance();
                let content = Self::prose(&self.text_of(text));

                // Prose that was only spacing carries nothing; keeping it would put a stray text node
                // between every pair of nested elements.
                if content.is_empty() {
                    continue;
                }

                children.push(Expression::from(LiteralExpression { literal: TokenKind::TagText, text: content, span: text.span }));
                continue;
            }

            if self.match_(TokenKind::LeftBrace) {
                // `{/* … */}` holds only a comment, which the lexer has already dropped. An empty
                // embed contributes no child rather than being an error, because it is how a comment
                // is written between an element's children at all.
                if self.match_(TokenKind::RightBrace) {
                    continue;
                }

                let embedded = self.parse_expression();
                self.expect(TokenKind::RightBrace, "'}'");
                children.push(embedded);
                continue;
            }

            if self.at(TokenKind::Less) {
                children.push(self.parse_element());
                continue;
            }

            self.error(&format!("expected element content, found {}", Tokens::name_of(self.kind())));
            self.advance();
        }

        self.expect(TokenKind::Less, "'<'");
        self.expect(TokenKind::Slash, "'/'");

        if !self.at(TokenKind::Greater) {
            self.parse_element_name();
        }

        let end = self.expect(TokenKind::Greater, "'>'");

        // The children become one more named argument, so a widget declares them like any other
        // parameter — and a widget that takes none simply has nowhere to put them, which is a
        // diagnostic rather than a silently dropped subtree.
        if !children.is_empty() {
            arguments.push(Rc::new(ArgumentSyntax {
                placement: ArgumentPlacement::Attribute,
                name: "children".to_string(),
                value: Some(Expression::from(ArrayLiteralExpression {
                    elements: children,

                    // An embedded expression may itself be a list of elements, and it spreads into
                    // this one rather than nesting — which is what makes `{rows}` beside a literal
                    // child mean what it looks like.
                    splices_arrays: true,
                    span: Span::new(name_span.start, end.span.end - name_span.start),
                    ..Default::default()
                })),
                ..Default::default()
            }));
        }

        let element = Self::make_element(&name, name_span, arguments);
        self.finish(element, start)
    }

    /// Reads an element's name, which may be dotted.
    fn parse_element_name(&mut self) -> String {
        let first = self.expect(TokenKind::Identifier, "an element name");
        let mut parts = vec![self.text_of(first)];
        while self.match_(TokenKind::Dot) {
            let part = self.expect(TokenKind::Identifier, "an element name");
            parts.push(self.text_of(part));
        }

        parts.join(".")
    }

    /// The name of an attribute, which may be a word the language has taken for itself.
    ///
    /// Returns the token holding it.
    ///
    /// `class` and `for` are keywords and they are also the two attributes everybody
    /// writing markup reaches for first. There is no ambiguity where they appear — an attribute name
    /// sits between a tag name and either `=` or the next attribute, and no statement can start
    /// there — so the word is read as a name and the language keeps it everywhere else, and nobody has to
    /// learn another spelling for `class`.
    fn expect_attribute_name(&mut self) -> Token {
        let mut name = if Tokens::is_keyword(self.current().kind) {
            self.advance()
        } else {
            self.expect(TokenKind::Identifier, "an attribute name")
        };

        // `aria-label`, `data-id`: words joined by dashes with nothing between them are one name, as in markup
        while self.at(TokenKind::Minus)
            && self.current().span.start == name.span.end
            && (self.peek(1).kind == TokenKind::Identifier || Tokens::is_keyword(self.peek(1).kind))
            && self.peek(1).span.start == self.current().span.end
        {
            self.advance();
            let part = self.advance();
            name = Token::new(TokenKind::Identifier, name.span.to(part.span), name.starts_line);
        }

        name
    }

    /// What a run of text between tags actually says, with its layout taken back out.
    ///
    /// * `raw` - The text exactly as it was written.
    ///
    /// Returns the text without the indentation that only put it on its own line.
    ///
    /// An element is indented because that is how nested markup is read, not because the author wanted
    /// those spaces in the output — so spacing that crosses a line break is layout: it vanishes where
    /// it meets either end of the run and collapses to one space anywhere between. Spacing that stayed
    /// on one line was typed on purpose and is kept exactly, which is what leaves the space in
    /// `Hello {name}`.
    fn prose(raw: &str) -> String {
        let raw: Vec<char> = raw.chars().collect();
        let mut text = String::with_capacity(raw.len());

        // A run of spacing is held rather than written, because whether it survives depends on what
        // comes after it — and at the end of the text, nothing does.
        let mut held: Option<usize> = None;
        let mut broke = false;

        for at in 0..=raw.len() {
            if at < raw.len() && matches!(raw[at], ' ' | '\t' | '\r' | '\n') {
                if held.is_none() {
                    held = Some(at);
                    broke = false;
                }

                broke |= raw[at] == '\n';
                continue;
            }

            if let Some(from) = held {
                if !broke {
                    text.extend(&raw[from..at]);
                } else if !text.is_empty() && at < raw.len() {
                    text.push(' ');
                }

                held = None;
            }

            if at < raw.len() {
                text.push(raw[at]);
            }
        }

        text
    }

    // What a tag names: `<Slot/>` the name, `<Editor.Panel/>` a member access, resolved the same way
    // `Editor.Panel(…)` would be
    fn element_target(name: &str, name_span: Span) -> Expression {
        let mut target = Expression::from(NameExpression {
            name: if name.is_empty() { "Fragment".to_string() } else { name.to_string() },
            span: name_span,
            ..Default::default()
        });

        if name.contains('.') {
            let parts: Vec<&str> = name.split('.').collect();
            target = Expression::from(NameExpression { name: parts[0].to_string(), span: name_span, ..Default::default() });
            for part in &parts[1..] {
                target = Expression::from(MemberAccessExpression {
                    target: Some(target),
                    name: part.to_string(),
                    name_span,
                    span: name_span,
                    ..Default::default()
                });
            }
        }

        target
    }

    fn make_element(name: &str, name_span: Span, mut arguments: Vec<Rc<ArgumentSyntax>>) -> Expression {
        let target = Self::element_target(name, name_span);
        let last = &name[name.rfind('.').map_or(0, |dot| dot + 1)..];
        if last.is_empty() || !last.chars().next().unwrap().is_uppercase() || last == "Fragment" {
            return Expression::from(InvocationExpression { target: Some(target), arguments, ..Default::default() });
        }

        // A capitalized tag is a component: `<Slot item={x} key="s1" />` is
        // `Components.Use("Slot", "s1", () { return Slot(item: x); })`, the call kept for the reconciler
        // to make as the component's own instance, with hooks of its own. `key` is the reconciler's.
        // The same tag as a plain call, for when the name is one of the host's own components
        // (C# shares the argument objects between the two calls; here the native call has copies.)
        let native = InvocationExpression {
            target: Some(Self::element_target(name, name_span)),
            arguments: arguments.clone(),
            span: name_span,
            ..Default::default()
        };

        let mut key = Expression::from(LiteralExpression { literal: TokenKind::StringLiteral, text: "\"\"".to_string(), span: name_span });
        if let Some(keyed) = arguments.iter().position(|a| a.name == "key" && a.label.is_empty()) {
            let keyed = arguments.remove(keyed);
            key = Expression::from(BinaryExpression {
                operator: TokenKind::Plus,
                left: Some(Expression::from(LiteralExpression {
                    literal: TokenKind::StringLiteral,
                    text: "\"\"".to_string(),
                    span: name_span,
                })),
                right: Some(Expression::from(ParenthesizedExpression { inner: keyed.value.clone(), span: keyed.span })),
                span: keyed.span,
            });
        }

        let call = Expression::from(InvocationExpression { target: Some(target), arguments, span: name_span, ..Default::default() });
        let make = Expression::from(AnonymousMethodExpression {
            parameters: Vec::new(),
            body: Some(Rc::new(BlockStatement {
                statements: vec![Statement::from(ReturnStatement { value: Some(call), span: name_span })],
                span: name_span,
            })),
            span: name_span,
            ..Default::default()
        });
        let mut r#use = Expression::from(NameExpression { name: "React".to_string(), span: name_span, ..Default::default() });
        for part in ["Components", "use"] {
            r#use = Expression::from(MemberAccessExpression {
                target: Some(r#use),
                name: part.to_string(),
                name_span,
                span: name_span,
                ..Default::default()
            });
        }

        Expression::from(InvocationExpression {
            native: Some(Rc::new(native)),
            target: Some(r#use),
            arguments: vec![
                Rc::new(ArgumentSyntax {
                    value: Some(Expression::from(LiteralExpression {
                        literal: TokenKind::StringLiteral,
                        text: format!("\"{}\"", name),
                        span: name_span,
                    })),
                    span: name_span,
                    ..Default::default()
                }),
                Rc::new(ArgumentSyntax { value: Some(key), span: name_span, ..Default::default() }),
                Rc::new(ArgumentSyntax { value: Some(make), span: name_span, ..Default::default() }),
            ],
            span: name_span,
        })
    }
}
