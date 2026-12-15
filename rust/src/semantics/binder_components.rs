use std::collections::{HashMap, HashSet};

use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, Binder};
use crate::semantics::binder_overloads::GivenProp;
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{LocalSymbol, MethodSymbol, Symbol};
use crate::source::Span;
use crate::syntax::expressions::InvocationExpression;
use crate::syntax::node::ParameterMode;

impl Binder {
    pub(crate) fn keep_component_props(&mut self, bound: BoundExpression, written: &InvocationExpression) -> BoundExpression {
        let BoundExpression::Call(r#use) = &bound else {
            return bound;
        };
        let use_arguments_given = r#use.arguments();
        let make = match use_arguments_given.as_slice() {
            [_, _, third] => match &third.value {
                BoundExpression::AnonymousMethod(make) => make.clone(),
                _ => return bound,
            },
            _ => return bound,
        };
        let Some(render) = make.returns().first().and_then(|r| r.value()) else {
            return bound;
        };
        let Some(tag) = r#use.r#type().as_aggregate() else {
            return bound;
        };
        if render.is_error() {
            return bound;
        }
        let tag_type: ASLType = tag.clone().into();
        let method: Option<MethodSymbol> = match &render {
            BoundExpression::Call(call) => Some(call.method()),
            BoundExpression::DelegateCall(call) => Some(call.invoke()),
            _ => None,
        };
        let Some(method) = method else {
            return bound;
        };

        let mut before: Vec<BoundExpression> = Vec::new();
        let mut props: Vec<(String, BoundExpression)> = Vec::new();
        let mut arguments: Vec<BoundArgument> = match &render {
            BoundExpression::Call(direct) => direct.arguments(),
            BoundExpression::DelegateCall(call) => call.arguments(),
            _ => unreachable!(),
        };
        let mut use_arguments: Vec<BoundArgument> = r#use.arguments();
        let mut kept: HashSet<i32> = HashSet::new();

