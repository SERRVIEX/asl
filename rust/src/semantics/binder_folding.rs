//! C#'s three `Fold` overloads are `fold_unary`, `fold_binary` and `fold_conversion`.

use crate::lexing::token_kind::TokenKind;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::binder::{bound, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::TypeKind;

/// Constant folding, on the bound tree rather than on the bytecode.
///
/// Here because the binder is where the types are already settled — a fold has to know whether
/// `+` is on ints or on doubles — and because everything below this point then sees less: fewer
/// instructions to lower, to verify and to dispatch. Dispatch is why it matters more in an
/// interpreter than in a compiler that emits machine code: two folded instructions are two the
/// interpreter never decodes.
///
/// Nothing that could *run* is folded. A user-defined operator is a call, and calling it at
/// compile time would be running the program; boxing makes an object; integer division by zero throws
/// at run time, and folding it would turn a fault into a wrong answer.
impl Binder {
    pub(crate) fn as_constant(expression: Option<&BoundExpression>) -> Option<BoundLiteral> {
        match expression {
            Some(BoundExpression::Literal(literal)) => Some(literal.clone()),
            _ => None,
        }
    }

    pub(crate) fn fold_unary(&self, unary: &BoundUnary) -> BoundExpression {
        let operand = match Self::as_constant(Some(&unary.operand())) {
            Some(operand) if !operand.is_null() && unary.method().is_none() => operand,
            _ => return unary.clone().into(),
        };

        let folded = bound!(BoundLiteral { set_type: unary.r#type(), set_span: unary.span() });

        match unary.operator() {
            TokenKind::Minus => {
                if unary.r#type().is_floating_point() {
                    folded.set_real_value(-operand.real_value());
                } else {
                    folded.set_int_value(operand.int_value().wrapping_neg());
                }

                folded.into()
            }

            TokenKind::Plus => operand.into(),

            TokenKind::Tilde => {
                if unary.r#type().is_floating_point() {
                    return unary.clone().into();
                }

                folded.set_int_value(!operand.int_value());
                folded.into()
            }

            TokenKind::Bang => {
                if unary.r#type().kind() != TypeKind::Bool {
                    return unary.clone().into();
                }

                folded.set_bool_value(!operand.bool_value());
                folded.into()
            }

            // `++` and `--` write to something, so there is nothing to fold.
            _ => unary.clone().into(),
        }
    }

    pub(crate) fn fold_binary(&self, binary: &BoundBinary) -> BoundExpression {
        let (left, right) = match (Self::as_constant(Some(&binary.left())), Self::as_constant(Some(&binary.right()))) {
            (Some(left), Some(right)) if binary.method().is_none() => (left, right),
            _ => return binary.clone().into(),
        };

        let folded = bound!(BoundLiteral { set_type: binary.r#type(), set_span: binary.span() });

        if binary.r#type().kind() == TypeKind::String {
            if left.r#type().kind() != TypeKind::String || right.r#type().kind() != TypeKind::String {
                return binary.clone().into();
            }

            folded.set_text_value(format!("{}{}", left.text_value(), right.text_value()));
            return folded.into();
        }

        if left.is_null() || right.is_null() {
            return binary.clone().into();
        }

        let comparison = binary.r#type().kind() == TypeKind::Bool;
        let operand_type = binary.left().r#type();

        if operand_type.is_floating_point() {
            return Self::fold_real(binary, left.real_value(), right.real_value(), folded, comparison);
        }

        if !operand_type.is_integral() && operand_type.kind() != TypeKind::Bool {
            return binary.clone().into();
        }

        let a = if left.r#type().kind() == TypeKind::Bool { left.bool_value() as i64 } else { left.int_value() };
        let b = if right.r#type().kind() == TypeKind::Bool { right.bool_value() as i64 } else { right.int_value() };
        Self::fold_integral(binary, a, b, folded, comparison)
    }

    pub(crate) fn fold_real(binary: &BoundBinary, a: f64, b: f64, folded: BoundLiteral, comparison: bool) -> BoundExpression {
        match binary.operator() {
            TokenKind::Plus => folded.set_real_value(a + b),
            TokenKind::Minus => folded.set_real_value(a - b),
            TokenKind::Star => folded.set_real_value(a * b),

            // Division by zero on a float is an infinity, which is a value — so it folds. On an
            // integer it throws, and folding that would hide it.
            TokenKind::Slash => folded.set_real_value(a / b),

            TokenKind::EqualEqual => folded.set_bool_value(a == b),
            TokenKind::BangEqual => folded.set_bool_value(a != b),
            TokenKind::Less => folded.set_bool_value(a < b),
            TokenKind::LessEqual => folded.set_bool_value(a <= b),
            TokenKind::Greater => folded.set_bool_value(a > b),
            TokenKind::GreaterEqual => folded.set_bool_value(a >= b),
            _ => return binary.clone().into(),
        }

        // Narrowed to what a float can hold, or the folded value would be more precise than the same
        // expression computed at run time — and a program would give two answers for one line.
        if !comparison && binary.r#type().kind() == TypeKind::Float {
            folded.set_real_value(folded.real_value() as f32 as f64);
        }

        folded.into()
    }

    pub(crate) fn fold_integral(binary: &BoundBinary, a: i64, b: i64, folded: BoundLiteral, comparison: bool) -> BoundExpression {
        let long = binary.r#type().kind() == TypeKind::Long;
        match binary.operator() {
            TokenKind::Plus => folded.set_int_value(a.wrapping_add(b)),
            TokenKind::Minus => folded.set_int_value(a.wrapping_sub(b)),
            TokenKind::Star => folded.set_int_value(a.wrapping_mul(b)),

            TokenKind::Slash | TokenKind::Percent => {
                if b == 0 {
                    // Throws when it runs; folding would hide that behind a wrong answer.
                    return binary.clone().into();
                }

                folded.set_int_value(if binary.operator() == TokenKind::Slash { a.wrapping_div(b) } else { a.wrapping_rem(b) });
            }

            TokenKind::Ampersand => folded.set_int_value(a & b),
            TokenKind::Pipe => folded.set_int_value(a | b),
            TokenKind::Caret => folded.set_int_value(a ^ b),
            // A shift counts: an int's by the low 5 bits of the count, a long's by the low 6
            TokenKind::LessLess => {
                folded.set_int_value(if long { a.wrapping_shl(b as u32) } else { (a as i32).wrapping_shl(b as u32) as i64 });
            }

            // The parser spells `>>` with the compound token; there is no `>>` to name.
            TokenKind::GreaterGreaterEqual => {
                folded.set_int_value(if long { a.wrapping_shr(b as u32) } else { (a as i32).wrapping_shr(b as u32) as i64 });
            }

            TokenKind::GreaterGreaterGreater => {
                folded.set_int_value(if long {
                    (a as u64).wrapping_shr(b as u32) as i64
                } else {
                    (a as i32 as u32).wrapping_shr(b as u32) as i32 as i64
                });
            }

            TokenKind::EqualEqual => folded.set_bool_value(a == b),
            TokenKind::BangEqual => folded.set_bool_value(a != b),
            TokenKind::Less => folded.set_bool_value(a < b),
            TokenKind::LessEqual => folded.set_bool_value(a <= b),
            TokenKind::Greater => folded.set_bool_value(a > b),
            TokenKind::GreaterEqual => folded.set_bool_value(a >= b),
            _ => return binary.clone().into(),
        }

        // Narrowed to the result type, so folded `byte` arithmetic matches what the machine does.
        if !comparison {
            let value = folded.int_value();
            folded.set_int_value(match binary.r#type().kind() {
                TypeKind::Byte => value as u8 as i64,
                TypeKind::Int => value as i32 as i64,
                _ => value,
            });
        }

        folded.into()
    }

    pub(crate) fn fold_conversion(&self, conversion: &BoundConversion) -> BoundExpression {
        let operand = match Self::as_constant(Some(&conversion.operand())) {
            Some(operand) if !operand.is_null() && conversion.method().is_none() && !conversion.is_boxing() && !conversion.is_unboxing() => operand,
            _ => return conversion.clone().into(),
        };

        let to = conversion.r#type();
        if matches!(to.kind(), TypeKind::String | TypeKind::Any | TypeKind::Bool) {
            return conversion.clone().into();
        }

        let real = operand.r#type().is_floating_point();
        let source = if real { operand.real_value() } else { operand.int_value() as f64 };
        let integer = if real { IntegerConversion::from_real(operand.real_value()) } else { operand.int_value() };
        let folded = bound!(BoundLiteral { set_type: to.clone(), set_span: conversion.span() });

        match to.kind() {
            TypeKind::Float => folded.set_real_value(source as f32 as f64),
            TypeKind::Double => folded.set_real_value(source),
            TypeKind::Byte => folded.set_int_value(integer as u8 as i64),
            TypeKind::Char => folded.set_int_value(if real { integer as u16 as i64 } else { integer as i32 as i64 }),
            TypeKind::Int => folded.set_int_value(integer as i32 as i64),
            TypeKind::Long => folded.set_int_value(integer),
            _ => return conversion.clone().into(),
        }

        folded.into()
    }
}
