use crate::semantics::binder::Binder;
use crate::semantics::bound_tree::*;
use crate::semantics::symbol::ParameterSymbol;
use crate::syntax::node::ParameterMode;
use crate::syntax::statements::{BlockStatement, Statement};

/// What control reaches, and what it has done by the time it leaves.
///
/// Every question here is answered **conservatively in the direction that matters**: it says yes
/// only when it can see the fact on every path, so a shape it cannot follow is reported rather than a
/// real mistake being missed. A compiler that guessed the other way would let a method fall off the
/// end without returning.
impl Binder {
    /// Whether a body contains a `yield`, asked of the syntax before binding starts.
    ///
    /// Everything about an iterator — what `return` means, what a yielded value converts to —
    /// depends on the answer, and none of it can wait until the body has been read.
    pub(crate) fn contains_yield(statement: Option<&Statement>) -> bool {
        let Some(statement) = statement else {
            return false;
        };
        match statement {
            Statement::YieldReturnStatement(_) | Statement::YieldBreakStatement(_) => true,
            Statement::BlockStatement(block) => Self::block_contains_yield(Some(block)),
            Statement::IfStatement(branch) => Self::contains_yield(branch.then_branch.as_ref()) || Self::contains_yield(branch.else_branch.as_ref()),
            Statement::WhileStatement(r#loop) => Self::contains_yield(r#loop.body.as_ref()),
            Statement::DoWhileStatement(r#loop) => Self::contains_yield(r#loop.body.as_ref()),
            Statement::ForStatement(r#loop) => Self::contains_yield(r#loop.body.as_ref()),
            Statement::ForeachStatement(r#loop) => Self::contains_yield(r#loop.body.as_ref()),
            Statement::SwitchStatement(selection) => selection.sections.iter().any(|s| s.statements.iter().any(|i| Self::contains_yield(Some(i)))),
            Statement::UsingStatement(held) => Self::contains_yield(held.body.as_ref()),
            Statement::TryStatement(attempt) => {
                Self::block_contains_yield(attempt.body.as_deref())
                    || Self::block_contains_yield(attempt.finally_block.as_deref())
                    || attempt.catches.iter().any(|c| Self::block_contains_yield(c.body.as_deref()))
            }
            _ => false,
        }
    }

    // `contains_yield` of a block (C# passes a `BlockStatement` where a `Statement` is asked for)
    pub(crate) fn block_contains_yield(block: Option<&BlockStatement>) -> bool {
        block.is_some_and(|b| b.statements.iter().any(|s| Self::contains_yield(Some(s))))
    }

    /// Whether every path out of a statement returns or throws.
    pub(crate) fn always_exits(statement: Option<&BoundStatement>) -> bool {
        let Some(statement) = statement else {
            return false;
        };
        match statement {
            BoundStatement::Return(_) | BoundStatement::Throw(_) => true,

            BoundStatement::Block(block) => block.statements().iter().any(|s| Self::always_exits(Some(s))),

            // Both halves must exit, and there must BE both halves — an `if` with no `else` always has a
            // path that falls through.
            BoundStatement::If(branch) => {
                branch.else_branch().is_some() && Self::always_exits(Some(&branch.then_branch())) && Self::always_exits(branch.else_branch().as_ref())
            }

            // Nothing continues past an endless loop, so the code after it is unreachable and the method
            // is complete without it. Otherwise: a `do` body runs at least once, so it decides for the
            // loop, and a `while` may run zero times.
            BoundStatement::While(r#loop) => Self::is_endless_loop(statement) || (r#loop.is_do_while() && Self::always_exits(Some(&r#loop.body()))),

            BoundStatement::For(_) => Self::is_endless_loop(statement),

            BoundStatement::Try(attempt) => {
                Self::always_exits(attempt.finally_block().map(BoundStatement::from).as_ref())
                    || (Self::always_exits(Some(&attempt.body().into())) && attempt.catches().iter().all(|c| Self::always_exits(Some(&c.body.clone().into()))))
            }

            BoundStatement::Switch(selection) => Self::switch_always_exits(selection),

            _ => false,
        }
    }

    pub(crate) fn switch_always_exits(selection: &BoundSwitch) -> bool {
        let mut saw_default = false;

        for section in selection.sections() {
            saw_default |= section.has_default;

            let mut exits = false;
            for inner in &section.statements {
                if Self::always_exits(Some(inner)) {
                    exits = true;
                    break;
                }

                // A `break` leaves the switch and carries on after it.
                if let BoundStatement::Break(_) = inner {
                    return false;
                }
            }

            if !exits {
                return false;
            }
        }

        // Without a default there is a value that matches nothing and falls through.
        saw_default
    }

    /// A loop with no way out but `return` or `throw`.
    ///
    /// `while (true)` or `for (;;)` with no `break` of its own. Control never
    /// continues past one, so everything after it is unreachable — which is what makes
    /// `function f(): int { while (true) { … return 1; } }` a complete function.
    pub(crate) fn is_endless_loop(statement: &BoundStatement) -> bool {
        fn always_true(condition: Option<BoundExpression>) -> bool {
            match condition {
                None => true,
                Some(BoundExpression::Literal(literal)) => literal.bool_value(),
                Some(_) => false,
            }
        }

        match statement {
            BoundStatement::While(r#loop) => always_true(Some(r#loop.condition())) && !Self::contains_own_break(Some(&r#loop.body())),
            BoundStatement::For(r#loop) => always_true(r#loop.condition()) && !Self::contains_own_break(Some(&r#loop.body())),
            _ => false,
        }
    }

    /// A `break` that belongs to **this** construct.
    ///
    /// Nested loops and switches are not entered, because a `break` inside one of those binds to
    /// it instead.
    pub(crate) fn contains_own_break(statement: Option<&BoundStatement>) -> bool {
        let Some(statement) = statement else {
            return false;
        };
        match statement {
            BoundStatement::Break(_) => true,
            BoundStatement::While(_) | BoundStatement::For(_) | BoundStatement::Foreach(_) | BoundStatement::Switch(_) => false,
            BoundStatement::Block(block) => block.statements().iter().any(|s| Self::contains_own_break(Some(s))),
            BoundStatement::If(branch) => Self::contains_own_break(Some(&branch.then_branch())) || Self::contains_own_break(branch.else_branch().as_ref()),
            BoundStatement::Try(attempt) => {
                Self::contains_own_break(Some(&attempt.body().into()))
                    || Self::contains_own_break(attempt.finally_block().map(BoundStatement::from).as_ref())
                    || attempt.catches().iter().any(|c| Self::contains_own_break(Some(&c.body.clone().into())))
            }
            _ => false,
        }
    }

    /// Whether every path through a statement either assigns a parameter or leaves the method.
    pub(crate) fn always_assigns(statement: Option<&BoundStatement>, parameter: &ParameterSymbol) -> bool {
        let Some(statement) = statement else {
            return false;
        };
        match statement {
            BoundStatement::Return(_) | BoundStatement::Throw(_) => true,

            BoundStatement::ExpressionStatement(expression) => Self::assigns_to(Some(&expression.expression()), parameter),

            BoundStatement::Block(block) => block.statements().iter().any(|s| Self::always_assigns(Some(s), parameter)),

            BoundStatement::If(branch) => {
                branch.else_branch().is_some()
                    && Self::always_assigns(Some(&branch.then_branch()), parameter)
                    && Self::always_assigns(branch.else_branch().as_ref(), parameter)
            }

            // A `do` body runs at least once. A `while` may not run at all, so it proves nothing
            // unless the loop never ends — and then nothing after it matters either.
            BoundStatement::While(r#loop) => {
                if r#loop.is_do_while() {
                    Self::always_assigns(Some(&r#loop.body()), parameter)
                } else {
                    Self::is_endless_loop(statement)
                }
            }

            BoundStatement::For(_) => Self::is_endless_loop(statement),

            BoundStatement::Try(attempt) => {
                Self::always_assigns(attempt.finally_block().map(BoundStatement::from).as_ref(), parameter)
                    || (Self::always_assigns(Some(&attempt.body().into()), parameter)
                        && attempt.catches().iter().all(|c| Self::always_assigns(Some(&c.body.clone().into()), parameter)))
            }

            BoundStatement::Switch(selection) => {
                selection.sections().iter().any(|s| s.has_default)
                    && selection.sections().iter().all(|s| s.statements.iter().any(|i| Self::always_assigns(Some(i), parameter)))
            }

            _ => false,
        }
    }

    /// Whether an expression writes to a parameter.
    ///
    /// Directly, or by handing it on as another method's `out` — which is a write, because that
    /// method is under the same obligation.
    pub(crate) fn assigns_to(expression: Option<&BoundExpression>, parameter: &ParameterSymbol) -> bool {
        let Some(expression) = expression else {
            return false;
        };
        match expression {
            BoundExpression::Assignment(assignment) => {
                matches!(assignment.target(), BoundExpression::Parameter(target) if target.parameter() == *parameter)
                    || Self::assigns_to(Some(&assignment.value()), parameter)
            }

            BoundExpression::Call(call) => call.arguments().iter().any(|a| {
                a.mode == ParameterMode::Out && matches!(&a.value, BoundExpression::Parameter(passed) if passed.parameter() == *parameter)
            }),

            BoundExpression::Conversion(conversion) => Self::assigns_to(Some(&conversion.operand()), parameter),

            _ => false,
        }
    }
}
