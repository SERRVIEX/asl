//! C#'s two `InvokeDynamic` overloads are `invoke_dynamic` (an [`ArgumentList`]) and
//! `invoke_dynamic_values` (the values alone).

use crate::diagnostics::DiagId;
use crate::semantics::binder::{bound, Binder};
use crate::semantics::binder_overloads::ArgumentList;
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::{AggregateType, ArrayType, ASLType};
use crate::semantics::symbol::SymbolKind;
use crate::source::Span;
use crate::syntax::expressions::InvocationExpression;
use crate::syntax::node::ParameterMode;

/// What is done to an `any` by calling it, or a method of it: `text.toUpper()`, `item.price()`,
/// `f(1)`, `props.onPress()`.
///
/// Worked out on what it holds when it runs, for every kind of value alike: a member of that name on its runtime type
/// (DynamicCall), or the function it holds (DynamicInvoke). Arguments cross either boundary as an any array.
impl Binder {
    pub(crate) fn bind_dynamic_call(&mut self, syntax: &InvocationExpression, receiver: BoundExpression, name: &str, name_span: Span) -> BoundExpression {
        let arguments = self.bind_arguments(&syntax.arguments);
        if arguments.values.iter().any(|v| v.is_error()) {
            return self.make_error(syntax.span);
        }

        if arguments.names.iter().any(|n| !n.is_empty()) || arguments.modes.iter().any(|m| *m != ParameterMode::Value) {
            self.report(DiagId::NoMatchingOverload, name_span, format!("'{}' on an 'any' takes its arguments by position, and by value", name));
            return self.make_error(syntax.span);
        }

        let given = self.any_array(arguments.values.clone(), syntax.span);
        bound!(BoundDynamicMethodCall {
            set_target: receiver,
            set_name: name.to_string(),
            set_arguments: given,
            set_type: self.types.any(),
            set_span: syntax.span,
        })
        .into()
    }

    // `f(1)` with `f` an `any`: the function it holds, called when it runs
    pub(crate) fn invoke_dynamic(&mut self, callee: BoundExpression, arguments: &ArgumentList, name: &str, span: Span) -> BoundExpression {
        if arguments.values.iter().any(|v| v.is_error()) {
            return self.make_error(span);
        }

        if arguments.names.iter().any(|n| !n.is_empty()) || arguments.modes.iter().any(|m| *m != ParameterMode::Value) {
            self.report(DiagId::NoMatchingOverload, span, format!("'{}' is an 'any', and takes its arguments by position, and by value", name));
            return self.make_error(span);
        }

        self.invoke_dynamic_values(callee, arguments.values.clone(), name, span)
    }

    pub(crate) fn invoke_dynamic_values(&mut self, callee: BoundExpression, arguments: Vec<BoundExpression>, name: &str, span: Span) -> BoundExpression {
        let any = self.types.any();
        let callee = self.convert(callee, &any, span);
        let given = self.any_array(arguments, span);
        bound!(BoundDynamicInvoke { set_callee: callee, set_name: name.to_string(), set_arguments: given, set_type: any, set_span: span }).into()
    }

    // The arguments of a call worked out when it runs, as an `any[]` (a spread one's items among them)
    pub(crate) fn any_array(&mut self, arguments: Vec<BoundExpression>, span: Span) -> BoundExpression {
        if arguments.iter().any(|a| matches!(a, BoundExpression::SpreadArgument(_))) {
            let array = self.types.array(&self.types.any(), 1);
            self.spread_arguments(arguments, &array, span)
        } else {
            self.any_items(arguments, span).into()
        }
    }

    pub(crate) fn any_items(&mut self, arguments: Vec<BoundExpression>, span: Span) -> BoundArrayCreation {
        let any = self.types.any();
        let count = arguments.len() as i64;
        let elements: Vec<BoundExpression> = arguments
            .into_iter()
            .map(|a| {
                let at = a.span();
                self.convert(a, &any, at)
            })
            .collect();
        bound!(BoundArrayCreation {
            set_element_type: any.clone(),
            set_elements: elements,
            set_length: Some(bound!(BoundLiteral { set_type: self.types.int(), set_int_value: count, set_span: span }).into()),
            set_type: self.types.array(&any, 1).into(),
            set_span: span,
        })
    }

    // Arguments a spread is among, as the array of that type: `[a, ...items]`
    pub(crate) fn spread_arguments(&mut self, arguments: Vec<BoundExpression>, array: &ArrayType, span: Span) -> BoundExpression {
        let listed = bound!(BoundArrayLiteral {
            set_elements: arguments
                .iter()
                .map(|a| match a {
                    BoundExpression::SpreadArgument(spread) => spread.operand(),
                    _ => a.clone(),
                })
                .collect(),
            set_spreads: arguments.iter().map(|a| matches!(a, BoundExpression::SpreadArgument(_))).collect(),
            set_type: self.types.any(),
            set_span: span,
        });
        self.make_array(&listed, array)
    }

    // `ArrayItems<element>`: what an array is where an Iterable is wanted (the language's own, beside Iterable)
    pub(crate) fn array_items_of(&self, element: &ASLType) -> Option<AggregateType> {
        let items = self.compilation.find_type("System.Collections.ArrayItems", 1)?;
        Some(self.types.aggregate(&items, std::slice::from_ref(element)))
    }

    // An array as an Iterable over it (`new ArrayItems<T>(xs)`), not copied; null when it is no one-dimensional array
    pub(crate) fn array_as_items(&self, array: &BoundExpression) -> Option<BoundExpression> {
        let r#type = array.r#type().as_array().filter(|a| a.rank() == 1)?;
        let items = self.array_items_of(&r#type.element())?;
        let made = items.definition().members().iter().filter_map(|m| m.as_method().cloned()).find(|m| m.kind() == SymbolKind::Constructor)?;

        Some(
            bound!(BoundObjectCreation {
                set_constructor: Some(made),
                set_arguments: vec![BoundArgument::new(array.clone(), ParameterMode::Value)],
                set_type: items.into(),
                set_span: array.span(),
            })
            .into(),
        )
    }
}