        let hold = |binder: &mut Binder, before: &mut Vec<BoundExpression>, value: BoundExpression, capture: bool| -> BoundExpression {
            let name = format!("prop${}", binder.component_values);
            binder.component_values += 1;
            let local: LocalSymbol = binder.declare_local(&name, value.r#type(), value.span(), true, false);
            local.set_is_assigned(true);
            let read: BoundExpression = bound!(BoundLocal {
                set_local: local.clone(),
                set_type: value.r#type(),
                set_span: value.span(),
                set_category: ValueCategory::Variable,
            })
            .into();
            before.push(bound!(BoundAssignment { set_target: read.clone(), set_type: value.r#type(), set_span: value.span(), set_value: value.clone() }).into());
            if capture {
                binder.capture_into(&make, &Symbol::Local(local), &value.r#type(), value.span());
            }
            read
        };

        // A component held in a value: the function, kept with the tag too (memo knows a component by it)
        let mut source: Option<BoundExpression> = None;
        match &render {
            BoundExpression::Call(instance) => {
                if let Some(target) = instance.target() {
                    let held = hold(self, &mut before, target, true);
                    instance.set_target(Some(held));
                }
            }
            BoundExpression::DelegateCall(function) => {
                let held = hold(self, &mut before, function.target(), true);
                function.set_target(held.clone());
                source = Some(held);
            }
            _ => {}
        }

        // The props live in the tag alone: the call reads each from the tag rendering (Components.prop(name)), as React
        // renders a function component from its element's props, so memo compares them and cloneElement replaces them
        let holder = r#use.method().container().and_then(|c| c.as_type().cloned()).expect("a component's holder");
        let read_prop: MethodSymbol =
            holder.members().iter().filter_map(|m| m.as_method().cloned()).find(|m| m.name() == "prop" && m.is_static()).expect("Components.prop");
        let read = |binder: &mut Binder, name: &str, r#type: &ASLType, span: Span| -> BoundExpression {
            let call: BoundExpression = bound!(BoundCall {
                set_method: read_prop.clone(),
                set_type: binder.types.any(),
                set_span: span,
                set_arguments: vec![BoundArgument::new(
                    bound!(BoundLiteral { set_type: binder.types.string(), set_text_value: name.into(), set_span: span }).into(),
                    ParameterMode::Value,
                )],
            })
            .into();
            binder.convert(call, r#type, span)
        };

        // Evaluate the written props and key once, in source order, before the deferred render: the props the call was
        // given, written or spread, and those its `...rest` took (each a field of the rest it is rebuilt with)
        let mut key_at: i32 = written.arguments.iter().position(|a| a.name == "key" && a.label.is_empty()).map_or(-1, |i| i as i32);
        let hold_key = |binder: &mut Binder, before: &mut Vec<BoundExpression>, use_arguments: &mut Vec<BoundArgument>, key_at: &mut i32| {
            let held = hold(binder, before, use_arguments[1].value.clone(), false);
            use_arguments[1] = BoundArgument::new(held, ParameterMode::Value);
            *key_at = -1;
        };

        let given_props: Vec<GivenProp> = arguments.first().and_then(|first| self.given_props.get(first).cloned()).unwrap_or_default();
        let mut rests: Vec<(i32, Vec<(String, BoundExpression)>)> = Vec::new();
        let mut rest_index: HashMap<i32, usize> = HashMap::new();
        for given in given_props {
            if key_at >= 0 && given.order >= key_at {
                hold_key(self, &mut before, &mut use_arguments, &mut key_at);
            }
            let value = hold(self, &mut before, given.value.clone(), false);
            props.push((given.prop.clone(), value));
            if given.parameter >= 0 {
                if !kept.insert(given.parameter) {
                    continue;
                }
                let at = given.parameter as usize;
                let made = read(self, &given.prop, &given.value.r#type(), given.value.span());
                arguments[at] = BoundArgument::new(made, arguments[at].mode);
            } else {
                let made = read(self, &given.prop, &given.value.r#type(), given.value.span());
                let at = *rest_index.entry(given.rest_of).or_insert_with(|| {
                    rests.push((given.rest_of, Vec::new()));
                    rests.len() - 1
                });
                rests[at].1.push((given.prop.clone(), made));
            }
        }

        if key_at >= 0 {
            hold_key(self, &mut before, &mut use_arguments, &mut key_at);
        }

        let parameters = method.parameters();
        for (rest, members) in rests {
            let literal: BoundExpression = bound!(BoundObjectLiteral { set_members: members, set_type: self.types.any(), set_span: bound.span() }).into();
            let made = self.convert(literal, &parameters[rest as usize].r#type(), bound.span());
            arguments[rest as usize] = BoundArgument::new(made, ParameterMode::Value);
        }

        match &render {
            BoundExpression::Call(named) => named.set_arguments(arguments),
            BoundExpression::DelegateCall(call) => call.set_arguments(arguments),
            _ => {}
        }
        r#use.set_arguments(use_arguments);
        let tag_methods: Vec<MethodSymbol> = tag.definition().members().iter().filter_map(|m| m.as_method().cloned()).collect();
        let prop = tag_methods.iter().find(|m| m.name() == "prop").cloned().expect("a tag's prop");
        let is_component = tag_methods.iter().find(|m| m.name() == "isComponent").cloned().expect("a tag's isComponent");
        let receiver = bound!(BoundConditionalReceiver { set_type: tag_type.clone(), set_span: bound.span() });
        let mut filled: BoundExpression = receiver.clone().into();
        if let Some(source) = source {
            let from = tag_methods.iter().find(|m| m.name() == "from").cloned().expect("a tag's from");
            let any = self.types.any();
            let given = self.convert(source, &any, bound.span());
            filled = bound!(BoundCall {
                set_target: Some(filled),
                set_method: from,
                set_type: tag_type.clone(),
                set_span: bound.span(),
                set_arguments: vec![BoundArgument::new(given, ParameterMode::Value)],
            })
            .into();
        }
        for (name, value) in props {
            let any = self.types.any();
            let span = value.span();
            let given = self.convert(value, &any, span);
            filled = bound!(BoundCall {
                set_target: Some(filled),
                set_method: prop.clone(),
                set_type: tag_type.clone(),
                set_span: span,
                set_arguments: vec![
                    BoundArgument::new(bound!(BoundLiteral { set_type: self.types.string(), set_text_value: name }).into(), ParameterMode::Value),
                    BoundArgument::new(given, ParameterMode::Value),
                ],
            })
            .into();
        }

        let locals: Vec<LocalSymbol> = before
            .iter()
            .filter_map(|b| match b {
                BoundExpression::Assignment(a) => match a.target() {
                    BoundExpression::Local(l) => Some(l.local()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let receiver_value: BoundExpression = receiver.clone().into();
        bound!(BoundSequence {
            set_locals: locals,
            set_before: before,
            set_type: tag_type.clone(),
            set_span: bound.span(),
            set_value: bound!(BoundInitializedCreation {
                set_creation: bound.clone(),
                set_receiver: receiver,
                set_type: tag_type.clone(),
                set_span: bound.span(),
                set_actions: vec![bound!(BoundConditional {
                    set_condition: bound!(BoundBinary {
                        set_operator: TokenKind::AmpersandAmpersand,
                        set_type: self.types.bool(),
                        set_left: bound!(BoundBinary {
                            set_operator: TokenKind::BangEqual,
                            set_type: self.types.bool(),
                            set_left: receiver_value.clone(),
                            set_right: bound!(BoundLiteral { set_type: tag_type.clone(), set_is_null: true }).into(),
                        })
                        .into(),
                        set_right: bound!(BoundCall { set_target: Some(receiver_value.clone()), set_method: is_component, set_type: self.types.bool() }).into(),
                    })
                    .into(),
                    set_when_true: filled,
                    set_when_false: receiver_value,
                    set_type: tag_type,
                })
                .into()],
            })
            .into(),
        })
        .into()
    }
}
