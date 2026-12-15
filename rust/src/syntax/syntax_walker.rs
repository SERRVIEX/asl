//! The abstract class is a trait whose two `Visit` overloads are `visit_statement` and
//! `visit_expression`. A Rust override cannot call the trait's default, so what the C#'s base
//! `Visit` does is also a free function, [`walk_statement`] and [`walk_expression`]: an override
//! calls those to keep going down (the C#'s `base.Visit(...)`).

use crate::syntax::expressions::{ArgumentSyntax, Expression};
use crate::syntax::statements::Statement;
use std::rc::Rc;

/// Visits every statement and expression under a node, for passes that look at syntax.
///
/// Override a `visit_*` and call [`walk_statement`] / [`walk_expression`] (the base) to keep going
/// down. Types are not visited: nothing written in a type names a variable.
pub trait SyntaxWalker {
    /// Visits a statement and everything in it.
    ///
    /// * `statement` - The statement, or None.
    fn visit_statement(&mut self, statement: Option<&Statement>) {
        walk_statement(self, statement);
    }

    /// Visits an expression and everything in it.
    ///
    /// * `expression` - The expression, or None.
    fn visit_expression(&mut self, expression: Option<&Expression>) {
        walk_expression(self, expression);
    }
}

/// What [`SyntaxWalker::visit_statement`] does unless overridden: visits what is in the statement.
pub fn walk_statement<W: SyntaxWalker + ?Sized>(walker: &mut W, statement: Option<&Statement>) {
    let Some(statement) = statement else { return };
    match statement {
        Statement::BlockStatement(block) => visit_statements(walker, &block.statements),
        Statement::LocalDeclarationStatement(declaration) => {
            for declarator in &declaration.declarators {
                walker.visit_expression(declarator.initializer.as_ref());
            }
        }
        Statement::ExpressionStatement(expression) => walker.visit_expression(expression.expression.as_ref()),
        Statement::IfStatement(branch) => {
            walker.visit_expression(branch.condition.as_ref());
            walker.visit_statement(branch.then_branch.as_ref());
            walker.visit_statement(branch.else_branch.as_ref());
        }
        Statement::WhileStatement(r#loop) => {
            walker.visit_expression(r#loop.condition.as_ref());
            walker.visit_statement(r#loop.body.as_ref());
        }
        Statement::DoWhileStatement(r#loop) => {
            walker.visit_statement(r#loop.body.as_ref());
            walker.visit_expression(r#loop.condition.as_ref());
        }
        Statement::ForStatement(r#loop) => {
            walker.visit_statement(r#loop.initializer.as_ref());
            walker.visit_expression(r#loop.condition.as_ref());
            visit_expressions(walker, &r#loop.increments);
            walker.visit_statement(r#loop.body.as_ref());
        }
        Statement::ForeachStatement(r#loop) => {
            walker.visit_expression(r#loop.collection.as_ref());
            walker.visit_statement(r#loop.body.as_ref());
        }
        Statement::SwitchStatement(selection) => {
            walker.visit_expression(selection.value.as_ref());
            for section in &selection.sections {
                visit_expressions(walker, &section.labels);
                visit_statements(walker, &section.statements);
            }
        }
        Statement::ReturnStatement(returned) => walker.visit_expression(returned.value.as_ref()),
        Statement::YieldReturnStatement(yielded) => walker.visit_expression(yielded.value.as_ref()),
        Statement::ThrowStatement(thrown) => walker.visit_expression(thrown.value.as_ref()),
        Statement::TryStatement(attempt) => {
            visit_block(walker, attempt.body.as_ref());
            for clause in &attempt.catches {
                visit_block(walker, clause.body.as_ref());
            }

            visit_block(walker, attempt.finally_block.as_ref());
        }
        Statement::UsingStatement(held) => {
            walker.visit_expression(held.resource.as_ref());
            walker.visit_statement(held.body.as_ref());
        }
        _ => {}
    }
}

/// What [`SyntaxWalker::visit_expression`] does unless overridden: visits what is in the expression.
pub fn walk_expression<W: SyntaxWalker + ?Sized>(walker: &mut W, expression: Option<&Expression>) {
    let Some(expression) = expression else { return };
    match expression {
        Expression::ParenthesizedExpression(parenthesized) => walker.visit_expression(parenthesized.inner.as_ref()),
        Expression::MemberAccessExpression(member) => walker.visit_expression(member.target.as_ref()),
        Expression::ElementAccessExpression(element) => {
            walker.visit_expression(element.target.as_ref());
            visit_expressions(walker, &element.indices);
        }
        Expression::InvocationExpression(invocation) => {
            walker.visit_expression(invocation.target.as_ref());
            visit_arguments(walker, &invocation.arguments);
        }
        Expression::ObjectCreationExpression(creation) => {
            visit_arguments(walker, &creation.arguments);
            visit_expressions(walker, &creation.initializers);
        }
        Expression::ArrayCreationExpression(array) => {
            walker.visit_expression(array.length.as_ref());
            visit_expressions(walker, &array.elements);
        }
        Expression::CastExpression(cast) => walker.visit_expression(cast.operand.as_ref()),
        Expression::UnaryExpression(unary) => walker.visit_expression(unary.operand.as_ref()),
        Expression::PostfixExpression(postfix) => walker.visit_expression(postfix.operand.as_ref()),
        Expression::BinaryExpression(binary) => {
            walker.visit_expression(binary.left.as_ref());
            walker.visit_expression(binary.right.as_ref());
        }
        Expression::ConditionalExpression(conditional) => {
            walker.visit_expression(conditional.condition.as_ref());
            walker.visit_expression(conditional.when_true.as_ref());
            walker.visit_expression(conditional.when_false.as_ref());
        }
        Expression::AssignmentExpression(assignment) => {
            walker.visit_expression(assignment.target.as_ref());
            walker.visit_expression(assignment.value.as_ref());
        }
        Expression::AwaitExpression(awaited) => walker.visit_expression(awaited.operand.as_ref()),
        Expression::TypeTestExpression(test) => walker.visit_expression(test.operand.as_ref()),
        Expression::TypeCastExpression(cast) => walker.visit_expression(cast.operand.as_ref()),
        Expression::AnonymousMethodExpression(anonymous) => visit_block(walker, anonymous.body.as_ref()),
        Expression::SwitchExpression(selection) => {
            walker.visit_expression(selection.value.as_ref());
            for arm in &selection.arms {
                walker.visit_expression(arm.condition.as_ref());
                walker.visit_expression(arm.result.as_ref());
            }
        }
        Expression::ConditionalAccessExpression(conditional) => {
            walker.visit_expression(conditional.target.as_ref());
            walker.visit_expression(conditional.access.as_ref());
        }
        Expression::DestructuredExpression(destructured) => {
            walker.visit_expression(destructured.source.as_ref());
            walker.visit_expression(destructured.default.as_ref());
        }
        Expression::ObjectLiteralExpression(json) => {
            for member in &json.members {
                walker.visit_expression(member.computed_key.as_ref());
                walker.visit_expression(member.value.as_ref());
            }
        }
        Expression::ArrayLiteralExpression(json) => visit_expressions(walker, &json.elements),
        _ => {}
    }
}

// A block held on its own (a body, a catch, a finally) is a statement to visit
fn visit_block<W: SyntaxWalker + ?Sized>(walker: &mut W, block: Option<&Rc<crate::syntax::statements::BlockStatement>>) {
    if let Some(block) = block {
        walker.visit_statement(Some(&Statement::BlockStatement(block.clone())));
    }
}

fn visit_statements<W: SyntaxWalker + ?Sized>(walker: &mut W, statements: &[Statement]) {
    for statement in statements {
        walker.visit_statement(Some(statement));
    }
}

fn visit_expressions<W: SyntaxWalker + ?Sized>(walker: &mut W, expressions: &[Expression]) {
    for expression in expressions {
        walker.visit_expression(Some(expression));
    }
}

fn visit_arguments<W: SyntaxWalker + ?Sized>(walker: &mut W, arguments: &[Rc<ArgumentSyntax>]) {
    for argument in arguments {
        walker.visit_expression(argument.value.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::expressions::{BinaryExpression, NameExpression};
    use crate::syntax::statements::{BlockStatement, ExpressionStatement, ReturnStatement};

    struct Names(Vec<String>);

    impl SyntaxWalker for Names {
        fn visit_expression(&mut self, expression: Option<&Expression>) {
            if let Some(Expression::NameExpression(name)) = expression {
                self.0.push(name.name.clone());
            }

            walk_expression(self, expression);
        }
    }

    fn name(text: &str) -> Expression {
        NameExpression { name: text.into(), ..NameExpression::new() }.into()
    }

    #[test]
    fn a_walker_reaches_every_expression_and_keeps_going_down() {
        let sum: Expression = BinaryExpression { left: Some(name("a")), right: Some(name("b")), ..BinaryExpression::new() }.into();
        let block: Statement = BlockStatement {
            statements: vec![
                ExpressionStatement { expression: Some(sum), ..ExpressionStatement::new() }.into(),
                ReturnStatement { value: Some(name("c")), ..ReturnStatement::new() }.into(),
            ],
            ..BlockStatement::new()
        }
        .into();

        let mut names = Names(Vec::new());
        names.visit_statement(Some(&block));
        assert_eq!(names.0, ["a", "b", "c"]);
    }
}
