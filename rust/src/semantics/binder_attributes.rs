//! Attributes: `@Tag("hp", weight: 2)` is the `new Tag("hp") { weight = 2 }` it makes, checked as that is (its type, a
//! constructor taking its arguments, the fields it names), with constants only for arguments. What one declaration's
//! attributes make is the body of its `$attributes` function, which reflection calls.

use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::Binder;
use crate::semantics::bound_tree::*;
use crate::semantics::literals::Literals;
use crate::semantics::symbol::*;
use crate::syntax::declarations::AttributeSyntax;
use crate::syntax::expressions::*;
use crate::syntax::node::TypeSyntax;
use crate::syntax::statements::{BlockStatement, ReturnStatement, Statement};

impl Binder {
    /// Checks the attributes written on one declaration and binds what makes them.
    ///
    /// * `attributes` - The attributes, as written.
    ///
    /// Returns `return [new Tag("hp"), ...];` (an `Attribute[]`) with every valid one; None when there is none.
    pub fn bind_attributes(&mut self, attributes: &[Rc<AttributeSyntax>]) -> Option<BoundBlock> {
        let made: Vec<Expression> = attributes.iter().filter_map(|attribute| self.attribute_creation(attribute)).collect();
        if made.is_empty() {
            return None;
        }

        let span = attributes[0].span;
        let count = made.len();
        let list = Expression::ArrayLiteralExpression(Rc::new(ArrayLiteralExpression {
            span,
            elements: made,
            splices_arrays: false,
            spreads: vec![false; count],
        }));
        let body = BlockStatement { span, statements: vec![Statement::ReturnStatement(Rc::new(ReturnStatement { span, value: Some(list) }))] };
        Some(self.bind_body(&Rc::new(body)))
    }

    // `@Tag("hp", weight: 2)` as `new Tag("hp") { weight = 2 }`; None, reported, when it names no type or its arguments
    // are not what the type takes
    fn attribute_creation(&mut self, attribute: &AttributeSyntax) -> Option<Expression> {
        let type_syntax = attribute.r#type.as_ref()?;
        let reported = self.compilation.diagnostics().count();
        let r#type = self.resolve_type_syntax(Some(type_syntax));
        let definition = r#type.as_aggregate().map(|a| a.definition()).filter(|d| d.aggregate_kind() == AggregateKind::Class);
        let Some(definition) = definition else {
            self.compilation.diagnostics_mut().truncate_to(reported);
            self.report(
                DiagId::UnknownAttribute,
                type_syntax.span(),
                format!("'{}' is no attribute: no class of that name is in scope", Self::written_name(type_syntax)),
            );
            return None;
        };

        if !self.is_attribute(&definition) {
            self.report(
                DiagId::UnknownAttribute,
                type_syntax.span(),
                format!("'{}' is no attribute: an attribute is a class that extends Attribute", Self::written_name(type_syntax)),
            );
            return None;
        }

        let creation = Expression::ObjectCreationExpression(Rc::new(ObjectCreationExpression {
            span: attribute.span,
            r#type: Some(type_syntax.clone()),
            arguments: attribute
                .arguments
                .iter()
                .filter(|a| a.name.is_empty())
                .map(|a| Rc::new(ArgumentSyntax { value: a.value.clone(), span: a.span, ..Default::default() }))
                .collect(),
            initializers: attribute
                .arguments
                .iter()
                .filter(|a| !a.name.is_empty())
                .map(|a| {
                    let target = Expression::MemberAccessExpression(Rc::new(MemberAccessExpression {
                        span: a.name_span,
                        target: Some(Expression::ConditionalReceiverExpression(Rc::new(ConditionalReceiverExpression { span: a.name_span }))),
                        name: a.name.clone(),
                        name_span: a.name_span,
                        ..Default::default()
                    }));
                    Expression::AssignmentExpression(Rc::new(AssignmentExpression {
                        span: a.span,
                        target: Some(target),
                        value: a.value.clone(),
                        ..Default::default()
                    }))
                })
                .collect(),
        }));

        let bound = self.bind_expression(Some(&creation));
        if bound.is_error() {
            return None;
        }

        let mut constant = true;
        for value in Self::attribute_arguments(&bound) {
            if !Self::is_constant_value(&value) {
                self.report(DiagId::BadAttributeArgument, value.span(), "an attribute's argument is a constant: a literal, a const or an enum member");
                constant = false;
            }
        }

        constant.then_some(creation)
    }

