use std::collections::HashSet;
use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use crate::semantics::binder::{bound, note, Binder};
use crate::semantics::binder_overloads::ArgumentList;
use crate::semantics::bound_tree::*;
use crate::semantics::builtins::Builtins;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::expressions::*;
use crate::syntax::node::{Modifier, NameSegment, NamedTypeSyntax, ParameterMode, TypeSyntax};
use crate::syntax::statements::{Statement, ThrowStatement};

/// Operators, conversions and the expressions built out of them.
impl Binder {
    /// What compound assignment each token stands for.
    ///
    /// `>>=` maps to itself because there is no `>>` token to map to — the lexer
    /// never makes one, or it would swallow the close of a nested generic.
    pub(crate) const COMPOUND_OPERATORS: [(TokenKind, TokenKind); 12] = [
        (TokenKind::PlusEqual, TokenKind::Plus),
        (TokenKind::QuestionQuestionEqual, TokenKind::QuestionQuestion),
        (TokenKind::MinusEqual, TokenKind::Minus),
        (TokenKind::StarEqual, TokenKind::Star),
        (TokenKind::SlashEqual, TokenKind::Slash),
        (TokenKind::PercentEqual, TokenKind::Percent),
        (TokenKind::AmpersandEqual, TokenKind::Ampersand),
        (TokenKind::PipeEqual, TokenKind::Pipe),
        (TokenKind::CaretEqual, TokenKind::Caret),
        (TokenKind::LessLessEqual, TokenKind::LessLess),
        (TokenKind::GreaterGreaterEqual, TokenKind::GreaterGreaterEqual),
        (TokenKind::GreaterGreaterGreaterEqual, TokenKind::GreaterGreaterGreater),
    ];

    /// The binary operator a compound one stands for, or the token itself (C#'s `GetValueOrDefault(op, op)`).
    pub(crate) fn compound_operator(op: TokenKind) -> TokenKind {
        Self::COMPOUND_OPERATORS.iter().find(|(compound, _)| *compound == op).map_or(op, |(_, binary)| *binary)
    }

    /// The operator's spelling, for a diagnostic.
    pub(crate) fn operator_text(op: TokenKind) -> String {
        if op == TokenKind::GreaterGreaterEqual {
            ">>".to_string()
        } else {
            Tokens::name_of(op).trim_matches('\'').to_string()
        }
    }

    pub(crate) fn is_comparison(op: TokenKind) -> bool {
        matches!(op, TokenKind::EqualEqual | TokenKind::BangEqual | TokenKind::Less | TokenKind::LessEqual | TokenKind::Greater | TokenKind::GreaterEqual)
    }

    pub(crate) fn is_arithmetic(op: TokenKind) -> bool {
        matches!(op, TokenKind::Plus | TokenKind::Minus | TokenKind::Star | TokenKind::Slash | TokenKind::Percent)
    }

    pub(crate) fn is_bitwise(op: TokenKind) -> bool {
        matches!(
            op,
            TokenKind::Ampersand | TokenKind::Pipe | TokenKind::Caret | TokenKind::LessLess | TokenKind::GreaterGreaterEqual | TokenKind::GreaterGreaterGreater
        )
    }

    /// The type an arithmetic operation produces from two operands.
    ///
    /// Widens to the larger of the two, which is the only rule that surprises nobody — and never
    /// below `int`: `byte + byte` is an `int`, because two bytes overflow one and
    /// every language that returns a byte here has a well-known class of bug for it.
    pub(crate) fn arithmetic_result(&self, left: &ASLType, right: &ASLType) -> ASLType {
        fn rank(r#type: &ASLType) -> i32 {
            match r#type.kind() {
                TypeKind::Byte => 1,
                TypeKind::Char => 2,
                TypeKind::Int => 3,
                TypeKind::Long => 4,
                TypeKind::Float => 5,
                TypeKind::Double => 6,
                _ => 0,
            }
        }

        let left_rank = rank(left);
        let right_rank = rank(right);
        if left_rank == 0 || right_rank == 0 {
            return self.types.error();
        }

