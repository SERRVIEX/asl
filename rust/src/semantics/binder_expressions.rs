use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, note, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::builtins::Builtins;
use crate::semantics::compilation::Compilation;
use crate::semantics::literals::Literals;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::semantics::type_scope::TypeScope;
use crate::source::Span;
use crate::syntax::expressions::*;
use crate::syntax::node::{Modifier, ParameterMode};
use crate::syntax::statements::ForeachStatement;

/// Which node an `Rc` is, as [`Expression::id`] gives it.
fn node_id<T>(node: &Rc<T>) -> usize {
    Rc::as_ptr(node) as *const () as usize
}

/// Giving every expression a type and a meaning.
impl Binder {
    /// The enclosing type as the body sees it: `Counter<T>` and not the bare
    /// `Counter`.
    pub(crate) fn self_type(&self) -> ASLType {
        match &self.r#type {
            None => self.types.error(),
            Some(own) => self.types.self_type(own).into(),
        }
    }

    /// Binds one expression.
    ///
    /// * `syntax` - What was written.
    ///
    /// Returns the bound expression, never null; a failure comes back as the error type.
    pub fn bind_expression(&mut self, syntax: Option<&Expression>) -> BoundExpression {
        let bound = self.bind_expression_of_kind(syntax);
        self.warn_obsolete(bound)
    }

    fn bind_expression_of_kind(&mut self, syntax: Option<&Expression>) -> BoundExpression {
        let Some(syntax) = syntax else {
            return self.make_error(Span::default());
        };
        match syntax {
            Expression::LiteralExpression(literal) => self.bind_literal(literal),
            Expression::NameExpression(name) => {
                let bound = self.bind_name(name);
                self.narrowed(syntax, bound)
            }
            Expression::ParenthesizedExpression(parenthesized) => self.bind_expression(parenthesized.inner.as_ref()),
            Expression::MemberAccessExpression(access) => {
                let bound = self.bind_member_access(access);
                self.narrowed(syntax, bound)
            }
            Expression::InvocationExpression(invocation) => self.bind_invocation(invocation),
            Expression::ObjectCreationExpression(initialized) if !initialized.initializers.is_empty() => self.bind_initialized_creation(initialized),
            Expression::ObjectCreationExpression(creation) => self.bind_object_creation(creation),
            Expression::SwitchExpression(selection) => self.bind_switch_expression(selection),
            Expression::ArrayCreationExpression(creation) => self.bind_array_creation(creation),
            Expression::CastExpression(cast) => self.bind_cast(cast),
            Expression::UnaryExpression(unary) => self.bind_unary(unary),
            Expression::PostfixExpression(postfix) => self.bind_postfix(postfix),
            Expression::BinaryExpression(binary) => self.bind_binary(binary),
            Expression::DestructuredExpression(destructured) => self.bind_destructured(destructured),
            Expression::AssignmentExpression(assignment) => self.bind_assignment(assignment),
            Expression::ConditionalExpression(conditional) => self.bind_conditional(conditional),
            Expression::TypeTestExpression(test) => self.bind_type_test(test),
            Expression::TypeCastExpression(cast) => self.bind_type_cast(cast),
            Expression::TypeofExpression(typeof_syntax) => self.bind_typeof(typeof_syntax),
            Expression::AwaitExpression(r#await) => self.bind_await(r#await),
            Expression::ElementAccessExpression(element) => self.bind_element_access(element),
            Expression::ObjectLiteralExpression(written) => self.bind_object_literal(written),
            Expression::ArrayLiteralExpression(listed) => self.bind_array_literal(listed),
            Expression::AnonymousMethodExpression(anonymous) if anonymous.parameters.iter().any(|p| p.r#type.is_none()) => {
                bound!(BoundUntypedLambda { set_syntax: anonymous.clone(), set_type: self.types.any(), set_span: anonymous.span }).into()
            }
            Expression::AnonymousMethodExpression(anonymous) => self.bind_anonymous_method(anonymous, None, None),
            Expression::ConditionalAccessExpression(conditional) => self.bind_conditional_access(conditional),
            Expression::ConditionalReceiverExpression(receiver) => match self.receivers.last() {
                Some(last) => last.clone().into(),
                None => self.make_error(receiver.span),
            },
            Expression::SelfExpression(own) => self.bind_self(own),
            Expression::SuperExpression(base) => self.bind_super(base),
            _ => self.make_error(syntax.span()),
        }
    }

    pub(crate) fn bind_literal(&mut self, syntax: &LiteralExpression) -> BoundExpression {
        let literal = bound!(BoundLiteral { set_span: syntax.span, set_text_value: syntax.text.clone() });

        match syntax.literal {
            TokenKind::True | TokenKind::False => {
                literal.set_type(self.types.bool());
                literal.set_bool_value(syntax.literal == TokenKind::True);
            }

            TokenKind::Null => {
                literal.set_is_null(true);
                literal.set_type(self.types.null());
            }

            // Element text is prose, not a literal: it has no quotes to strip and no escapes to
            // decode, and the parser has already taken the layout out of it.
            TokenKind::TagText => literal.set_type(self.types.string()),

            TokenKind::StringLiteral => {
                literal.set_type(self.types.string());
                literal.set_text_value(Literals::text(&syntax.text));
            }

            TokenKind::CharLiteral => {
                literal.set_type(self.types.char());
                literal.set_int_value(Literals::character(&syntax.text) as i64);
            }

            // Rounded here, so that everything made of it starts from what a float holds
            TokenKind::FloatLiteral => {
                literal.set_type(self.types.float());
                literal.set_real_value(Literals::real(&syntax.text) as f32 as f64);
            }

            TokenKind::DoubleLiteral => {
                literal.set_type(self.types.double());
                literal.set_real_value(Literals::real(&syntax.text));
            }

            _ => {
                let value = Literals::integer(&syntax.text);
                if value.out_of_range {
                    self.report(DiagId::NumberOutOfRange, syntax.span, format!("'{}' does not fit in a 'long'", syntax.text));
                    literal.set_type(self.types.error());
                    return literal.into();
                }

                literal.set_int_value(value.value);

                if value.radix != 10 && !value.wants_long && value.value > 0x7FFF_FFFF && value.value <= 0xFFFF_FFFF {
                    literal.set_int_value(value.value as u32 as i32 as i64);
                    literal.set_type(self.types.int());
                    literal.set_is_wide_bit_pattern(true);
                    return literal.into();
                }

                // An integer literal is `int` unless it does not fit, and then `long` — so a large
                // constant works without a suffix, and a small one does not silently become 64 bits.
                literal.set_type(
                    if value.wants_long || value.value > i32::MAX as i64 || value.value < i32::MIN as i64 { self.types.long() } else { self.types.int() },
                );
            }
        }

        literal.into()
    }

    pub(crate) fn bind_self(&mut self, syntax: &SelfExpression) -> BoundExpression {
        self.uses_self = true;

        let Some(own) = self.r#type.clone().filter(|_| !self.is_static) else {
            self.report(DiagId::SelfInStatic, syntax.span, "'self' is the current instance, and a static method has none");
            return self.make_error(syntax.span);
        };

        self.capture_self(syntax.span);

        // `self` in a struct is the instance being operated on and can be written through; in a class
        // it names the reference, which cannot be reassigned.
        bound!(BoundSelf {
            set_type: self.self_type(),
            set_span: syntax.span,
            set_category: if own.aggregate_kind() == AggregateKind::Struct { ValueCategory::Variable } else { ValueCategory::ReadOnly },
        })
        .into()
    }

    pub(crate) fn bind_super(&mut self, syntax: &SuperExpression) -> BoundExpression {
        let base_type = self.r#type.as_ref().and_then(|t| t.base_type());
        let Some(base_type) = base_type.filter(|_| !self.is_static) else {
            let message = match &self.r#type {
                Some(own) if own.base_type().is_none() => format!("'{}' has no base type", own.name()),
                _ => "'super' is the base instance, and a static method has none".to_string(),
            };
            self.report(DiagId::SuperWithoutBase, syntax.span, message);
            return self.make_error(syntax.span);
        };

        bound!(BoundSuper { set_type: base_type, set_span: syntax.span, set_category: ValueCategory::ReadOnly }).into()
    }

    /// Binds a bare name.
    ///
    /// The order is locals and parameters, then a type, then a static member of the enclosing type,
    /// then what the file imported from one. A bare name never reaches **instance** state, because
    /// `self.` is required for it — which is exactly what removes the shadowing rules other
    /// languages need here.
    pub(crate) fn bind_name(&mut self, syntax: &NameExpression) -> BoundExpression {
        if let Some(local) = self.find_local(&syntax.name) {
            self.capture_local(&local, syntax.span);

            // A variable an anonymous function shares lives in a Captured<T>: its value is a field
            if let (Some(value), Some(held)) = (local.shared_value(), local.shared_type()) {
                return bound!(BoundFieldAccess {
                    set_target: Some(
                        bound!(BoundLocal { set_local: local.clone(), set_type: local.r#type(), set_span: syntax.span, set_category: ValueCategory::Variable })
                            .into()
                    ),
                    set_field: value,
                    set_type: held,
                    set_span: syntax.span,
                    set_category: if local.is_const() { ValueCategory::ReadOnly } else { ValueCategory::Variable },
                })
                .into();
            }

            return bound!(BoundLocal {
                set_type: local.r#type(),
                set_span: syntax.span,
                set_category: if local.is_const() || local.is_ref_final() { ValueCategory::ReadOnly } else { ValueCategory::Variable },
                set_local: local,
            })
            .into();
        }

        if let Some(parameter) = self.find_parameter(&syntax.name) {
            self.capture_parameter(&parameter, syntax.span);
            let category = if parameter.mode() == ParameterMode::In { ValueCategory::ReadOnly } else { ValueCategory::Variable };
            return bound!(BoundParameter {
                set_type: parameter.r#type(),
                set_parameter: parameter,
                set_span: syntax.span,
                set_category: category,
            })
            .into();
        }

        if let Some(as_type) = self.bind_type_name(syntax) {
            return as_type;
        }

        // `int.Parse`, `int.MaxValue`, `string.Join`: a keyword's statics live in a library class
        if let Some(holder) = Self::keyword_statics(&syntax.name).and_then(|statics| self.compilation.find_type(statics, 0)) {
            return bound!(BoundTypeExpression { set_type: self.types.self_type(&holder).into(), set_referenced: holder, set_span: syntax.span }).into();
        }

        // A static member of the enclosing type. Writing a type's own name in front of its own state
        // says nothing the reader did not know — `Search.HeapCount` inside `Search` is ceremony. A local of the same name still wins, because innermost
        // first is the rule every other name in a body follows.
        if self.r#type.is_some() {
            if let Some(as_member) = self.bind_static_member_of_enclosing(syntax) {
                return as_member;
            }
        }

        // Then what this file imported from a type: `import { Limit, Version } from Lib.Box;` makes
        // both readable bare. After the enclosing type for the same reason a call is — your own names
        // win, and an import can never quietly take one over.
        if let Some(as_import) = self.bind_imported_member(syntax) {
            return as_import;
        }

        self.report_unknown_name(syntax);
        self.make_error(syntax.span)
    }

    pub(crate) fn find_parameter(&self, name: &str) -> Option<ParameterSymbol> {
        let method = self.method.as_ref()?;

        // A labelled group's member is not in scope bare. It is reached as `props.a`, which is
        // what the label is for — and leaving it out here is what lets two groups have an `a`.
        method.parameters().into_iter().find(|parameter| parameter.group_label().is_empty() && parameter.scope_name() == name)
    }

    /// With its arguments, when it was written with any: `Counter<int>.Bump()` is a call
    /// on a closed type, and binding it to the open `Counter<T>` loses the only thing that
    /// says which one — so both instantiations would share a body and a set of statics.
    pub(crate) fn keyword_statics(name: &str) -> Option<&'static str> {
        match name {
            "int" => Some("System.Int"),
            "long" => Some("System.Long"),
            "double" => Some("System.Double"),
            "float" => Some("System.Float"),
            "bool" => Some("System.Bool"),
            "char" => Some("System.Char"),
            "string" => Some("System.Text.Strings"),
            _ => None,
        }
    }

    pub(crate) fn bind_type_name(&mut self, syntax: &NameExpression) -> Option<BoundExpression> {
        let scope = TypeScope::new(self.compilation.clone(), self.file.clone(), self.r#type.clone(), self.method.clone());
        let (definition, r#type) = scope.find_type_use(&syntax.name, &syntax.type_arguments, syntax.span)?;

        Some(bound!(BoundTypeExpression { set_referenced: definition, set_type: r#type, set_span: syntax.span }).into())
    }

    /// A field with no type written given its type before it is used; read in its own initializer, it has none yet.
    fn infer_before_use(&self, field: &FieldSymbol, span: Span) {
        if !self.compilation.infer_now(field) {
            self.report(DiagId::ReadInOwnInitializer, span, format!("'{}' is read in its own initializer, before its type is known", field.name()))
                .push(note(format!("write its type: 'const {}: Type = ...'", field.name())));
        }
    }

    pub(crate) fn bind_static_member_of_enclosing(&mut self, syntax: &NameExpression) -> Option<BoundExpression> {
        let self_type = self.self_type();
        let members = self.lookup_members(Some(&self_type), &syntax.name);
        if members.is_empty() || !members[0].is_static() {
            return None;
        }

        if let Some(field) = members[0].as_field().cloned() {
            self.infer_before_use(&field, syntax.span);
            return Some(
                bound!(BoundFieldAccess {
                    // The enclosing type as the body sees it — `Counter<T>` and not `Counter`, so a
                    // static of a generic still knows which instantiation it belongs to.
                    set_static_owner: Some(self_type.clone()),
                    set_type: self.substituted(&field.r#type(), Some(&self_type)),
                    set_category: self.field_category(&field),
                    set_field: field,
                    set_span: syntax.span,
                })
                .into(),
            );
        }

        // A property is stored as its accessors, which are methods — so it has to be recognised
        // before the method case, or reading one bare would yield the getter itself.
        let (getter, setter) = Self::accessors_in(&members);
        if getter.is_some() || setter.is_some() {
            return Some(
                bound!(BoundPropertyAccess {
                    set_static_owner: Some(self_type.clone()),
                    set_type: self.property_type(getter.as_ref(), setter.as_ref(), Some(&self_type)),
                    set_category: if setter.is_some() { ValueCategory::Variable } else { ValueCategory::ReadOnly },
                    set_getter: getter,
                    set_setter: setter,
                    set_span: syntax.span,
                })
                .into(),
            );
        }

        let methods: Vec<Symbol> =
            members.into_iter().filter(|m| m.as_method().is_some_and(|m| m.kind() == SymbolKind::Method) && m.is_static()).collect();
        if methods.is_empty() {
            None
        } else {
            Some(
                bound!(BoundMethodReference { set_candidates: methods, set_name: syntax.name.clone(), set_type: self.types.any(), set_span: syntax.span })
                    .into(),
            )
        }
    }

    pub(crate) fn bind_imported_member(&mut self, syntax: &NameExpression) -> Option<BoundExpression> {
        let imported = self.compilation.imported_members(&self.file, &syntax.name);
        if imported.is_empty() {
            return None;
        }

        let owner: Option<ASLType> = imported[0].container().and_then(|c| c.as_type().cloned()).map(|t| self.types.aggregate(&t, &[]).into());

        if let Some(field) = imported[0].as_field().cloned() {
            // An internal one imported from outside its family (a private one is refused at the import)
            self.check_accessible(Some(&imported[0]), syntax.span);
            self.infer_before_use(&field, syntax.span);
            return Some(
                bound!(BoundFieldAccess {
                    set_static_owner: owner,
                    set_type: field.r#type(),
                    set_category: self.field_category(&field),
                    set_field: field,
                    set_span: syntax.span,
                })
                .into(),
            );
        }

        let (getter, setter) = Self::accessors_in(&imported);
        if getter.is_some() || setter.is_some() {
            return Some(
                bound!(BoundPropertyAccess {
                    set_type: self.property_type(getter.as_ref(), setter.as_ref(), owner.as_ref()),
                    set_static_owner: owner,
                    set_category: if setter.is_some() { ValueCategory::Variable } else { ValueCategory::ReadOnly },
                    set_getter: getter,
                    set_setter: setter,
                    set_span: syntax.span,
                })
                .into(),
            );
        }

        Some(bound!(BoundMethodReference { set_candidates: imported, set_name: syntax.name.clone(), set_type: self.types.any(), set_span: syntax.span }).into())
    }

    /// Says what the name probably was, which is nearly always instance state written without
    /// `self.`.
    pub(crate) fn report_unknown_name(&mut self, syntax: &NameExpression) {
        // A labelled group's member is reached through the label, and writing it bare is the mistake
        // someone makes exactly once. Naming the label turns that into a one-line fix.
        let grouped = self.method.as_ref().and_then(|m| m.parameters().into_iter().find(|p| p.name() == syntax.name && !p.group_label().is_empty()));

        // A STATIC member never reaches here — a bare name finds it above — so what is left is
        // instance state, and the advice depends only on whether there is a receiver for it.
        let advice = match (&grouped, &self.r#type) {
            (Some(grouped), _) => Some(format!(
                "'{}' is in the group '{}'; write '{}.{}'",
                syntax.name,
                grouped.group_label(),
                grouped.group_label(),
                syntax.name
            )),
            (None, Some(own)) if !self.lookup_members(Some(&self.self_type()), &syntax.name).is_empty() => {
                Some(if self.method.as_ref().is_none_or(|m| m.is_static()) {
                    format!("'{}' is instance state of '{}', and this is a static method - it has no 'self' to read it from", syntax.name, own.name())
                } else {
                    format!("'{}' is a member of '{}'; write 'self.{}'", syntax.name, own.name(), syntax.name)
                })
            }
            _ => None,
        };

        let mut notes = self.report(DiagId::UnknownName, syntax.span, format!("no name '{}' in scope", syntax.name));
        if let Some(advice) = advice {
            notes.push(note(advice));
        }
    }

    // The type a field has across every object of a union: the union of its types in each; null when a member is no
    // object, or one lacks it (`r` is no member of a `Circle | Square` until it is narrowed to the circle),
    // that member given back to say so
    pub(crate) fn common_field(&self, union: &UnionType, name: &str, lacking: &mut Option<ASLType>) -> Option<ASLType> {
        let mut types: Vec<ASLType> = Vec::new();
        *lacking = None;
        for member in union.members() {
            if member.is_null() {
                continue;
            }

            let Some(aggregate) =
                member.as_aggregate().filter(|a| matches!(a.definition().aggregate_kind(), AggregateKind::Class | AggregateKind::Struct))
            else {
                return None;
            };

            let field = self.lookup_members(Some(member), name).into_iter().filter_map(|m| m.as_field().cloned()).find(|f| !f.is_static());
            let Some(field) = field else {
                if lacking.is_none() {
                    *lacking = Some(member.clone());
                }
                continue;
            };

            types.push(if !aggregate.type_arguments().is_empty() { self.substituted(&field.r#type(), Some(member)) } else { field.r#type() });
        }

        if types.is_empty() || lacking.is_some() {
            None
        } else {
            Some(self.types.union(types))
        }
    }

    pub(crate) fn bind_member_access(&mut self, syntax: &Rc<MemberAccessExpression>) -> BoundExpression {
        // `props.a`, where `props` labels a `{ }` group of the method being bound. Answered before the
        // target is bound at all, because a label is not a value: it names a group, and a group is a
        // way of writing parameters rather than a thing that exists.
        if let Some(grouped) = self.bind_group_member(syntax) {
            return grouped;
        }

        // `System.JSON.parse(...)`. The module part is read off the SYNTAX rather than bound, because
        // a module is never a value: `System` on its own is an unknown name, and only the dot after it
        // means anything. Walking the syntax is also what keeps a half-path from leaking into a value
        // position — there is no node for one to leak as.
        let target = match self.module_path_of(syntax.target.as_ref()) {
            Some(module) => {
                // A module's own function or field (`React.Native.View`), reached as a static one
                let Some(holder) = self.loose_holder_with(&module, &syntax.name) else {
                    return self.bind_through_module(&module, syntax);
                };

                bound!(BoundTypeExpression {
                    set_type: self.types.aggregate(&holder, &[]).into(),
                    set_referenced: holder,
                    set_span: syntax.target.as_ref().map_or(syntax.span, |t| t.span()),
                })
                .into()
            }
            None => self.bind_expression(syntax.target.as_ref()),
        };

        if target.is_error() {
            return self.make_error(syntax.span);
        }

        let through_type = matches!(target, BoundExpression::TypeExpression(_));
        let type_symbol = target.as_type_expression().map(|t| t.referenced());

        // An enum member is reached through the enum, never through a value of it.
        if let Some(type_symbol) = type_symbol.filter(|t| t.aggregate_kind() == AggregateKind::Enum) {
            for member in type_symbol.members() {
                if let Some(enum_member) = member.as_enum_member().filter(|m| m.name() == syntax.name) {
                    return bound!(BoundEnumMemberAccess { set_member: enum_member.clone(), set_type: target.r#type(), set_span: syntax.span }).into();
                }
            }

            self.report(DiagId::UnknownMember, syntax.name_span, format!("'{}' has no member '{}'", type_symbol.name(), syntax.name));
            return self.make_error(syntax.span);
        }

        // An array has no members, so `Length` is answered by the language rather than looked up. It
        // is the one thing anybody asks an array, and without it a script cannot walk one it was
        // handed. The same for a string, and for the same reason.
        let target_type = target.r#type();
        if syntax.name == "length" {
            if target_type.kind() == TypeKind::Array {
                return bound!(BoundArrayLength { set_target: target, set_type: self.types.int(), set_span: syntax.span }).into();
            }

            if target_type.kind() == TypeKind::String {
                return bound!(BoundStringLength { set_target: target, set_type: self.types.int(), set_span: syntax.span }).into();
            }
        }

        let members = self.lookup_members(Some(&target_type), &syntax.name);

        // An `any`'s members are whatever the value has when it runs; an `object`'s are nothing till it is
        // narrowed
        if members.is_empty() && target_type == self.types.any() {
            return bound!(BoundDynamicMember {
                set_target: target,
                set_name: syntax.name.clone(),
                set_type: self.types.any(),
                set_span: syntax.span,
                set_category: ValueCategory::Variable,
            })
            .into();
        }

        // `prices.wheat` of a Record<string, int>: the field of that name, an int
        if members.is_empty() {
            if let Some(record) = target_type.as_record() {
                let key: BoundExpression =
                    bound!(BoundLiteral { set_type: self.types.string(), set_text_value: syntax.name.clone(), set_span: syntax.name_span }).into();
                let written = self.place == Some(node_id(syntax));
                return self.record_item(target, &record, key, written, syntax.span);
            }
        }

        // A field every member of a union of objects has (`shape.kind` of a `Circle | Square`): read when it runs, as the
        // union of what it is in each
        // (one only some of them have is no member until the union is narrowed: `if (shape.kind == "circle") shape.r`)
        let mut lacking: Option<ASLType> = None;
        if members.is_empty() && target_type.kind() == TypeKind::Any {
            if let Some(union) = target_type.as_union() {
                if let Some(common) = self.common_field(&union, &syntax.name, &mut lacking) {
                    let any = self.types.any();
                    let read: BoundExpression = bound!(BoundDynamicMember {
                        set_target: self.convert(target, &any, syntax.span),
                        set_name: syntax.name.clone(),
                        set_type: any.clone(),
                        set_span: syntax.span,
                        set_category: ValueCategory::Value,
                    })
                    .into();
                    return if common == any { read } else { self.convert_explicit(read, &common, syntax.span) };
                }
            }
        }

        if members.is_empty() {
            if let Some(lacking) = lacking {
                self.report(
                    DiagId::UnknownMember,
                    syntax.name_span,
                    format!("'{}' is not a member of every type in '{}': '{}' has none", syntax.name, target_type, lacking),
                )
                .push(note("narrow it first, by a field they all have: 'if (shape.kind == \"circle\") ...', or by 'is'"));
                return self.make_error(syntax.span);
            }

            self.report(DiagId::UnknownMember, syntax.name_span, format!("'{}' has no member '{}'", target_type, syntax.name));
            return self.make_error(syntax.span);
        }

        // Reachable and nameable are different questions. A member found here may still be one this
        // code is not allowed to touch.
        self.check_accessible(Some(&members[0]), syntax.name_span);

        match members[0].as_field().cloned() {
            Some(field) => self.bind_field_access(&field, target, through_type, syntax),
            None => self.bind_member_or_method(&members, target, through_type, syntax),
        }
    }

    pub(crate) fn bind_field_access(&mut self, field: &FieldSymbol, target: BoundExpression, through_type: bool, syntax: &Rc<MemberAccessExpression>) -> BoundExpression {
        self.infer_before_use(field, syntax.name_span);
        if field.is_static() != through_type {
            self.report(
                if field.is_static() { DiagId::StaticThroughInstance } else { DiagId::InstanceThroughType },
                syntax.name_span,
                if field.is_static() {
                    format!("'{}' is static; reach it through the type", field.name())
                } else {
                    format!("'{}' belongs to an instance, not to the type", field.name())
                },
            );
            return self.make_error(syntax.span);
        }

        let target_type = target.r#type();
        let owner = self.owner_of_member(&Symbol::Field(field.clone()), Some(&target_type));
        let category = if !through_type && target.is_struct() && target.is_read_only_reference() {
            ValueCategory::ReadOnly
        } else {
            self.field_category(field)
        };
        bound!(BoundFieldAccess {
            set_target: if through_type { None } else { Some(target) },
            set_static_owner: if through_type { Some(target_type.clone()) } else { None },
            set_field: field.clone(),
            set_type: self.substituted(&field.r#type(), owner.as_ref()),
            set_span: syntax.span,
            set_category: category,
        })
        .into()
    }

    pub(crate) fn bind_member_or_method(&mut self, members: &[Symbol], target: BoundExpression, through_type: bool, syntax: &Rc<MemberAccessExpression>) -> BoundExpression {
        // A property is named like a field and reached through its accessors. Both share the
        // property's name, so they are already among the members found.
        let (getter, mut setter) = Self::accessors_in(members);
        if getter.is_some() || setter.is_some() {
            // A setter this code cannot reach makes the property read-only rather than an error, so
            // `public get` with `private set` reads from anywhere and reports at the assignment.
            if setter.as_ref().is_some_and(|s| !self.is_accessible(Some(&Symbol::Method(s.clone())))) {
                setter = None;
            }

            if let Some(get) = &getter {
                let get = Symbol::Method(get.clone());
                if !self.is_accessible(Some(&get)) {
                    self.check_accessible(Some(&get), syntax.name_span);
                }
            }

            if getter.is_none() && self.write_target != Some(node_id(syntax)) {
                self.report(DiagId::NotAssignable, syntax.name_span, format!("'{}' has no 'get' and cannot be read", syntax.name))
                    .push(note("the property declares only a 'set'"));
            }

            let target_type = target.r#type();
            return bound!(BoundPropertyAccess {
                set_target: if through_type { None } else { Some(target) },
                set_static_owner: if through_type { Some(target_type.clone()) } else { None },

                // Through the type it was reached on: `Task<int>.Result` is an int, and the `T` the
                // accessor was written with means nothing until the argument is put in.
                set_type: self.property_type(getter.as_ref(), setter.as_ref(), Some(&target_type)),
                set_category: if setter.is_some() { ValueCategory::Variable } else { ValueCategory::ReadOnly },
                set_getter: getter,
                set_setter: setter,
                set_span: syntax.span,
            })
            .into();
        }

        let methods: Vec<Symbol> = members
            .iter()
            .filter(|m| m.as_method().is_some_and(|m| m.kind() == SymbolKind::Method) && self.is_accessible(Some(m)))
            .cloned()
            .collect();

        if !methods.is_empty() {
            return bound!(BoundMethodReference {
                set_candidates: methods,
                set_receiver: if through_type { None } else { Some(target) },
                set_name: syntax.name.clone(),
                set_type: self.types.any(),
                set_span: syntax.span,
            })
            .into();
        }

        self.report(DiagId::NotCallable, syntax.span, format!("'{}' is a method; call it with '()'", syntax.name));
        self.make_error(syntax.span)
    }

    pub(crate) fn bind_group_member(&mut self, syntax: &MemberAccessExpression) -> Option<BoundExpression> {
        let method = self.method.clone()?;
        let Some(Expression::NameExpression(named)) = &syntax.target else {
            return None;
        };
        let label = &named.name;
        if label.is_empty() {
            return None;
        }

        let parameters = method.parameters();
        if !parameters.iter().any(|p| p.group_label() == *label) {
            return None;
        }

        for parameter in &parameters {
            if parameter.group_label() == *label && parameter.name() == syntax.name {
                self.capture_parameter(parameter, syntax.span);
                return Some(
                    bound!(BoundParameter {
                        set_parameter: parameter.clone(),
                        set_type: parameter.r#type(),
                        set_span: syntax.span,
                        set_category: ValueCategory::Variable,
                    })
                    .into(),
                );
            }
        }

        self.report(DiagId::UnknownMember, syntax.name_span, format!("'{}' has no '{}'", label, syntax.name))
            .push(note("it is a '{ }' group, and these are the names it declares"));
        Some(self.make_error(syntax.span))
    }

    pub(crate) fn bind_through_module(&mut self, module: &ModuleSymbol, syntax: &MemberAccessExpression) -> BoundExpression {
        if let Some(found) = module.find(&syntax.name, syntax.type_arguments.len() as i32) {
            let r#type: ASLType = if syntax.type_arguments.is_empty() && found.arity() > 0 {
                self.types.self_type(&found).into()
            } else {
                let arguments: Vec<ASLType> = syntax.type_arguments.iter().map(|a| self.resolve_type_syntax(Some(a))).collect();
                self.types.aggregate(&found, &arguments).into()
            };
            return bound!(BoundTypeExpression { set_referenced: found, set_type: r#type, set_span: syntax.span }).into();
        }

        let path = format!("{}.{}", module.name(), syntax.name);
        if self.compilation.modules().contains_key(path.as_str()) {
            // A module path that stops here. It names a place, and a place is not something to read.
            self.report(DiagId::UnknownMember, syntax.span, format!("'{}' is a module, not a value", path)).push(note("name a type in it, or import from it"));
            return self.make_error(syntax.span);
        }

        self.report(DiagId::UnknownMember, syntax.name_span, format!("module '{}' has no '{}'", module.name(), syntax.name))
            .push(note("a module holds types, other modules, and the functions and fields it declares"));
        self.make_error(syntax.span)
    }

    // The holder of a module's own members that declares one of this name (not a generated script body)
    pub(crate) fn loose_holder_with(&self, module: &ModuleSymbol, name: &str) -> Option<TypeSymbol> {
        module.types().into_iter().filter(Compilation::is_loose_holder).find(|holder| {
            holder.members().iter().any(|m| m.is_static() && !m.as_method().is_some_and(|m| m.is_script_body()) && m.name() == name)
        })
    }

    /// The module a dotted path names, walked over the syntax.
    ///
    /// Null the moment anything on the way is not a plain name — a call, an index, a generic argument
    /// — because those are values and a module is not. A type of the same name wins: `System` is
    /// a module here only when nothing else answers to it, which is the reading that can produce a
    /// value.
    pub(crate) fn module_path_of(&self, syntax: Option<&Expression>) -> Option<ModuleSymbol> {
        match syntax? {
            Expression::NameExpression(name) if name.type_arguments.is_empty() => {
                if self.find_local(&name.name).is_some()
                    || TypeScope::new(self.compilation.clone(), self.file.clone(), self.r#type.clone(), None).find_type_silently(&name.name).is_some()
                {
                    return None;
                }

                self.compilation.find_module_named(&name.name, &self.file)
            }

            Expression::MemberAccessExpression(access) if access.type_arguments.is_empty() => {
                let parent = self.module_path_of(access.target.as_ref())?;
                self.compilation.modules().get(format!("{}.{}", parent.name(), access.name).as_str()).cloned()
            }

            _ => None,
        }
    }

    pub(crate) fn bind_object_literal(&mut self, syntax: &ObjectLiteralExpression) -> BoundExpression {
        if syntax.members.iter().any(|m| m.computed_key.is_some()) {
            return self.bind_computed_object(syntax);
        }

        if syntax.members.iter().any(|m| m.spread) {
            return self.bind_object_spread(syntax);
        }

        let mut members: Vec<(String, BoundExpression)> = Vec::with_capacity(syntax.members.len());

        for member in &syntax.members {
            if members.iter().any(|(key, _)| *key == member.key) {
                self.report(DiagId::DuplicateMember, member.key_span, format!("'{}' is given twice in this object", member.key));
            }

            let value = self.bind_expression(member.value.as_ref());
            members.push((member.key.clone(), value));
        }

        let literal = bound!(BoundObjectLiteral { set_members: members, set_type: self.types.any(), set_span: syntax.span });
        self.typed(literal.into())
    }

    // The System.Objects class, or null when the library is not there
    fn objects_class(&self) -> Option<TypeSymbol> {
        self.compilation.modules().get(Builtins::SYSTEM_MODULE).and_then(|system| system.types().into_iter().find(|t| t.name() == "Objects"))
    }

    /// `{ a: 1, [key]: value }`: an `any`, as its keys are known only when it runs. What comes before the first
    /// worked-out key is made as written; each member from there is put in in order (`Objects.with`, a spread's
    /// fields `Objects.assign`), a later one of a key winning.
    pub(crate) fn bind_computed_object(&mut self, syntax: &ObjectLiteralExpression) -> BoundExpression {
        let Some(objects) = self.objects_class() else {
            return self.make_error(syntax.span);
        };
        let first_method = |name: &str| objects.lookup(name).into_iter().find_map(|m| m.as_method().cloned());
        let (Some(with), Some(assign)) = (first_method("with"), first_method("assign")) else {
            return self.make_error(syntax.span);
        };

        let first = syntax.members.iter().position(|m| m.computed_key.is_some()).unwrap_or(syntax.members.len());
        let before = Expression::ObjectLiteralExpression(Rc::new(ObjectLiteralExpression { members: syntax.members[..first].to_vec(), span: syntax.span }));
        let any = self.types.any();
        let written = self.bind_expression(Some(&before));
        let mut made = self.convert(written, &any, syntax.span);
        let owner: ASLType = self.types.aggregate(&objects, &[]).into();
        let call = |binder: &mut Binder, method: &MethodSymbol, values: Vec<BoundExpression>| -> BoundExpression {
            let arguments: Vec<BoundArgument> = values
                .into_iter()
                .map(|v| {
                    let span = v.span();
                    BoundArgument::new(binder.convert(v, &any, span), ParameterMode::Value)
                })
                .collect();
            bound!(BoundCall {
                set_method: method.clone(),
                set_static_owner: Some(owner.clone()),
                set_type: any.clone(),
                set_span: syntax.span,
                set_arguments: arguments,
            })
            .into()
        };

        for member in &syntax.members[first..] {
            let value = self.bind_expression(member.value.as_ref());
            if member.spread {
                made = call(self, &assign, vec![made, value]);
                continue;
            }

            let key = match &member.computed_key {
                Some(computed) => self.bind_expression(Some(computed)),
                None => bound!(BoundLiteral { set_type: self.types.string(), set_text_value: member.key.clone(), set_span: member.key_span }).into(),
            };
            let value = if matches!(value, BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_)) {
                let span = value.span();
                self.convert(value, &any, span)
            } else {
                value
            };
            made = call(self, &with, vec![made, key, value]);
        }

        made
    }

    /// `{ ...card, price: 4 }`: the objects' fields and the ones written, in order, a later one of a
    /// name winning, made one new object when it runs. Its type is the fields' when every object spread has an object
    /// type, else `any`.
    pub(crate) fn bind_object_spread(&mut self, syntax: &ObjectLiteralExpression) -> BoundExpression {
        let mut parts: Vec<BoundExpression> = Vec::new();
        let mut run: Vec<(String, BoundExpression)> = Vec::new();
        let mut fields: Vec<(String, bool, ASLType)> = Vec::new();
        let mut typed = true;

        fn add(fields: &mut Vec<(String, bool, ASLType)>, name: &str, optional: bool, r#type: ASLType) {
            match fields.iter().position(|f| f.0 == name) {
                Some(at) => fields[at] = (name.to_string(), optional && fields[at].1, r#type),
                None => fields.push((name.to_string(), optional, r#type)),
            }
        }

        fn flush(
            binder: &mut Binder,
            syntax: &ObjectLiteralExpression,
            run: &mut Vec<(String, BoundExpression)>,
            parts: &mut Vec<BoundExpression>,
            fields: &mut Vec<(String, bool, ASLType)>,
            typed: &mut bool,
        ) {
            if run.is_empty() {
                return;
            }
            let any = binder.types.any();
            let literal = bound!(BoundObjectLiteral { set_members: std::mem::take(run), set_type: any.clone(), set_span: syntax.span });
            let written = binder.typed(literal.into());
            if let Some(natural) = binder.natural_type(&written).and_then(|t| t.as_aggregate()) {
                for field in natural.definition().members().into_iter().filter_map(|m| m.as_field().cloned()) {
                    add(fields, field.name(), false, field.r#type());
                }
                let shaped = binder.convert(written, &natural.into(), syntax.span);
                parts.push(binder.convert(shaped, &any, syntax.span));
                return;
            }

            *typed = false;
            parts.push(binder.convert(written, &any, syntax.span));
        }

        for member in &syntax.members {
            if !member.spread {
                if run.iter().any(|(key, _)| *key == member.key) {
                    self.report(DiagId::DuplicateMember, member.key_span, format!("'{}' is given twice in this object", member.key));
                }

                let value = self.bind_expression(member.value.as_ref());
                run.push((member.key.clone(), value));
                continue;
            }

            flush(self, syntax, &mut run, &mut parts, &mut fields, &mut typed);
            let bound = self.bind_expression(member.value.as_ref());
            let spread = self.plain(bound);
            if spread.is_error() {
                return self.make_error(syntax.span);
            }
            match Self::shape_of(&spread.r#type()) {
                Some(shape) => {
                    for field in shape.members().into_iter().filter_map(|m| m.as_field().cloned()) {
                        add(&mut fields, field.name(), field.is_optional(), field.r#type());
                    }
                }
                None => typed = false,
            }

            let any = self.types.any();
            parts.push(self.convert(spread, &any, member.span));
        }

        flush(self, syntax, &mut run, &mut parts, &mut fields, &mut typed);
        let count = parts.len();
        let any = self.types.any();
        let merged: BoundExpression = bound!(BoundObjectSpread {
            set_parts: bound!(BoundArrayCreation {
                set_element_type: any.clone(),
                set_elements: parts,
                set_length: Some(bound!(BoundLiteral { set_type: self.types.int(), set_int_value: count as i64, set_span: syntax.span }).into()),
                set_type: self.types.array(&any, 1).into(),
                set_span: syntax.span,
            })
            .into(),
            set_type: any.clone(),
            set_span: syntax.span,
        })
        .into();

        if typed {
            let shape: ASLType = self.object_type_optional(&fields).into();
            self.convert_explicit(merged, &shape, syntax.span)
        } else {
            merged
        }
    }

    pub(crate) fn bind_array_literal(&mut self, syntax: &ArrayLiteralExpression) -> BoundExpression {
        let mut elements: Vec<BoundExpression> = Vec::with_capacity(syntax.elements.len());
        for (i, e) in syntax.elements.iter().enumerate() {
            let bound = self.bind_expression(Some(e));
            elements.push(if syntax.spreads.len() > i && syntax.spreads[i] { self.spread_part(bound) } else { bound });
        }
        let literal = bound!(BoundArrayLiteral {
            set_elements: elements,
            set_splices_arrays: syntax.splices_arrays,
            set_spreads: syntax.spreads.clone(),
            set_type: self.types.any(),
            set_span: syntax.span,
        });
        self.typed(literal.into())
    }

    /// One name of a destructuring declaration, read from the value it holds by that value's type: a field (an
    /// `any`'s too), an item (an array's, a list's, a tuple's...), or the rest; its default when that is null.
    pub(crate) fn bind_destructured(&mut self, syntax: &DestructuredExpression) -> BoundExpression {
        if let Some(written) = &syntax.whole_as {
            let value = self.bind_expression(syntax.source.as_ref());
            let r#type = self.resolve_type_syntax(Some(written));
            return self.convert(value, &r#type, syntax.span);
        }

        let source = self.bind_expression(syntax.source.as_ref());
        if source.is_error() {
            return source;
        }
        let at = syntax.span;
        let number = |value: i32| -> Expression {
            Expression::LiteralExpression(Rc::new(LiteralExpression { literal: TokenKind::IntLiteral, text: value.to_string(), span: at }))
        };
        let text = |value: &str| -> Expression {
            Expression::LiteralExpression(Rc::new(LiteralExpression {
                literal: TokenKind::StringLiteral,
                text: format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")),
                span: at,
            }))
        };
        let field = |key: &str| -> Expression {
            let mut chars = key.chars();
            let plain = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && key.chars().all(|c| c.is_alphanumeric() || c == '_');
            if plain {
                Expression::MemberAccessExpression(Rc::new(MemberAccessExpression {
                    target: syntax.source.clone(),
                    name: key.to_string(),
                    name_span: at,
                    span: at,
                    ..Default::default()
                }))
            } else {
                Expression::ElementAccessExpression(Rc::new(ElementAccessExpression { target: syntax.source.clone(), indices: vec![text(key)], span: at }))
            }
        };
        let call = |target: Option<Expression>, name: &str, arguments: Vec<Expression>| -> Expression {
            Expression::InvocationExpression(Rc::new(InvocationExpression {
                target: Some(Expression::MemberAccessExpression(Rc::new(MemberAccessExpression {
                    target,
                    name: name.to_string(),
                    name_span: at,
                    span: at,
                    ..Default::default()
                }))),
                arguments: arguments.into_iter().map(|a| Rc::new(ArgumentSyntax { value: Some(a), span: at, ..Default::default() })).collect(),
                span: at,
                ..Default::default()
            }))
        };

        let source_type = source.r#type();
        let is_list = source_type.as_array().is_some_and(|a| a.rank() == 1);
        let mut read: Expression;
        if syntax.is_rest && syntax.is_item {
            // The items from its index on: an array's (an `any`'s read as one), any other collection's made an array first
            read = if is_list || source_type.kind() == TypeKind::Any {
                call(syntax.source.clone(), "slice", vec![number(syntax.index)])
            } else {
                let listed = Expression::ArrayLiteralExpression(Rc::new(ArrayLiteralExpression {
                    elements: syntax.source.clone().into_iter().collect(),
                    spreads: vec![true],
                    span: at,
                    ..Default::default()
                }));
                call(Some(listed), "slice", vec![number(syntax.index)])
            };
        } else if syntax.is_rest {
            // The fields the others do not take: an object type's as an object of them, an `any`'s found when it runs
            if source_type.kind() == TypeKind::Any {
                let Some(objects) = self.objects_class() else {
                    return self.make_error(at);
                };
                let Some(omit) = objects.lookup("omit").into_iter().find_map(|m| m.as_method().cloned()) else {
                    return self.make_error(at);
                };

                let names = Expression::ArrayLiteralExpression(Rc::new(ArrayLiteralExpression {
                    elements: syntax.taken.iter().map(|t| text(t)).collect(),
                    span: at,
                    ..Default::default()
                }));
                let keys = self.bind_expression(Some(&names));
                let strings: ASLType = self.types.array(&self.types.string(), 1).into();
                let keys = self.convert(keys, &strings, at);
                return bound!(BoundCall {
                    set_method: omit,
                    set_static_owner: Some(self.types.aggregate(&objects, &[]).into()),
                    set_type: self.types.any(),
                    set_span: at,
                    set_arguments: vec![BoundArgument::new(source, ParameterMode::Value), BoundArgument::new(keys, ParameterMode::Value)],
                })
                .into();
            }

            let Some(fields) = self.compilation.shape_fields(&source_type) else {
                self.report(DiagId::BadDestructure, at, format!("the rest of a '{}' cannot be told: an object type's or an any's can", source_type));
                return self.make_error(at);
            };

            read = Expression::ObjectLiteralExpression(Rc::new(ObjectLiteralExpression {
                members: fields
                    .iter()
                    .filter(|f| !syntax.taken.contains(&f.name))
                    .map(|f| Rc::new(ObjectMemberSyntax { key: f.name.clone(), key_span: at, value: Some(field(&f.name)), span: at, ..Default::default() }))
                    .collect(),
                span: at,
            }));
        } else if let Some(key) = &syntax.key {
            read = field(key);
        } else {
            // An item: an array's past its end is null when it has a default (`at`), as TypeScript's undefined
            read = if is_list && syntax.default.is_some() {
                call(syntax.source.clone(), "at", vec![number(syntax.index)])
            } else {
                Expression::ElementAccessExpression(Rc::new(ElementAccessExpression { target: syntax.source.clone(), indices: vec![number(syntax.index)], span: at }))
            };
        }

        if let Some(fallback) = &syntax.default {
            read = Expression::BinaryExpression(Rc::new(BinaryExpression {
                operator: TokenKind::QuestionQuestion,
                left: Some(read),
                right: Some(fallback.clone()),
                span: at,
            }));
        }

        self.bind_expression(Some(&read))
    }

    /// What is spread into an array literal, as an array: an array as it is, a string its characters, any other
    /// collection its items (`Arrays.from`); an `any` read as an array when the literal is made.
    pub(crate) fn spread_part(&mut self, spread: BoundExpression) -> BoundExpression {
        let spread_type = spread.r#type();
        if spread.is_error() || spread_type.as_array().is_some_and(|a| a.rank() == 1) || spread_type.kind() == TypeKind::Any {
            return spread;
        }
        if spread_type.kind() == TypeKind::String {
            let chars: ASLType = self.types.array(&self.types.char(), 1).into();
            let span = spread.span();
            return self.convert_explicit(spread, &chars, span);
        }

        let walk = bound!(BoundForeach { set_collection: spread.clone(), set_span: spread.span() });
        let item = self.resolve_element_type(&walk, &ForeachStatement { span: spread.span(), ..Default::default() });
        if item.is_error() {
            return self.make_error(spread.span());
        }
        let Some(iterable) = self.compilation.find_type("System.Collections.Iterable", 1) else {
            return self.make_error(spread.span());
        };
        let Some(from) = self.array_methods("from").first().and_then(|m| m.as_method().cloned()) else {
            return self.make_error(spread.span());
        };

        let holder = from.container().and_then(|c| c.as_type().cloned()).expect("a holder type");
        let wanted: ASLType = self.types.aggregate(&iterable, std::slice::from_ref(&item)).into();
        let span = spread.span();
        let argument = self.convert(spread, &wanted, span);
        bound!(BoundCall {
            set_method: from,
            set_method_type_arguments: vec![item.clone()],
            set_static_owner: Some(self.types.aggregate(&holder, &[]).into()),
            set_arguments: vec![BoundArgument::new(argument, ParameterMode::Value)],
            set_type: self.types.array(&item, 1).into(),
            set_span: span,
        })
        .into()
    }

    // Whether an element of an array literal is spread, and what each of its items is then
    pub(crate) fn is_spread(listed: &BoundArrayLiteral, index: usize) -> bool {
        let spreads = listed.spreads();
        spreads.len() > index && spreads[index]
    }

    pub(crate) fn spread_item(&self, spread: &BoundExpression) -> ASLType {
        match spread.r#type().as_array().filter(|a| a.rank() == 1) {
            Some(array) => array.element(),
            None => self.types.any(),
        }
    }

    pub(crate) fn accessors_in(members: &[Symbol]) -> (Option<MethodSymbol>, Option<MethodSymbol>) {
        let mut getter: Option<MethodSymbol> = None;
        let mut setter: Option<MethodSymbol> = None;

        for member in members {
            let Some(method) = member.as_method() else {
                continue;
            };
            if method.is_property_get() {
                if getter.is_none() {
                    getter = Some(method.clone());
                }
            } else if method.is_property_set() && setter.is_none() {
                setter = Some(method.clone());
            }
        }

        (getter, setter)
    }

    pub(crate) fn property_type(&self, getter: Option<&MethodSymbol>, setter: Option<&MethodSymbol>, through: Option<&ASLType>) -> ASLType {
        if let Some(getter) = getter {
            return self.substituted(&getter.return_type(), through);
        }
        match setter.map(|s| s.parameters()) {
            Some(parameters) if !parameters.is_empty() => self.substituted(&parameters[0].r#type(), through),
            _ => self.types.error(),
        }
    }

    /// A `const` field is never written (every read is its value, folded in: a write would be lost
    /// silently); a `final` one is settled unless we are in the constructor that settles it.
    pub(crate) fn field_category(&self, field: &FieldSymbol) -> ValueCategory {
        if field.is_constant() || (field.modifiers().has_flag(Modifier::Final) && !self.final_is_settable(field)) {
            ValueCategory::ReadOnly
        } else {
            ValueCategory::Variable
        }
    }

    /// Whether a `final` field may be assigned from where we are.
    ///
    /// True only inside a constructor of the type that declares it, which is what makes the guarantee
    /// worth having: everywhere else in the program the field is settled.
    pub(crate) fn final_is_settable(&self, field: &FieldSymbol) -> bool {
        self.method.as_ref().is_some_and(|m| m.kind() == SymbolKind::Constructor)
            && field.container().and_then(|c| c.as_type().cloned()) == self.r#type
    }
}