    /// A use of what is marked `@Obsolete` (or of a member of a type that is), warned where it is written with what to
    /// use instead; not inside what is obsolete itself, which may still use its own kind.
    pub(crate) fn warn_obsolete(&mut self, bound: BoundExpression) -> BoundExpression {
        let used: Option<Symbol> = match &bound {
            BoundExpression::Call(call) => Some(Symbol::Method(call.method())),
            BoundExpression::ObjectCreation(creation) => creation
                .constructor()
                .map(Symbol::Method)
                .or_else(|| creation.r#type().as_aggregate().map(|a| Symbol::Type(a.definition()))),
            BoundExpression::FieldAccess(access) => Some(Symbol::Field(access.field())),
            BoundExpression::PropertyAccess(access) => access.getter().or_else(|| access.setter()).map(Symbol::Method),
            _ => None,
        };

        let Some(used) = used else {
            return bound;
        };

        if self.method.as_ref().and_then(|m| Self::obsolete_of(&Symbol::Method(m.clone()))).is_some()
            || self.r#type.as_ref().and_then(|t| Self::obsolete_of(&Symbol::Type(t.clone()))).is_some()
        {
            return bound;
        }

        if let Some(obsolete) = Self::obsolete_of(&used) {
            let instead = match obsolete.arguments.first().and_then(|a| a.value.as_ref()) {
                Some(Expression::LiteralExpression(text)) if text.literal == TokenKind::StringLiteral => format!(": {}", Literals::text(&text.text)),
                _ => String::new(),
            };
            let name = match &used {
                Symbol::Method(method) if method.kind() == SymbolKind::Constructor => method.container().map(|c| c.name().to_string()).unwrap_or_else(|| method.name().to_string()),
                other => other.name().to_string(),
            };
            self.report(DiagId::ObsoleteUse, bound.span(), format!("'{name}' is obsolete{instead}"));
        }

        bound
    }

    // The `@Obsolete` on a symbol or on the type holding it
    fn obsolete_of(symbol: &Symbol) -> Option<Rc<AttributeSyntax>> {
        let mut at = Some(symbol.clone());
        while let Some(symbol) = at {
            if matches!(symbol, Symbol::Module(_)) {
                return None;
            }

            if let Some(found) = symbol.attributes().into_iter().find(|a| Self::is_obsolete(a)) {
                return Some(found);
            }

            at = symbol.container();
        }

        None
    }

    fn is_obsolete(attribute: &AttributeSyntax) -> bool {
        matches!(&attribute.r#type, Some(TypeSyntax::NamedTypeSyntax(named)) if named.segments.last().is_some_and(|s| s.name == "Obsolete"))
    }

    // What an attribute was given: its constructor's arguments and the values of the fields it named
    fn attribute_arguments(bound: &BoundExpression) -> Vec<BoundExpression> {
        match bound {
            BoundExpression::InitializedCreation(initialized) => {
                let mut values = Self::attribute_arguments(&initialized.creation());
                values.extend(initialized.actions().iter().filter_map(|action| action.as_assignment().map(|assignment| assignment.value())));
                values
            }
            BoundExpression::ObjectCreation(creation) => creation.arguments().iter().map(|argument| argument.value.clone()).collect(),
            _ => Vec::new(),
        }
    }

    // A value known before the program runs
    fn is_constant_value(value: &BoundExpression) -> bool {
        match value {
            BoundExpression::Literal(_) | BoundExpression::EnumMemberAccess(_) | BoundExpression::Typeof(_) => true,
            BoundExpression::FieldAccess(access) => access.field().is_constant(),
            BoundExpression::Conversion(conversion) => Self::is_constant_value(&conversion.operand()),
            BoundExpression::Unary(unary) if unary.is_prefix() => Self::is_constant_value(&unary.operand()),
            _ => false,
        }
    }

    // Whether a class extends System.Attribute
    fn is_attribute(&self, r#type: &TypeSymbol) -> bool {
        let Some(attribute) = self.compilation.attribute_type() else {
            return false;
        };

        let mut at = Some(r#type.clone());
        while let Some(t) = at {
            if t == attribute {
                return true;
            }

            at = t.base_symbol();
        }

        false
    }

    // A type's name as written (`Tag`, `System.Obsolete`)
    fn written_name(r#type: &TypeSyntax) -> String {
        match r#type {
            TypeSyntax::NamedTypeSyntax(named) => named.segments.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("."),
            _ => "?".to_string(),
        }
    }
}
