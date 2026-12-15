use std::collections::HashMap;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{AggregateKind, LocalSymbol, MethodSymbol, TypeParameterSymbol};
use crate::source::Span;
use crate::syntax::node::ParameterMode;

/// The boxed calling convention, expressed with the same conversions and calls as typed source.
impl Binder {
    pub(crate) fn dynamic_entry(
        &mut self,
        method: &MethodSymbol,
        owner: &ASLType,
        receiver_type: &ASLType,
        entry: &MethodSymbol,
        substitution: &HashMap<TypeParameterSymbol, ASLType>,
    ) -> BoundBlock {
        let types = self.types.clone();
        let concrete = |r#type: &ASLType| -> ASLType { types.substitute_method(r#type, substitution) };
        let entry_parameters = entry.parameters();
        let receiver: BoundExpression = bound!(BoundParameter { set_parameter: entry_parameters[0].clone(), set_type: self.types.any() }).into();
        let given: BoundExpression =
            bound!(BoundParameter { set_parameter: entry_parameters[1].clone(), set_type: self.types.array(&self.types.any(), 1).into() }).into();
        let count: BoundExpression = bound!(BoundArrayLength { set_target: given.clone(), set_type: self.types.int() }).into();
        let mut statements: Vec<BoundStatement> = Vec::new();
        let mut arguments: Vec<BoundArgument> = Vec::new();
        let number = |binder: &Binder, n: i64| -> BoundExpression { bound!(BoundLiteral { set_type: binder.types.int(), set_int_value: n }).into() };
        let binary = |a: BoundExpression, op: TokenKind, b: BoundExpression, r#type: ASLType| -> BoundExpression {
            bound!(BoundBinary { set_left: a, set_operator: op, set_right: b, set_type: r#type }).into()
        };
        let at = |array: BoundExpression, index: BoundExpression, r#type: ASLType| -> BoundExpression {
            bound!(BoundElementAccess { set_target: array, set_indices: vec![index], set_type: r#type, set_category: ValueCategory::Variable }).into()
        };
        let local = |statements: &mut Vec<BoundStatement>, name: &str, r#type: ASLType, initial: BoundExpression| -> BoundExpression {
            let symbol = LocalSymbol::new(name, r#type.clone());
            let declaration = BoundLocalDeclaration::new();
            declaration.declarations_mut().push(BoundDeclarator::new(symbol.clone(), Some(initial)));
            statements.push(declaration.into());
            bound!(BoundLocal { set_local: symbol, set_type: r#type, set_category: ValueCategory::Variable }).into()
        };

        let parameters = method.parameters();
        for (i, parameter) in parameters.iter().enumerate() {
            let i = i as i64;
            let r#type = concrete(&parameter.r#type());
            let present = binary(count.clone(), TokenKind::Greater, number(self, i), self.types.bool());
            if let (true, Some(array)) = (parameter.is_varargs(), r#type.as_array()) {
                let length: BoundExpression = bound!(BoundConditional {
                    set_condition: present.clone(),
                    set_when_true: binary(count.clone(), TokenKind::Minus, number(self, i), self.types.int()),
                    set_when_false: number(self, 0),
                    set_type: self.types.int(),
                })
                .into();
                let rest = local(
                    &mut statements,
                    "rest",
                    r#type.clone(),
                    bound!(BoundArrayCreation { set_element_type: array.element(), set_length: Some(length), set_type: r#type.clone() }).into(),
                );
                let index = local(&mut statements, "index", self.types.int(), number(self, 0));
                let rest_length: BoundExpression = bound!(BoundArrayLength { set_target: rest.clone(), set_type: self.types.int() }).into();
                let item = at(given.clone(), binary(index.clone(), TokenKind::Plus, number(self, i), self.types.int()), self.types.any());
                let item = self.convert(item, &array.element(), Span::default());
                statements.push(
                    bound!(BoundFor {
                        set_condition: Some(binary(index.clone(), TokenKind::Less, rest_length, self.types.bool())),
                        set_increments: vec![bound!(BoundAssignment {
                            set_target: index.clone(),
                            set_value: binary(index.clone(), TokenKind::Plus, number(self, 1), self.types.int()),
                            set_type: self.types.int(),
                        })
                        .into()],
                        set_body: bound!(BoundExpressionStatement {
                            set_expression: bound!(BoundAssignment {
                                set_target: at(rest.clone(), index.clone(), array.element()),
                                set_value: item,
                                set_type: array.element(),
                            })
                            .into(),
                        })
                        .into(),
                    })
                    .into(),
                );
                arguments.push(BoundArgument::new(rest, ParameterMode::Value));
                continue;
            }

            let fallback = match parameter.default_value() {
                Some(value) => {
                    let written = self.bind_expression(Some(&value));
                    self.convert(written, &r#type, value.span())
                }
                None => {
                    let null: BoundExpression = bound!(BoundLiteral { set_type: self.types.any(), set_is_null: true }).into();
                    self.convert(null, &r#type, Span::default())
                }
            };
            let item = at(given.clone(), number(self, i), self.types.any());
            let item = self.convert(item, &r#type, Span::default());
            arguments.push(BoundArgument::new(
                bound!(BoundConditional { set_condition: present, set_when_true: item, set_when_false: fallback, set_type: r#type }).into(),
                ParameterMode::Value,
            ));
        }

        let returns = concrete(&method.return_type());
        let call: BoundExpression = if owner.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Delegate) {
            let target = self.convert(receiver.clone(), owner, Span::default());
            bound!(BoundDelegateCall { set_target: target, set_invoke: method.clone(), set_arguments: arguments, set_type: returns.clone() }).into()
        } else {
            let target = if method.is_static() {
                None
            } else {
                let received = self.convert(receiver.clone(), receiver_type, Span::default());
                Some(self.convert(received, owner, Span::default()))
            };
            bound!(BoundCall {
                set_method: method.clone(),
                set_target: target,
                set_static_owner: if method.is_static() { Some(owner.clone()) } else { None },
                set_method_type_arguments: method.type_parameters().iter().map(|p| substitution.get(p).cloned().unwrap_or_else(|| self.types.any())).collect(),
                set_arguments: arguments,
                set_type: returns.clone(),
            })
            .into()
        };
        if returns.is_void() {
            statements.push(bound!(BoundExpressionStatement { set_expression: call.clone() }).into());
        }
        let value = if returns.is_void() {
            bound!(BoundLiteral { set_type: self.types.any(), set_is_null: true }).into()
        } else {
            let any = self.types.any();
            self.convert(call, &any, Span::default())
        };
        statements.push(bound!(BoundReturn { set_value: Some(value) }).into());
        bound!(BoundBlock { set_statements: statements })
    }

    pub(crate) fn dynamic_delegate(&mut self, entry: &MethodSymbol) -> BoundBlock {
        let callee: BoundExpression = bound!(BoundSelf { set_type: self.types.any() }).into();
        let given: Vec<BoundExpression> =
            entry.parameters().iter().map(|p| bound!(BoundParameter { set_parameter: p.clone(), set_type: p.r#type() }).into()).collect();
        let call = self.invoke_dynamic_values(callee, given, "invoke", Span::default());
        let returns = entry.return_type();
        let statements: Vec<BoundStatement> = if returns.is_void() {
            vec![bound!(BoundExpressionStatement { set_expression: call }).into(), BoundReturn::new().into()]
        } else {
            vec![bound!(BoundReturn { set_value: Some(self.convert(call, &returns, Span::default())) }).into()]
        };
        bound!(BoundBlock { set_statements: statements })
    }
}
