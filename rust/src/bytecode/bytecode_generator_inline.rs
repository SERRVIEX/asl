//! `@Inline`: a call to a method marked with it is its answer, pasted where the call is. Its receiver and each
//! argument are evaluated once, in the order written, into locals of their own; the method's one `return` expression
//! is then generated in the caller, its parameters those locals and its `self` the receiver. No frame is made, and
//! what is pasted may branch (a `?:`, a `&&`), which the optimiser's own inlining of small bodies never copies.
//!
//! Refused, and called as any method, where pasting would change what the program means: a virtual, abstract or
//! overriding method, an interface's, a struct's instance method, an async one, a generic one or one of a generic
//! type, one taking `ref`, `out` or the rest, one whose body is more than `return <expression>;`, one whose expression
//! makes a function, reaches `super` or awaits, and one that reaches itself while it is being pasted.

use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::BytecodeOperand;
use super::place::Place;
use crate::semantics::bound_tree::{BoundCall, BoundExpression, BoundStatement};
use crate::semantics::symbol::{AggregateKind, Symbol, SymbolKind};
use crate::syntax::expressions::Expression;
use crate::syntax::node::{Modifier, ParameterMode};
use crate::syntax::statements::Statement;
use crate::syntax::syntax_walker::{walk_expression, SyntaxWalker};

impl BytecodeGenerator<'_> {
    /// A call to an `@Inline` method, pasted: its answer; None when the method cannot be pasted.
    pub(crate) fn try_inline(&mut self, call: &BoundCall) -> Option<BytecodeOperand> {
        let expression = self.inlined_answer(call)?;
        let method = call.method();
        let target = call.target();
        let receiver = target.as_ref().map(|target| self.generate_expression(Some(target)));
        let arguments = call.arguments();
        let parameters = method.parameters();
        for (parameter, argument) in parameters.iter().zip(arguments.iter()) {
            let parameter_type = parameter.r#type();
            let slot_type = self.type_of(Some(&parameter_type));
            let slot = self.builder.emit_alloca(slot_type);
            let value = self.generate_expression(Some(&argument.value));
            self.builder.store_to(&Place::of_slot(slot.clone()), value, Some(&parameter_type));
            self.parameter_slots.insert(parameter.clone(), slot);
        }

        self.inlining.insert(method.clone());
        if let Some(receiver) = &receiver {
            self.inlined_self.push(receiver.clone());
        }

        let answer = self.generate_expression(Some(&expression));

        if receiver.is_some() {
            self.inlined_self.pop();
        }

        self.inlining.remove(&method);
        for parameter in &parameters {
            self.parameter_slots.remove(parameter);
        }

        Some(answer)
    }

    // What an `@Inline` method answers, bound; None when the call cannot be pasted
    fn inlined_answer(&self, call: &BoundCall) -> Option<BoundExpression> {
        let method = call.method();
        let dispatched = Modifier::Abstract | Modifier::Virtual | Modifier::Override | Modifier::Extern | Modifier::Async;
        if !method.has_attribute("Inline")
            || self.inlining.contains(&method)
            || !(method.modifiers() & dispatched).is_none()
            || method.kind() != SymbolKind::Method
            || !method.type_parameters().is_empty()
            || method.instantiated_from().is_some()
            || !call.method_type_arguments().is_empty()
            || matches!(call.target(), Some(BoundExpression::Super(_)))
            || call.target().is_none() != method.is_static()
            || call.arguments().len() != method.parameters().len()
        {
            return None;
        }

        let Some(Symbol::Type(owner)) = method.container() else {
            return None;
        };

        match owner.aggregate_kind() {
            AggregateKind::Class => {}
            AggregateKind::Struct if method.is_static() => {}
            _ => return None,
        }

        if !owner.type_parameters().is_empty() {
            return None;
        }

        let by_value = method
            .parameters()
            .iter()
            .zip(call.arguments().iter())
            .all(|(parameter, argument)| parameter.mode() == ParameterMode::Value && !parameter.is_varargs() && argument.mode == ParameterMode::Value);
        if !by_value {
            return None;
        }

        let body = method.body()?;
        let [Statement::ReturnStatement(written)] = body.statements.as_slice() else {
            return None;
        };

        let written = written.value.as_ref()?;
        if Refusals::any_in(written) {
            return None;
        }

        let bound = self.compilation.body_of(&method)?;
        let statements = bound.statements();
        let [BoundStatement::Return(answer)] = statements.as_slice() else {
            return None;
        };

        answer.value()
    }
}

// What an answer may not hold to be pasted: a function made in it (its closure belongs to the method), `super`, an await
struct Refusals {
    found: bool,
}

impl Refusals {
    fn any_in(expression: &Expression) -> bool {
        let mut walker = Refusals { found: false };
        walker.visit_expression(Some(expression));
        walker.found
    }
}

impl SyntaxWalker for Refusals {
    fn visit_expression(&mut self, expression: Option<&Expression>) {
        if matches!(
            expression,
            Some(Expression::AnonymousMethodExpression(_) | Expression::SuperExpression(_) | Expression::AwaitExpression(_))
        ) {
            self.found = true;
            return;
        }

        walk_expression(self, expression);
    }
}