        match left_rank.max(right_rank).max(3) {
            3 => self.types.int(),
            4 => self.types.long(),
            5 => self.types.float(),
            _ => self.types.double(),
        }
    }

    pub(crate) fn bind_unary(&mut self, syntax: &UnaryExpression) -> BoundExpression {
        let is_increment = matches!(syntax.operator, TokenKind::PlusPlus | TokenKind::MinusMinus);
        let bound = if is_increment { self.bind_place(syntax.operand.as_ref()) } else { self.bind_expression(syntax.operand.as_ref()) };
        let operand = self.plain(bound);
        if operand.is_error() {
            return operand;
        }

        let unary = bound!(BoundUnary { set_operator: syntax.operator, set_operand: operand.clone(), set_span: syntax.span, set_is_prefix: true });

        if is_increment {
            if !operand.is_variable() {
                self.report(DiagId::NotAssignable, syntax.span, format!("'{}' needs a variable", Self::operator_text(syntax.operator)));
                return self.make_error(syntax.span);
            }

            Self::note_write(&operand);
        }

        let operand_type = operand.r#type();
        match syntax.operator {
            TokenKind::Bang => {
                unary.set_type(self.types.bool());
                if operand_type.kind() == TypeKind::Bool {
                    return self.fold_unary(&unary);
                }

                // `!value` of an `any`: not its truthiness
                if operand_type == self.types.any() {
                    unary.set_operand(self.require_bool(operand, "operand of '!'"));
                    return unary.into();
                }
            }

            TokenKind::Minus | TokenKind::Plus | TokenKind::Tilde | TokenKind::PlusPlus | TokenKind::MinusMinus => {
                if operand_type.is_numeric() {
                    // A unary operation on a byte or char produces an int, for the same reason
                    // addition does: the operand's own range is not the result's. An increment is the
                    // exception — it writes back, so it must stay the variable's type.
                    unary.set_type(if is_increment {
                        operand_type.clone()
                    } else if matches!(operand_type.kind(), TypeKind::Byte | TypeKind::Char) {
                        self.types.int()
                    } else {
                        operand_type.clone()
                    });
                    return self.fold_unary(&unary);
                }

                // `-value` of an `any`: worked out when it runs, as `0 - value` (a number negated, anything else the
                // exception a subtraction of it is)
                if syntax.operator == TokenKind::Minus && operand_type == self.types.any() {
                    let any = self.types.any();
                    let zero: BoundExpression = bound!(BoundLiteral { set_type: self.types.int(), set_int_value: 0, set_span: syntax.span }).into();
                    return bound!(BoundDynamicBinary {
                        set_operator: TokenKind::Minus,
                        set_left: self.convert(zero, &any, syntax.span),
                        set_right: operand,
                        set_type: any,
                        set_span: syntax.span,
                    })
                    .into();
                }
            }

            _ => return self.make_error(syntax.span),
        }

        // `~Perm.Write`: every bit but its, of a flags enum
        if syntax.operator == TokenKind::Tilde {
            if let Some(bits) = Self::flags_backing(&operand_type) {
                unary.set_operand(self.convert_explicit(operand, &bits, syntax.span));
                unary.set_type(bits);
                return self.convert_explicit(unary.into(), &operand_type, syntax.span);
            }
        }

        if let Some(found) = Self::find_operator(Some(&operand_type), syntax.operator, 1) {
            unary.set_type(found.return_type());
            unary.set_method(Some(found));
            return unary.into();
        }

        self.report(DiagId::NoSuchOperator, syntax.span, format!("'{}' does not apply to '{}'", Self::operator_text(syntax.operator), operand_type));
        self.make_error(syntax.span)
    }

    pub(crate) fn bind_postfix(&mut self, syntax: &PostfixExpression) -> BoundExpression {
        let operand = if syntax.operator == TokenKind::Bang { self.bind_expression(syntax.operand.as_ref()) } else { self.bind_place(syntax.operand.as_ref()) };
        if operand.is_error() {
            return operand;
        }

        // `value!`: a nullable's value, a reference as it is, sure not to be null
        if syntax.operator == TokenKind::Bang {
            return match operand.r#type().as_nullable() {
                Some(nullable) => self.convert_explicit(operand, &nullable.element(), syntax.span),
                None => operand,
            };
        }

        if !operand.is_variable() {
            self.report(DiagId::NotAssignable, syntax.span, format!("'{}' needs a variable", Self::operator_text(syntax.operator)));
            return self.make_error(syntax.span);
        }

        let operand_type = operand.r#type();
        if !operand_type.is_numeric() && Self::find_operator(Some(&operand_type), syntax.operator, 1).is_none() {
            self.report(DiagId::NoSuchOperator, syntax.span, format!("'{}' does not apply to '{}'", Self::operator_text(syntax.operator), operand_type));
            return self.make_error(syntax.span);
        }

        Self::note_write(&operand);
        bound!(BoundUnary {
            set_operator: syntax.operator,
            set_operand: operand,
            set_is_prefix: false,
            set_type: operand_type.clone(),
            set_span: syntax.span,

            // A type's own `++` (`operator ++(a: N)`): what the generator calls to make the new value
            set_method: if operand_type.is_numeric() { None } else { Self::find_operator(Some(&operand_type), syntax.operator, 1) },
        })
        .into()
    }

    pub(crate) fn bind_binary(&mut self, syntax: &BinaryExpression) -> BoundExpression {
        // `x != null && x > 2`: the right is bound knowing what the left proved (BinderNarrowing)
        if matches!(syntax.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe) {
            return self.bind_logical(syntax);
        }

        let bound_left = self.bind_expression(syntax.left.as_ref());
        let mut left = self.plain(bound_left);
        let bound_right = self.bind_expression(syntax.right.as_ref());
        let mut right = self.plain(bound_right);
        if left.is_error() || right.is_error() {
            return self.make_error(syntax.span);
        }

        // A pattern that names a class (`Cat => "cat"`, `case Dog:`): the value tested as one
        if matches!(syntax.left, Some(Expression::ConditionalReceiverExpression(_))) && syntax.operator == TokenKind::EqualEqual {
            if let BoundExpression::TypeExpression(named) = &right {
                if named.r#type().as_aggregate().is_some() {
                    return bound!(BoundTypeTest { set_operand: left, set_target_type: named.r#type(), set_type: self.types.bool(), set_span: syntax.span }).into();
                }
            }
        }

        // Asked of the variable, not of what it was narrowed to: `x == null` and `x ?? 0` of an `int?` known to hold
        // an int still compare and fall back as an `int?`
        if matches!(syntax.operator, TokenKind::EqualEqual | TokenKind::BangEqual) && (left.r#type().is_null() || right.r#type().is_null())
            || syntax.operator == TokenKind::QuestionQuestion
        {
            left = self.unnarrowed(&left);
            right = self.unnarrowed(&right);
        }

        if let Some(joined) = self.joined_functions(syntax.operator, &left, &right, syntax.span) {
            return joined;
        }

        let binary = bound!(BoundBinary { set_operator: syntax.operator, set_left: left.clone(), set_right: right.clone(), set_span: syntax.span });

        let op = syntax.operator;
        let (left_type, right_type) = (left.r#type(), right.r#type());

        if op == TokenKind::QuestionQuestion {
            if Self::delegate_invoke_of(Some(&left_type)).is_some()
                && matches!(right, BoundExpression::MethodReference(_) | BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_))
            {
                binary.set_type(left_type.clone());
                binary.set_right(self.convert(right, &left_type, syntax.span));
                return binary.into();
            }

            // `maybe ?? 7` with an `int?`: its value when it has one, else 7 — an `int`. The
            // left stays nullable; generating it unwraps the value it holds.
            if let Some(element) = left_type.as_nullable().map(|n| n.element()).filter(|e| e.is_value_type()) {
                if self.conversions.has_implicit(&right_type, &element) {
                    binary.set_type(element.clone());
                    binary.set_right(self.convert(right, &element, syntax.span));
                    return binary.into();
                }
            }

            // `a ?? null`: a's type
            if right_type.is_null() && !left_type.is_value_type() {
                binary.set_type(left_type.clone());
                binary.set_right(self.convert(right, &left_type, syntax.span));
                return binary.into();
            }

            // `a ?? b` yields b's type when a is null; requiring the two to agree is the only rule
            // that does not need a common-type search.
            binary.set_type(right_type.clone());
            binary.set_left(self.convert(left, &right_type, syntax.span));
            binary.set_right(self.convert(right, &right_type, syntax.span));
            return binary.into();
        }

        if op == TokenKind::Plus && (left_type.kind() == TypeKind::String || right_type.kind() == TypeKind::String) {
            return self.bind_concatenation(&binary, &left, &right, syntax);
        }

        // An `any` on either side: worked out when it runs, a comparison a bool, the rest an `any`. So is
        // `==` or `!=` of a union held as an `any` (`size == "large"` of a `"small" | "large" | int`): compared as what
        // it holds, not as where it is kept (two equal strings are two strings); anything else of one is narrowed first
        // A `T?` against a value (`n == 5`, `n == m`) compares what the two hold, as C# does; against `null` it is
        // the test for nothing it already was
        fn held_as_any(r#type: &ASLType) -> bool {
            r#type.as_union().is_some() && r#type.kind() == TypeKind::Any
        }
        fn nullable_value(r#type: &ASLType) -> bool {
            r#type.as_nullable().is_some_and(|n| n.element().is_value_type())
        }
        let any = self.types.any();
        let equality = matches!(op, TokenKind::EqualEqual | TokenKind::BangEqual);
        if (Self::is_comparison(op) || Self::is_arithmetic(op)) && (left_type == any || right_type == any)
            || equality && (held_as_any(&left_type) || held_as_any(&right_type))
            || equality && !left_type.is_null() && !right_type.is_null() && (nullable_value(&left_type) || nullable_value(&right_type))
        {
            return bound!(BoundDynamicBinary {
                set_operator: op,
                set_left: self.convert(left, &any, syntax.span),
                set_right: self.convert(right, &any, syntax.span),
                set_type: if Self::is_comparison(op) { self.types.bool() } else { any.clone() },
                set_span: syntax.span,
            })
            .into();
        }

        if Self::is_comparison(op) {
            return self.bind_comparison(&binary, left, right, op, syntax);
        }

        if Self::is_arithmetic(op) || Self::is_bitwise(op) {
            return self.bind_arithmetic(&binary, left, right, op, syntax);
        }

        self.make_error(syntax.span)
    }

    /// `string + anything`, the one place a non-numeric `+` is expected.
    pub(crate) fn bind_concatenation(&mut self, binary: &BoundBinary, left: &BoundExpression, right: &BoundExpression, syntax: &BinaryExpression) -> BoundExpression {
        // "anything" stops at a method that was never called. Concatenation converts its operand to
        // text, and an uncalled method has no text — `"got: " + t.Name` would concatenate a null and
        // say nothing about it, which is the one outcome worse than not compiling.
        for side in [left, right] {
            if let BoundExpression::MethodReference(reference) = side {
                self.report(DiagId::NotCallable, side.span(), format!("'{}' is a method; call it with '()'", reference.name()))
                    .push(note("a method has no text of its own - concatenate what calling it returns"));
                return self.make_error(syntax.span);
            }
        }

        // A bare type parameter is fine here: the body is generated once per instantiation, so by the
        // time this becomes an instruction the generator knows whether `T` is an int or a string.
        binary.set_type(self.types.string());
        self.fold_binary(binary)
    }

    pub(crate) fn bind_comparison(&mut self, binary: &BoundBinary, left: BoundExpression, right: BoundExpression, op: TokenKind, syntax: &BinaryExpression) -> BoundExpression {
        let ordered = !matches!(op, TokenKind::EqualEqual | TokenKind::BangEqual);

        // A char is a code point, and code points have an order — `c >= '0' && c <= '9'` is how every
        // parser written in any language asks whether something is a digit.
        fn comparable(r#type: &ASLType) -> bool {
            r#type.is_numeric() || r#type.kind() == TypeKind::Char
        }

        let (left_type, right_type) = (left.r#type(), right.r#type());
        if comparable(&left_type) && comparable(&right_type) {
            let common = self.arithmetic_result(&left_type, &right_type);
            binary.set_left(self.convert(left, &common, syntax.span));
            binary.set_right(self.convert(right, &common, syntax.span));
            binary.set_type(self.types.bool());
            return self.fold_binary(binary);
        }

        // A type's own `==` (`public static operator ==(a: Vec, b: Vec): bool`) before what the runtime compares: two
        // structs of the same value are not the same object, and its operator is what says they are equal
        if !left_type.is_null() && !right_type.is_null() && self.bind_binary_operator(binary, &left, &right, op, syntax.span) {
            return binary.clone().into();
        }

        if ordered || !left_type.is_reference_type() || !right_type.is_reference_type() {
            if let Some((numbers_left, numbers_right)) = self.numeric_operands(&left, &right) {
                return self.bind_comparison(binary, numbers_left, numbers_right, op, syntax);
            }
        }

        // Reference and enum equality: one side must convert to the other, or the comparison is
        // between two things that can never be equal, which is a mistake worth reporting.
        if !ordered && (self.conversions.has_implicit(&left_type, &right_type) || self.conversions.has_implicit(&right_type, &left_type)) {
            binary.set_type(self.types.bool());
            return binary.clone().into();
        }

        // Two members of one enum are in the order of their numbers
        if ordered {
            if let Some(backing) = Self::same_enum(&left_type, &right_type) {
                binary.set_left(self.convert_explicit(left, &backing, syntax.span));
                binary.set_right(self.convert_explicit(right, &backing, syntax.span));
                binary.set_type(self.types.bool());
                return self.fold_binary(binary);
            }
        }

        self.report(
            DiagId::NoSuchOperator,
            syntax.span,
            format!("'{}' does not apply to '{}' and '{}'", Self::operator_text(op), left_type, right_type),
        );
        self.make_error(syntax.span)
    }

    // The type an enum's values are held as, when both sides are values of the same enum
    pub(crate) fn same_enum(left: &ASLType, right: &ASLType) -> Option<ASLType> {
        let definition = left.as_aggregate()?.definition();
        if definition.aggregate_kind() == AggregateKind::Enum && left == right {
            definition.backing_type()
        } else {
            None
        }
    }

    // The type a flags enum's values are held as; null for anything else
    pub(crate) fn flags_backing(r#type: &ASLType) -> Option<ASLType> {
        let definition = r#type.as_aggregate()?.definition();
        if definition.aggregate_kind() == AggregateKind::Enum && definition.is_flags() {
            definition.backing_type()
        } else {
            None
        }
    }

    pub(crate) fn bind_arithmetic(&mut self, binary: &BoundBinary, left: BoundExpression, right: BoundExpression, op: TokenKind, syntax: &BinaryExpression) -> BoundExpression {
        let (left_type, right_type) = (left.r#type(), right.r#type());
        if left_type.is_numeric() && right_type.is_numeric() {
            if Self::is_bitwise(op) && (!left_type.is_integral() || !right_type.is_integral()) {
                self.report(
                    DiagId::NoSuchOperator,
                    syntax.span,
                    format!("'{}' applies to integers, not to '{}' and '{}'", Self::operator_text(op), left_type, right_type),
                );
                return self.make_error(syntax.span);
            }

            let common = self.arithmetic_result(&left_type, &right_type);
            binary.set_left(self.convert(left, &common, syntax.span));
            binary.set_right(self.convert(right, &common, syntax.span));
            binary.set_type(common);
            return self.fold_binary(binary);
        }

        if self.bind_binary_operator(binary, &left, &right, op, syntax.span) {
            return binary.clone().into();
        }

        if let Some((numbers_left, numbers_right)) = self.numeric_operands(&left, &right) {
            return self.bind_arithmetic(binary, numbers_left, numbers_right, op, syntax);
        }

        // `Perm.Read | Perm.Write`: the bits of a flags enum combined, still that enum
        if matches!(op, TokenKind::Pipe | TokenKind::Ampersand | TokenKind::Caret) && Self::flags_backing(&left_type).is_some() {
            if let Some(bits) = Self::same_enum(&left_type, &right_type) {
                binary.set_left(self.convert_explicit(left, &bits, syntax.span));
                binary.set_right(self.convert_explicit(right, &bits, syntax.span));
                binary.set_type(bits);
                let folded = self.fold_binary(binary);
                return self.convert_explicit(folded, &left_type, syntax.span);
            }
        }

        self.report(
            DiagId::NoSuchOperator,
            syntax.span,
            format!("'{}' does not apply to '{}' and '{}'", Self::operator_text(op), left_type, right_type),
        );
        self.make_error(syntax.span)
    }

    pub(crate) fn bind_binary_operator(&mut self, binary: &BoundBinary, left: &BoundExpression, right: &BoundExpression, op: TokenKind, span: Span) -> bool {
        let mut applicable: Vec<MethodSymbol> = Vec::new();
        let (left_type, right_type) = (left.r#type(), right.r#type());
        let mut sides = vec![left_type.clone()];
        if right_type != left_type {
            sides.push(right_type.clone());
        }
        for r#type in &sides {
            let Some(aggregate) = r#type.as_aggregate() else {
                continue;
            };
            for member in aggregate.definition().members() {
                let Some(method) = member.as_method() else {
                    continue;
                };
                if method.kind() == SymbolKind::Operator && !method.is_compound_operator() && method.operator() == op && method.parameters().len() == 2 {
                    let parameters = method.parameters();
                    let first = self.substituted(&parameters[0].r#type(), Some(r#type));
                    let second = self.substituted(&parameters[1].r#type(), Some(r#type));
                    if self.fits_implicitly(left, &first) && self.fits_implicitly(right, &second) {
                        applicable.push(method.clone());
                    }
                }
            }
        }

        if applicable.is_empty() {
            return false;
        }
        let mut arguments = ArgumentList::new();
        arguments.add_value(left.clone(), ParameterMode::Value, left.span());
        arguments.add_value(right.clone(), ParameterMode::Value, right.span());
        let found = if applicable.len() == 1 { applicable[0].clone() } else { self.best_of(&applicable, &arguments, &Self::operator_text(op), span, None) };
        let owner = match left_type.as_aggregate() {
            Some(a) if found.container().and_then(|c| c.as_type().cloned()) == Some(a.definition()) => left_type.clone(),
            _ => right_type.clone(),
        };
        let parameters = found.parameters();
        binary.set_type(self.substituted(&found.return_type(), Some(&owner)));
        let first = self.substituted(&parameters[0].r#type(), Some(&owner));
        let second = self.substituted(&parameters[1].r#type(), Some(&owner));
        binary.set_left(self.convert(left.clone(), &first, span));
        binary.set_right(self.convert(right.clone(), &second, span));
        binary.set_method(Some(found));
        true
    }

    // When no declared operator fits, try the numbers the operands implicitly become, then the usual promotion.
    pub(crate) fn numeric_operands(&mut self, left: &BoundExpression, right: &BoundExpression) -> Option<(BoundExpression, BoundExpression)> {
        let numbers = [self.types.byte(), self.types.char(), self.types.int(), self.types.long(), self.types.float(), self.types.double()];
        let (left_type, right_type) = (left.r#type(), right.r#type());
        let ones: Vec<ASLType> = if left_type.is_numeric() { vec![left_type.clone()] } else { numbers.to_vec() };
        let others: Vec<ASLType> = if right_type.is_numeric() { vec![right_type.clone()] } else { numbers.to_vec() };
        for one in &ones {
            if !self.fits_implicitly(left, one) {
                continue;
            }
            for other in &others {
                if !self.fits_implicitly(right, other) {
                    continue;
                }
                let common = self.arithmetic_result(one, other);
                if !self.conversions.has_implicit(one, &common) || !self.conversions.has_implicit(other, &common) {
                    continue;
                }
                let first = self.convert(left.clone(), one, left.span());
                let first = self.convert(first, &common, left.span());
                let second = self.convert(right.clone(), other, right.span());
                let second = self.convert(second, &common, right.span());
                return Some((first, second));
            }
        }

        None
    }

    pub(crate) fn bind_assignment_written(&mut self, syntax: &Rc<AssignmentExpression>) -> BoundExpression {
        // Only a plain `=` is a pure write. `x += 1` reads first, so a write-only property is wrong
        // there for the same reason it is wrong on its own.
        let outer_write_target = self.write_target;
        if syntax.operator == TokenKind::Equal {
            self.write_target = syntax.target.as_ref().map(|t| t.id());
        }

        let target = self.bind_place(syntax.target.as_ref());
        self.write_target = outer_write_target;

        let value = self.bind_expression(syntax.value.as_ref());
        if target.is_error() || value.is_error() {
            return self.make_error(syntax.span);
        }

        // C# 14's instance compound operator: `signal += f` calls the type's own `operator +=` on what the target holds.
        // On an object nothing is stored back, so the target needs no setter (a final field's signal takes handlers).
        let in_place = if syntax.operator == TokenKind::Equal { None } else { self.find_compound_operator(&target.r#type(), syntax.operator, &value) };
        if let Some(in_place) = in_place.clone().filter(|_| !target.r#type().is_value_type()) {
            let target_type = target.r#type();
            let wanted = self.compound_parameter(&in_place, &target_type);
            return bound!(BoundAssignment {
                set_target: target,
                set_type: target_type,
                set_span: syntax.span,
                set_category: ValueCategory::Value,
                set_compound_method: Some(in_place),
                set_value: self.convert(value, &wanted, syntax.span),
            })
            .into();
        }

        if !target.is_variable() && !(syntax.initializes && matches!(target, BoundExpression::FieldAccess(_))) {
            self.report_not_assignable(&target, syntax);
            return self.make_error(syntax.span);
        }

        Self::note_write(&target);
        let target_type = target.r#type();
        let any = self.types.any();

        // `counts[k] = n`: what a record holds, written as an any; `counts[k] += 1` is `counts[k] = counts[k] + 1`
        if let Some(holds) = self.record_items.remove(&target) {
            if syntax.operator != TokenKind::Equal {
                let rewritten = Rc::new(AssignmentExpression {
                    target: syntax.target.clone(),
                    value: Some(Expression::BinaryExpression(Rc::new(BinaryExpression {
                        left: syntax.target.clone(),
                        operator: Self::compound_operator(syntax.operator),
                        right: syntax.value.clone(),
                        span: syntax.span,
                    }))),
                    span: syntax.span,
                    ..Default::default()
                });
                return self.bind_assignment_written(&rewritten);
            }

            let given = self.convert(value, &holds, syntax.span);
            if given.is_error() {
                return self.make_error(syntax.span);
            }
            return bound!(BoundAssignment {
                set_target: target,
                set_value: self.convert(given, &any, syntax.span),
                set_type: target_type,
                set_span: syntax.span,
                set_category: ValueCategory::Value,
            })
            .into();
        }

        let assignment = bound!(BoundAssignment { set_target: target.clone(), set_type: target_type.clone(), set_span: syntax.span, set_category: ValueCategory::Value });

        if syntax.operator == TokenKind::Equal {
            assignment.set_value(self.convert(value, &target_type, syntax.span));
            return assignment.into();
        }

        // A compound assignment uses the in-place operator when the type declared one, and otherwise
        // means `a = a + b` — which is what makes `operator +=` an optimisation rather than a second
        // spelling with its own rules.
        if let Some(in_place) = in_place {
            let wanted = self.compound_parameter(&in_place, &target_type);
            assignment.set_value(self.convert(value, &wanted, syntax.span));
            assignment.set_compound_method(Some(in_place));
            return assignment.into();
        }

        let binary_op = Self::compound_operator(syntax.operator);

        // `changed += hud.onHp`: `changed = changed + hud.onHp`, functions joined as C#'s delegates
        if let Some(joined) = self.joined_functions(binary_op, &target, &value, syntax.span) {
            assignment.set_value(joined);
            return assignment.into();
        }
        let value_type = value.r#type();

        // `total += item.price` with an `any` on either side: worked out when it runs, as the long form is, and made the
        // target's type again (a string's `+=` stays concatenation)
        if Self::is_arithmetic(binary_op) && target_type.kind() != TypeKind::String && (value_type == any || target_type == any) {
            let dynamic: BoundExpression = bound!(BoundDynamicBinary {
                set_operator: binary_op,
                set_left: self.convert(target.clone(), &any, syntax.span),
                set_right: self.convert(value, &any, syntax.span),
                set_type: any.clone(),
                set_span: syntax.span,
            })
            .into();
            assignment.set_value(if target_type == any { dynamic } else { self.convert_explicit(dynamic, &target_type, syntax.span) });
            return assignment.into();
        }

        let rewritten = bound!(BoundBinary { set_operator: binary_op, set_left: target.clone(), set_right: value.clone(), set_span: syntax.span });

        if binary_op == TokenKind::QuestionQuestion {
            // `name ??= "x"`: the target's value when it has one, else this, kept as the target's own type
            rewritten.set_type(target_type.clone());
            rewritten.set_right(self.convert(value.clone(), &target_type, syntax.span));
        } else if target_type.is_numeric() && value_type.is_numeric() {
            // Both sides widened to the common type, exactly as the long form does. Setting the
            // result type without converting the operands leaves a 32-bit value feeding a 64-bit add
            // — which a verifier catches and a backend would quietly read four bytes as eight.
            let common = self.arithmetic_result(&target_type, &value_type);
            rewritten.set_type(common.clone());
            rewritten.set_left(self.convert(target.clone(), &common, syntax.span));
            rewritten.set_right(self.convert(value.clone(), &common, syntax.span));
        } else if target_type.kind() == TypeKind::String && binary_op == TokenKind::Plus {
            rewritten.set_type(self.types.string());
        } else if let Some(bits) = Self::same_enum(&target_type, &value_type)
            .filter(|_| matches!(binary_op, TokenKind::Pipe | TokenKind::Ampersand | TokenKind::Caret) && Self::flags_backing(&target_type).is_some())
        {
            // `access |= Perm.Write`: as the long form, the bits combined and made the enum again
            rewritten.set_left(self.convert_explicit(target.clone(), &bits, syntax.span));
            rewritten.set_right(self.convert_explicit(value.clone(), &bits, syntax.span));
            rewritten.set_type(bits);
            assignment.set_value(self.convert_explicit(rewritten.into(), &target_type, syntax.span));
            return assignment.into();
        } else if let Some(found) = Self::find_operator(Some(&target_type), binary_op, 2) {
            rewritten.set_type(found.return_type());
            rewritten.set_method(Some(found));
        } else {
            self.report(
                DiagId::NoSuchOperator,
                syntax.span,
                format!("'{}' does not apply to '{}' and '{}'", Self::operator_text(syntax.operator), target_type, value_type),
            );
            return self.make_error(syntax.span);
        }

        // The result has to fit back into the target, or the shorthand would silently narrow where
        // the long form would not compile — with one exception: on numbers, `b &= 0x3C` and
        // `b <<= 1` narrow back to `b`'s type when the right side fits that type by itself (or the
        // operator is a shift). `b += someInt` stays an error.
        let result = rewritten.r#type();
        if target_type.as_primitive().is_some_and(|p| ASLType::from(p).is_numeric())
            && result.is_numeric()
            && !self.conversions.has_implicit(&result, &target_type)
            && (matches!(binary_op, TokenKind::LessLess | TokenKind::GreaterGreaterEqual | TokenKind::GreaterGreaterGreater)
                || self.fits_implicitly(&value, &target_type))
        {
            assignment.set_value(self.convert_explicit(rewritten.into(), &target_type, syntax.span));
            return assignment.into();
        }

        assignment.set_value(self.convert(rewritten.into(), &target_type, syntax.span));
        assignment.into()
    }

    // Whether a value converts to a type on its own: an integer literal by whether it holds the value
    pub(crate) fn fits_implicitly(&self, value: &BoundExpression, r#type: &ASLType) -> bool {
        let value_type = value.r#type();
        match Self::as_constant(Some(value)).filter(|l| !l.is_null()) {
            Some(literal) if value_type.is_integral() => self.conversions.classify_from_literal(&value_type, r#type, true, literal.int_value()).is_implicit(),
            _ => self.conversions.has_implicit(&value_type, r#type),
        }
    }

    // An in-place operator's parameter, read on the type as used (`Signal<int>`'s `Action<T>` is an `Action<int>`)
    fn compound_parameter(&self, in_place: &MethodSymbol, target_type: &ASLType) -> ASLType {
        let owner = self.owner_of_member(&Symbol::Method(in_place.clone()), Some(target_type));
        self.substituted(&in_place.parameters()[0].r#type(), owner.as_ref())
    }

    // The type's instance `operator «op»=` (C# 14), its own or a base class's, the nearest first: the one whose
    // parameter, read on the type as used, takes the value, else the only one there is (converting the value then
    // says why it does not fit)
    pub(crate) fn find_compound_operator(&self, r#type: &ASLType, op: TokenKind, value: &BoundExpression) -> Option<MethodSymbol> {
        let mut only = None;
        let mut found = 0;
        let mut seen = HashSet::new();
        let mut at = r#type.as_aggregate().map(|a| a.definition());
        while let Some(definition) = at {
            if !seen.insert(definition.clone()) {
                break;
            }
            for candidate in definition.members().into_iter().filter_map(|m| m.as_method().cloned()) {
                if candidate.kind() != SymbolKind::Operator
                    || !candidate.is_compound_operator()
                    || candidate.operator() != op
                    || candidate.parameters().len() != 1
                {
                    continue;
                }
                if self.fits_implicitly(value, &self.compound_parameter(&candidate, r#type)) {
                    return Some(candidate);
                }
                only = Some(candidate);
                found += 1;
            }
            at = definition.base_symbol();
        }
        if found == 1 { only } else { None }
    }

    // C#'s multicast delegates: on a function type `a + b` is Delegate.Combine and `a - b` Delegate.Remove, so a
    // function-typed field is an event (`changed += hud.onHp`, `changed -= hud.onHp`). Calls to System's Multicast
    // (MulticastFunc when it gives something back) for the function's shape, made the left side's type again; None
    // when the left side is no function or the operator is neither.
    pub(crate) fn joined_functions(&mut self, op: TokenKind, left: &BoundExpression, right: &BoundExpression, span: Span) -> Option<BoundExpression> {
        if !matches!(op, TokenKind::Plus | TokenKind::Minus) {
            return None;
        }
        let function = left.r#type();
        let signature = Self::delegate_invoke_of(Some(&function))?;
        let result = self.substituted(&signature.return_type(), Some(&function));
        let parameters = signature.parameters();
        let mut shape: Vec<ASLType> = parameters.iter().map(|p| self.substituted(&p.r#type(), Some(&function))).collect();
        if !result.is_void() {
            shape.push(result.clone());
        }
        let name = if result.is_void() { "System.Multicast" } else { "System.MulticastFunc" };
        let wanted = if op == TokenKind::Plus { "combine" } else { "remove" };
        let found = if parameters.iter().any(|p| p.mode() != ParameterMode::Value) || parameters.len() > 4 {
            None
        } else {
            self.compilation
                .find_type(name, shape.len() as i32)
                .filter(|m| m.own_arity() == shape.len() as i32)
                .and_then(|m| m.members().into_iter().filter_map(|x| x.as_method().cloned()).find(|x| x.name() == wanted).map(|x| (m, x)))
        };
        let Some((multicast, method)) = found else {
            self.report(
                DiagId::NoSuchOperator,
                span,
                format!("'{}' joins functions of up to four arguments, none 'ref' or 'out': not '{}'", Self::operator_text(op), function),
            );
            return Some(self.make_error(span));
        };

        let owner: ASLType = self.types.aggregate(&multicast, &shape).into();
        let parameter = self.substituted(&method.parameters()[0].r#type(), Some(&owner));
        let first = self.convert(left.clone(), &parameter, span);
        let second = self.convert(right.clone(), &parameter, span);
        if first.is_error() || second.is_error() {
            return Some(self.make_error(span));
        }
        let call: BoundExpression = bound!(BoundCall {
            set_method: method.clone(),
            set_static_owner: Some(owner.clone()),
            set_type: self.substituted(&method.return_type(), Some(&owner)),
            set_span: span,
            set_arguments: vec![BoundArgument::new(first, ParameterMode::Value), BoundArgument::new(second, ParameterMode::Value)],
        })
        .into();
        Some(self.convert(call, &function, span))
    }

    pub(crate) fn report_not_assignable(&mut self, target: &BoundExpression, syntax: &AssignmentExpression) {
        let at = syntax.target.as_ref().map_or(syntax.span, |t| t.span());

        // A `final` field says exactly which window it had, because "read-only" on its own leaves the
        // reader to work out whether it is a property, a const or a field, and where — if anywhere —
        // it could have been written.
        // A module's `const` (no class of its own: the file's hidden one)
        if let BoundExpression::FieldAccess(access) = target {
            let field = access.field();
            if field.modifiers().has_flag(Modifier::Final) {
                if field.container().is_some_and(|c| c.name().starts_with('$')) {
                    self.report(DiagId::NotAssignable, at, format!("'{}' is a const and cannot be assigned", field.name()))
                        .push(note(format!("declare it with 'let' to change it: 'let {} = ...'", field.name())));
                    return;
                }

                let owner = field.container().map_or("its type".to_string(), |c| c.name().to_string());
                let kind = if field.modifiers().has_flag(Modifier::Static) { "a static " } else { "a " };
                self.report(DiagId::NotAssignable, at, format!("'{}' is final and is already settled", field.name()))
                    .push(note(format!("assign it where it is declared, or in {}constructor of '{}'", kind, owner)));
                return;
            }
        }

        // (A shared variable is the field of its box: the const is the box)
        let boxed = match target {
            BoundExpression::FieldAccess(access) => {
                access.target().filter(|t| matches!(t, BoundExpression::Local(held) if held.local().shared_value().is_some()))
            }
            _ => None,
        };
        let message = match boxed.as_ref().unwrap_or(target) {
            BoundExpression::Local(local) if local.local().is_const() => format!("'{}' is a const and cannot be assigned", local.local().name()),
            _ if target.is_read_only_reference() => "this is read through an 'in' parameter or a 'ref final' local, and cannot be assigned".to_string(),
            _ if target.category() == ValueCategory::ReadOnly => "this is read-only and cannot be assigned".to_string(),
            _ => "the left of an assignment must be a variable".to_string(),
        };
        self.report(DiagId::NotAssignable, at, message);
    }

    /// `a?.B`: `a` evaluated once, and the access only when it is not null. Its
    /// value is the access's, made nullable: an `int` member gives an `int?`.
    pub(crate) fn bind_conditional_access(&mut self, syntax: &ConditionalAccessExpression) -> BoundExpression {
        let target = self.bind_expression(syntax.target.as_ref());
        if target.is_error() {
            return target;
        }

        let target_type = target.r#type();
        let target_span = syntax.target.as_ref().map_or(syntax.span, |t| t.span());
        if !target_type.is_reference_type() || target_type.kind() == TypeKind::TypeParameter {
            self.report(DiagId::CannotConvert, target_span, format!("'?.' needs something that can be null, and '{}' cannot", target_type));
            return self.make_error(syntax.span);
        }

        let receiver = bound!(BoundConditionalReceiver { set_type: target_type, set_span: target_span, set_category: ValueCategory::Value });
        self.receivers.push(receiver.clone());
        let access = self.bind_expression(syntax.access.as_ref());
        self.receivers.pop();
        if access.is_error() {
            return access;
        }

        let access_type = access.r#type();
        let r#type = if access_type.is_void() || !access_type.is_value_type() || access_type.as_nullable().is_some() {
            access_type.clone()
        } else {
            self.types.nullable(&access_type)
        };
        let access = if r#type == access_type { access } else { self.convert(access, &r#type, syntax.span) };
        bound!(BoundConditionalAccess { set_target: target, set_receiver: receiver, set_access: access, set_type: r#type, set_span: syntax.span }).into()
    }

    /// `new Pet { Name = "rex" }`, `new List<int> { 1, 2 }`: made, then filled in.
    pub(crate) fn bind_initialized_creation(&mut self, syntax: &ObjectCreationExpression) -> BoundExpression {
        let creation = self.bind_object_creation(syntax);
        if creation.is_error() {
            return creation;
        }

        let receiver = bound!(BoundConditionalReceiver { set_type: creation.r#type(), set_span: syntax.span, set_category: ValueCategory::Variable });
        self.receivers.push(receiver.clone());
        let mut actions: Vec<BoundExpression> = Vec::with_capacity(syntax.initializers.len());
        for action in &syntax.initializers {
            actions.push(self.bind_expression(Some(action)));
        }

        self.receivers.pop();
        bound!(BoundInitializedCreation {
            set_type: creation.r#type(),
            set_creation: creation,
            set_receiver: receiver,
            set_actions: actions,
            set_span: syntax.span,
        })
        .into()
    }

    /// `hp switch { <= 0 => "dead", < 30 => "hurt", _ => "fine" }`: the arms'
    /// results agree on one type, the first arm's (others convert to it).
    pub(crate) fn bind_switch_expression(&mut self, syntax: &SwitchExpression) -> BoundExpression {
        let value = self.bind_expression(syntax.value.as_ref());
        if value.is_error() {
            return value;
        }

        let value_span = syntax.value.as_ref().map_or(syntax.span, |v| v.span());
        let receiver = bound!(BoundConditionalReceiver { set_type: value.r#type(), set_span: value_span, set_category: ValueCategory::Value });
        self.receivers.push(receiver.clone());
        let mut arms: Vec<(Option<BoundExpression>, BoundExpression)> = Vec::with_capacity(syntax.arms.len());
        let mut exhaustive = false;
        for arm in &syntax.arms {
            // Each arm a scope of its own: the name its pattern gives (`int n =>`) is that arm's, and the next may give it too
            self.push_scope();
            let condition = match &arm.condition {
                None => None,
                Some(written) => {
                    let bound = self.bind_expression(Some(written));
                    Some(self.require_bool(bound, "pattern"))
                }
            };
            exhaustive |= condition.is_none();
            let result = self.bind_expression(arm.result.as_ref());
            arms.push((condition, result));
            self.pop_scope();
        }

        self.receivers.pop();

        let r#type = arms
            .iter()
            .map(|(_, r)| r)
            .find(|r| !r.is_error() && !matches!(r, BoundExpression::Literal(l) if l.is_null()))
            .map(|r| r.r#type());
        let Some(r#type) = r#type else {
            self.report(DiagId::CannotConvert, syntax.span, "a switch expression needs an arm whose value has a type");
            return self.make_error(syntax.span);
        };

        let arms: Vec<(Option<BoundExpression>, BoundExpression)> = arms
            .into_iter()
            .map(|(condition, result)| {
                let span = result.span();
                (condition, self.convert(result, &r#type, span))
            })
            .collect();

        let bound = bound!(BoundSwitchExpression { set_value: value, set_receiver: receiver, set_arms: arms, set_type: r#type, set_span: syntax.span });
        if !exhaustive {
            // No `_`: a value nothing matches is a fault
            let raise = Statement::ThrowStatement(Rc::new(ThrowStatement {
                value: Some(Expression::ObjectCreationExpression(Rc::new(ObjectCreationExpression {
                    r#type: Some(TypeSyntax::NamedTypeSyntax(Rc::new(NamedTypeSyntax {
                        segments: vec![NameSegment::new("InvalidOperationException", syntax.span, Vec::new())],
                        span: syntax.span,
                    }))),
                    arguments: vec![Rc::new(ArgumentSyntax {
                        value: Some(Expression::LiteralExpression(Rc::new(LiteralExpression {
                            literal: TokenKind::StringLiteral,
                            text: "\"no arm of the switch matches the value\"".to_string(),
                            span: syntax.span,
                        }))),
                        span: syntax.span,
                        ..Default::default()
                    })],
                    span: syntax.span,
                    ..Default::default()
                }))),
                span: syntax.span,
            }));
            bound.set_unmatched(self.bind_statement(Some(&raise)));
        }

        bound.into()
    }

    pub(crate) fn bind_conditional(&mut self, syntax: &ConditionalExpression) -> BoundExpression {
        let written = self.bind_expression(syntax.condition.as_ref());
        let condition = self.require_bool(written, "condition");
        let (both_true, both_false) = self.bind_branches(&condition, syntax.when_true.as_ref(), syntax.when_false.as_ref());
        let conditional = bound!(BoundConditional {
            set_condition: condition,
            set_when_true: both_true.clone(),
            set_when_false: both_false.clone(),
            set_span: syntax.span,
        });

        let when_true = both_true;
        let when_false = both_false;

        if when_true.is_error() || when_false.is_error() {
            conditional.set_type(self.types.error());
            return conditional.into();
        }

        // The result is whichever branch the other converts to. Neither converting is an error rather
        // than a search for a shared base, which would find `any` and box both sides silently.
        let (true_type, false_type) = (when_true.r#type(), when_false.r#type());
        if true_type == false_type {
            conditional.set_type(true_type);
        } else if self.conversions.has_implicit(&false_type, &true_type) {
            conditional.set_type(true_type.clone());
            conditional.set_when_false(self.convert(when_false, &true_type, syntax.span));
        } else if self.conversions.has_implicit(&true_type, &false_type) {
            conditional.set_type(false_type.clone());
            conditional.set_when_true(self.convert(when_true, &false_type, syntax.span));
        } else if true_type.is_null() || false_type.is_null() {
            let r#type: ASLType = self.types.nullable(if true_type.is_null() { &false_type } else { &true_type });
            conditional.set_type(r#type.clone());
            conditional.set_when_true(self.convert(when_true, &r#type, syntax.span));
            conditional.set_when_false(self.convert(when_false, &r#type, syntax.span));
        } else if let Some(shared) = Self::shared_base(&true_type, &false_type) {
            // Two classes with a base of their own in common (`c ? new Dog() : new Cat()`): that base
            conditional.set_type(shared.clone());
            conditional.set_when_true(self.convert(when_true, &shared, syntax.span));
            conditional.set_when_false(self.convert(when_false, &shared, syntax.span));
        } else {
            // Two kinds that do not convert (`c ? "Ada" : 7`, two object types): their union, as an array of them
            // makes. A union, `any` or `object` wanted of the whole takes it, each branch its own way; anywhere else it
            // is narrowed with `is` first. The branches as written are kept for that
            self.union_branches.insert(conditional.clone(), (when_true.clone(), when_false.clone()));
            let r#type = self.types.union([true_type, false_type]);
            conditional.set_type(r#type.clone());
            conditional.set_when_true(self.convert(when_true, &r#type, syntax.span));
            conditional.set_when_false(self.convert(when_false, &r#type, syntax.span));
        }

        conditional.into()
    }

    pub(crate) fn is_class(r#type: &ASLType) -> bool {
        r#type.as_aggregate().map_or(false, |a| a.definition().aggregate_kind() == AggregateKind::Class)
    }

    // The nearest class both are, below the root: null when they share none of their own
    pub(crate) fn shared_base(one: &ASLType, other: &ASLType) -> Option<ASLType> {
        if !Self::is_class(one) || !Self::is_class(other) {
            return None;
        }

        let mut above: HashSet<TypeSymbol> = HashSet::new();
        let mut at = one.as_aggregate().map(|a| a.definition());
        while let Some(definition) = at.filter(|d| !d.is_built_in()) {
            at = definition.base_symbol();
            above.insert(definition);
        }

        let mut at = Some(other.clone());
        while let Some(aggregate) = at.as_ref().and_then(|t| t.as_aggregate()).filter(|a| !a.definition().is_built_in()) {
            let definition = aggregate.definition();
            if above.contains(&definition) {
                return if aggregate.type_arguments().is_empty() { Some(aggregate.into()) } else { None };
            }
            at = definition.base_type();
        }

        None
    }

    pub(crate) fn bind_cast(&mut self, syntax: &CastExpression) -> BoundExpression {
        let target = self.resolve_type_syntax(syntax.r#type.as_ref());
        let operand = self.bind_expression(syntax.operand.as_ref());
        self.convert_explicit(operand, &target, syntax.span)
    }

    pub(crate) fn bind_typeof(&mut self, syntax: &TypeofExpression) -> BoundExpression {
        let r#type = match self.compilation.built_in_types().get(Builtins::TYPE_HANDLE_NAME) {
            Some(handle) => self.types.aggregate(handle, &[]).into(),
            None => self.types.error(),
        };
        bound!(BoundTypeof { set_referenced: self.resolve_type_syntax(syntax.r#type.as_ref()), set_type: r#type, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_type_test(&mut self, syntax: &TypeTestExpression) -> BoundExpression {
        let operand = self.bind_expression(syntax.operand.as_ref());
        let target_type = self.resolve_type_syntax(syntax.r#type.as_ref());
        let test = bound!(BoundTypeTest { set_operand: operand, set_target_type: target_type.clone(), set_type: self.types.bool(), set_span: syntax.span });

        // The variable is in scope from here to the end of the enclosing block, and always holds
        // something: the value when the test passed, its type's zero when it did not
        if let Some(name) = &syntax.designation {
            if !target_type.is_error() {
                let local = self.declare_local(name, target_type, syntax.designation_span, false, false);
                local.set_is_assigned(true);
                test.set_declared(Some(local));
            }
        }

        test.into()
    }

    pub(crate) fn bind_type_cast(&mut self, syntax: &TypeCastExpression) -> BoundExpression {
        let operand = self.bind_expression(syntax.operand.as_ref());
        let target = self.resolve_type_syntax(syntax.r#type.as_ref());

        if !target.is_error() && target.is_value_type() {
            self.report(
                DiagId::CannotConvert,
                syntax.span,
                format!("'as' yields null when the test fails, so it needs a reference type, not '{}'", target),
            )
            .push(note(format!("use a cast, or '{}?'", target)));
            return self.make_error(syntax.span);
        }

        bound!(BoundTypeCast { set_operand: operand, set_target_type: target.clone(), set_type: target, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_element_access(&mut self, syntax: &Rc<ElementAccessExpression>) -> BoundExpression {
        let target = self.bind_expression(syntax.target.as_ref());
        if target.is_error() {
            return self.make_error(syntax.span);
        }

        let indices: Vec<BoundExpression> = syntax.indices.iter().map(|i| self.bind_expression(Some(i))).collect();
        let target_type = target.r#type();

        if let Some(record) = target_type.as_record().filter(|_| indices.len() == 1) {
            let written = self.place == Some(Rc::as_ptr(syntax) as *const () as usize);
            return self.record_item(target, &record, indices[0].clone(), written, syntax.span);
        }

        if target_type == self.types.any() || Self::shape_of(&target_type).is_some() {
            return bound!(BoundDynamicIndex {
                set_target: target,
                set_index: self.any_array(indices, syntax.span),
                set_type: self.types.any(),
                set_category: ValueCategory::Variable,
                set_span: syntax.span,
            })
            .into();
        }

        // A tuple read at a number written: that item, of its own type
        if let (Some(tuple), [BoundExpression::Literal(at)]) = (target_type.as_array(), indices.as_slice()) {
            if let Some(items) = tuple.items().map(|i| i.to_vec()).filter(|_| at.r#type().kind() == TypeKind::Int) {
                if at.int_value() < 0 || at.int_value() >= items.len() as i64 {
                    self.report(DiagId::CannotConvert, at.span(), format!("a '{}' has no item {}", target_type, at.int_value()));
                    return self.make_error(syntax.span);
                }

                let item = bound!(BoundElementAccess {
                    set_target: target,
                    set_indices: vec![at.clone().into()],
                    set_type: tuple.element(),
                    set_category: ValueCategory::Variable,
                    set_span: syntax.span,
                });
                let held = &items[at.int_value() as usize];
                return if *held == tuple.element() { item.into() } else { self.convert_explicit(item.into(), held, syntax.span) };
            }
        }

        if let Some(array) = target_type.as_array() {
            let int = self.types.int();
            let indices: Vec<BoundExpression> = indices.into_iter().map(|i| self.convert(i, &int, syntax.span)).collect();
            return bound!(BoundElementAccess {
                set_target: target,
                set_indices: indices,
                set_type: array.element(),
                set_category: ValueCategory::Variable,
                set_span: syntax.span,
            })
            .into();
        }

        // A string indexes to a character. Read-only, because a string does not change — so this is a
        // value and not a place, and `s[0] = 'x'` is rejected by the same rule that rejects assigning
        // to any other result.
        if target_type.kind() == TypeKind::String && indices.len() == 1 {
            let int = self.types.int();
            return bound!(BoundStringIndex {
                set_target: target,
                set_index: self.convert(indices[0].clone(), &int, syntax.span),
                set_type: self.types.char(),
                set_span: syntax.span,
            })
            .into();
        }

        if let Some(indexer) = self.find_indexer(Some(&target_type), &indices) {
            self.check_accessible(Some(&Symbol::Method(indexer.clone())), syntax.span);

            // The set side is a separate operator with one more parameter — the value. A `private
            // set` with a `public get` is the common shape, so an inaccessible setter makes the
            // expression read-only rather than an error: the error then comes from assigning to
            // something read-only, which says the right thing.
            let setter = Self::find_indexer_setter(Some(&target_type), &indexer).filter(|s| self.is_accessible(Some(&Symbol::Method(s.clone()))));

            let owner = self.owner_of_member(&Symbol::Method(indexer.clone()), Some(&target_type));
            return bound!(BoundElementAccess {
                set_target: target,
                set_indices: indices,

                // Through the type it was declared on: `List<int>`'s indexer returns an int, and the
                // `T` it was written with means nothing until the argument is put in.
                set_type: self.substituted(&indexer.return_type(), owner.as_ref()),
                set_indexer: Some(indexer),

                // Assignable only when there IS a setter. Calling it a variable regardless would let
                // `g[2] = 9` compile and then store nothing at all.
                set_category: if setter.is_some() { ValueCategory::Variable } else { ValueCategory::ReadOnly },
                set_indexer_set: setter,
                set_span: syntax.span,
            })
            .into();
        }

        self.report(DiagId::NotIndexable, syntax.span, format!("'{}' cannot be indexed", target_type))
            .push(note("an array can, and so can a type declaring 'operator []'"));
        self.make_error(syntax.span)
    }

    pub(crate) fn note_write(target: &BoundExpression) {
        if let BoundExpression::Local(local) = target {
            let symbol = local.local();
            symbol.set_write_count(symbol.write_count() + 1);
        }
    }
}
