use std::collections::HashSet;
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::syntax::expressions::Expression;
use crate::syntax::node::ParameterMode;
use crate::syntax::statements::{BlockStatement, Statement};
use crate::syntax::syntax_walker::{walk_expression, walk_statement, SyntaxWalker};

/// What [`SharedVariables::in`] finds in a body.
#[derive(Default)]
pub(crate) struct SharedNames {
    /// The names written.
    pub written: HashSet<String>,

    /// The names only changed inside.
    pub changed: HashSet<String>,
}

/// The names in a body that an anonymous function shares with what made it.
///
/// A name an anonymous function uses without declaring it, and that something writes — the function
/// or the body around it. Such a variable cannot be copied into the function, as one only read is: a
/// write on either side has to be seen on the other. The binder keeps each in a
/// `Captured<T>` instead, which both sides hold.
///
/// By name, from the syntax, before anything is bound, because the write may come after the function.
/// A name that happens to match in two places is shared in both, which costs one small object and is
/// never wrong.
///
/// One only changed inside (`at.x = 1`, `at.move()`) is shared when it is a struct, whose values are the
/// variable's own; an object is the same one on both sides however it is held.
pub(crate) struct SharedVariables {
    written: HashSet<String>,
    changed: HashSet<String>,
    captured: HashSet<String>,
    declared_by_function: Vec<HashSet<String>>,
}

impl SharedVariables {
    /// The shared names in a body.
    ///
    /// * `body` - The body.
    ///
    /// Returns the names written, and those only changed inside: shared when they are structs.
    pub fn r#in(body: Option<&Rc<BlockStatement>>) -> SharedNames {
        let mut scan = SharedVariables {
            written: HashSet::new(),
            changed: HashSet::new(),
            captured: HashSet::new(),
            declared_by_function: Vec::new(),
        };
        let statement = body.map(|b| Statement::BlockStatement(b.clone()));
        scan.visit_statement(statement.as_ref());
        let captured = scan.captured;
        scan.written.retain(|name| captured.contains(name));
        scan.changed.retain(|name| captured.contains(name));
        SharedNames { written: scan.written, changed: scan.changed }
    }

    // What an expression writes: the name itself, or something in what it names
    fn write(&mut self, target: Option<&Expression>) {
        if let Some(Expression::NameExpression(name)) = target {
            self.written.insert(name.name.clone());
        } else if let Some(root) = Self::root_of(target) {
            self.changed.insert(root);
        }
    }

    // The name at the start of `name.field[0].field`
    fn root_of(expression: Option<&Expression>) -> Option<String> {
        match expression? {
            Expression::NameExpression(name) => Some(name.name.clone()),
            Expression::MemberAccessExpression(member) => Self::root_of(member.target.as_ref()),
            Expression::ElementAccessExpression(element) => Self::root_of(element.target.as_ref()),
            Expression::ParenthesizedExpression(inner) => Self::root_of(inner.inner.as_ref()),
            _ => None,
        }
    }
}

impl SyntaxWalker for SharedVariables {
    fn visit_expression(&mut self, expression: Option<&Expression>) {
        match expression {
            Some(Expression::NameExpression(name))
                if self.declared_by_function.last().is_some_and(|declared| !declared.contains(&name.name)) =>
            {
                self.captured.insert(name.name.clone());
            }

            Some(Expression::AssignmentExpression(assignment)) => {
                self.write(assignment.target.as_ref());
            }

            Some(Expression::UnaryExpression(unary)) if matches!(unary.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) => {
                self.write(unary.operand.as_ref());
            }

            Some(Expression::PostfixExpression(postfix))
                if matches!(postfix.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) =>
            {
                self.write(postfix.operand.as_ref());
            }

            Some(Expression::InvocationExpression(invocation)) => {
                // (A method may change the struct it is called on)
                if let Some(Expression::MemberAccessExpression(called)) = &invocation.target {
                    self.changed.extend(Self::root_of(called.target.as_ref()));
                }
                for argument in &invocation.arguments {
                    if matches!(argument.mode, ParameterMode::Ref | ParameterMode::Out) {
                        self.write(argument.value.as_ref());
                    }
                }
            }

            Some(Expression::AnonymousMethodExpression(anonymous)) => {
                // What it declares is its own; everything else it names is the enclosing body's
                let mut declared: HashSet<String> = anonymous.parameters.iter().map(|p| p.name.clone()).collect();
                Declarations::into(&mut declared, anonymous.body.as_ref());
                self.declared_by_function.push(declared);
                walk_expression(self, expression);
                self.declared_by_function.pop();
                return;
            }

            _ => {}
        }

        walk_expression(self, expression);
    }
}

// The names a function body declares for itself, not counting the functions inside it
struct Declarations<'a> {
    into: &'a mut HashSet<String>,
}

impl<'a> Declarations<'a> {
    fn into(into: &mut HashSet<String>, body: Option<&Rc<BlockStatement>>) {
        let statement = body.map(|b| Statement::BlockStatement(b.clone()));
        Declarations { into }.visit_statement(statement.as_ref());
    }
}

impl<'a> SyntaxWalker for Declarations<'a> {
    fn visit_statement(&mut self, statement: Option<&Statement>) {
        match statement {
            Some(Statement::LocalDeclarationStatement(declaration)) => {
                self.into.extend(declaration.declarators.iter().map(|d| d.name.clone()));
            }
            Some(Statement::ForeachStatement(r#loop)) => {
                self.into.extend(r#loop.names.iter().map(|d| d.name.clone()));
            }
            Some(Statement::UsingStatement(held)) if held.declares => {
                self.into.insert(held.name.clone());
            }
            Some(Statement::TryStatement(attempt)) => {
                self.into.extend(attempt.catches.iter().filter(|c| !c.name.is_empty()).map(|c| c.name.clone()));
            }
            _ => {}
        }

        walk_statement(self, statement);
    }

    fn visit_expression(&mut self, expression: Option<&Expression>) {
        if !matches!(expression, Some(Expression::AnonymousMethodExpression(_))) {
            walk_expression(self, expression);
        }
    }
}
