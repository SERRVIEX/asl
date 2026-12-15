//! Classes made by reflection (C#'s `Activator.CreateInstance`): a class's `$create(arguments)` is
//! `if (arguments.length == 2) { return new Mob((string)arguments[0], (int)arguments[1]); } ... return null;`, one
//! branch for each public constructor (the first written of a count), so what reflection makes is made as `new`
//! makes it.

use std::collections::HashSet;
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::Binder;
use crate::semantics::bound_tree::BoundBlock;
use crate::semantics::symbol::TypeSymbol;
use crate::source::Span;
use crate::syntax::declarations::{MemberDeclaration, ParameterSyntax};
use crate::syntax::expressions::*;
use crate::syntax::node::{Modifier, NameSegment, NamedTypeSyntax, ParameterMode, TypeSyntax};
use crate::syntax::statements::{BlockStatement, IfStatement, ReturnStatement, Statement};

impl Binder {
    /// The name of a class's function reflection makes its objects with.
    pub const CREATE_FUNCTION: &'static str = "$create";

    /// The parameter [`Binder::CREATE_FUNCTION`] takes: the constructor's arguments.
    pub const CREATE_ARGUMENTS: &'static str = "arguments";

    /// Binds the body of a class's [`Binder::CREATE_FUNCTION`].
    ///
    /// * `type` - The class.
    ///
    /// Returns the body; None when no public constructor can be called by reflection.
    pub fn bind_creation(&mut self, r#type: &TypeSymbol) -> Option<BoundBlock> {
        let span = r#type.span();
        let mut statements = Vec::new();
        let mut counts = HashSet::new();
        for parameters in Self::reflected_constructors(r#type) {
            if !counts.insert(parameters.len()) {
                continue;
            }

            let named = TypeSyntax::NamedTypeSyntax(Rc::new(NamedTypeSyntax {
                span,
                segments: vec![NameSegment { name: r#type.name().to_string(), name_span: span, type_arguments: Vec::new() }],
            }));
            let creation = Expression::ObjectCreationExpression(Rc::new(ObjectCreationExpression {
                span,
                r#type: Some(named),
                arguments: parameters
                    .iter()
                    .enumerate()
                    .map(|(i, parameter)| {
                        let cast = Expression::CastExpression(Rc::new(CastExpression { span, r#type: parameter.r#type.clone(), operand: Some(Self::argument_at(i, span)) }));
                        Rc::new(ArgumentSyntax { span, value: Some(cast), ..Default::default() })
                    })
                    .collect(),
                initializers: Vec::new(),
            }));

            let length = Expression::MemberAccessExpression(Rc::new(MemberAccessExpression {
                span,
                target: Some(Self::arguments_name(span)),
                name: "length".to_string(),
                name_span: span,
                ..Default::default()
            }));
            let condition = Expression::BinaryExpression(Rc::new(BinaryExpression {
                span,
                operator: TokenKind::EqualEqual,
                left: Some(length),
                right: Some(Self::int_literal(parameters.len(), span)),
            }));
            statements.push(Statement::IfStatement(Rc::new(IfStatement {
                span,
                condition: Some(condition),
                then_branch: Some(Statement::ReturnStatement(Rc::new(ReturnStatement { span, value: Some(creation) }))),
                else_branch: None,
            })));
        }

        if statements.is_empty() {
            return None;
        }

        let null = Expression::LiteralExpression(Rc::new(LiteralExpression { span, literal: TokenKind::Null, text: "null".to_string() }));
        statements.push(Statement::ReturnStatement(Rc::new(ReturnStatement { span, value: Some(null) })));
        Some(self.bind_body(&Rc::new(BlockStatement { span, statements })))
    }

    // The parameters of each public constructor reflection can call (none taking `ref`, `out`, the rest or names); one
    // with none when the class writes no constructor
    fn reflected_constructors(r#type: &TypeSymbol) -> Vec<Vec<Rc<ParameterSyntax>>> {
        let written: Vec<_> = r#type
            .declaration()
            .map(|declaration| {
                declaration
                    .members
                    .iter()
                    .filter_map(|m| match m {
                        MemberDeclaration::ConstructorDeclaration(c) if (c.modifiers.get() & Modifier::Static) == Modifier::None => Some(c.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        if written.is_empty() {
            return vec![Vec::new()];
        }

        written
            .iter()
            .filter(|c| {
                (c.modifiers.get() & Modifier::Public) != Modifier::None
                    && c.parameters.iter().all(|p| p.r#type.is_some() && p.mode == ParameterMode::Value && !p.is_varargs && !p.is_named)
            })
            .map(|c| c.parameters.clone())
            .collect()
    }

    fn arguments_name(span: Span) -> Expression {
        Expression::NameExpression(Rc::new(NameExpression { span, name: Self::CREATE_ARGUMENTS.to_string(), type_arguments: Vec::new() }))
    }

    fn argument_at(index: usize, span: Span) -> Expression {
        Expression::ElementAccessExpression(Rc::new(ElementAccessExpression { span, target: Some(Self::arguments_name(span)), indices: vec![Self::int_literal(index, span)] }))
    }

    fn int_literal(value: usize, span: Span) -> Expression {
        Expression::LiteralExpression(Rc::new(LiteralExpression { span, literal: TokenKind::IntLiteral, text: value.to_string() }))
    }
}
