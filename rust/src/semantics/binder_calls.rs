use std::collections::HashMap;
use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, note, note_in, Binder};
use crate::semantics::binder_overloads::ArgumentList;
use crate::semantics::bound_tree::*;
use crate::semantics::builtins::Builtins;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::syntax::expressions::{
    ArgumentSyntax, ArrayCreationExpression, ElementAccessExpression, Expression, InvocationExpression, LiteralExpression, ObjectCreationExpression,
};
use crate::syntax::node::{ArgumentPlacement, Modifier, ParameterMode, TypeSyntax};

/// Binding a call, and making the thing a call is made on.
impl Binder {
    /// Binds a call.
    ///
    /// A call is resolved from the **syntax** of its target, not from a bound method group: a name
    /// denoting several overloads has no single type, so binding it first would have to invent one.
    pub(crate) fn bind_invocation(&mut self, syntax: &InvocationExpression) -> BoundExpression {
        // `<View>`, `<Pressable>`: the host's own components are calls, not components with hooks
        if let Some(native) = &syntax.native {
            if let Some(tag) = &native.target {
                if self.is_native_component(tag) {
                    return self.bind_invocation(native);
                }
            }
        }

        if let Some(Expression::SuperExpression(_)) = &syntax.target {
            return self.bind_super_constructor_call(syntax);
        }

        let mut name = String::new();
        let mut name_span = syntax.span;
        let mut receiver: Option<BoundExpression> = None;
        let mut static_owner: Option<ASLType> = None;
        let mut candidates: Vec<Symbol> = Vec::new();
        let mut callee: Option<BoundExpression> = None;
        let mut array: Option<BoundExpression> = None;

        match &syntax.target {
            Some(Expression::MemberAccessExpression(access)) => {
                name = access.name.clone();
                name_span = access.name_span;

                // The receiver comes first, and the arguments only after it: `handler.Connect(OnHit)`
                // names a METHOD, and binding the arguments eagerly would resolve it as a value and fail.
                // `Lib.Words.Shout(...)`: a module's own function, called through the module
                let holder = self.module_path_of(access.target.as_ref()).and_then(|module| self.loose_holder_with(&module, &name));
                let bound_receiver = match holder {
                    Some(holder) => bound!(BoundTypeExpression {
                        set_type: self.types.aggregate(&holder, &[]).into(),
                        set_referenced: holder,
                        set_span: access.target.as_ref().map_or(syntax.span, |t| t.span()),
                    })
                    .into(),
                    None => self.bind_expression(access.target.as_ref()),
                };
                if bound_receiver.is_error() {
                    return self.make_error(syntax.span);
                }

                if let BoundExpression::TypeExpression(type_expression) = &bound_receiver {
                    let referenced = type_expression.referenced();
                    candidates.extend(referenced.lookup(&name));

                    // `Object.values(o)`, `Object.entries(o)`: what Object has beyond keys is System.Objects's
                    if candidates.is_empty()
                        && referenced.name() == Builtins::OBJECT_NAME
                        && referenced.container().is_none_or(|c| c.name() == Builtins::SYSTEM_MODULE)
                    {
                        let objects = self.library_methods("Objects", &name);
                        if !objects.is_empty() {
                            candidates.extend(objects);
                        }
                    }

                    // `String.format("{0}", x)`, `String.join(", ", parts)`: string's static helpers are
                    // System.Text.Strings's, as C#'s are string's
                    if referenced.is_built_in()
                        && referenced.name() == Builtins::STRING_NAME
                        && !candidates.iter().any(|c| c.is_static())
                    {
                        if let Some(strings) = self.compilation.find_type("System.Text.Strings", 0) {
                            let helpers: Vec<Symbol> = strings
                                .lookup(&name)
                                .into_iter()
                                .filter(|m| m.as_method().is_some() && m.is_static() && m.modifiers().has_flag(Modifier::Public))
                                .collect();
                            if !helpers.is_empty() {
                                candidates.clear();
                                candidates.extend(helpers);
                            }
                        }
                    }

                    // Kept: a static call has no receiver, but `Counter<int>.Bump()` still says which one.
                    static_owner = Some(bound_receiver.r#type());
                    receiver = None;
                } else {
                    let receiver_type = bound_receiver.r#type();
                    candidates.extend(self.lookup_members(Some(&receiver_type), &name));
                    receiver = Some(bound_receiver.clone());

                    // `items.map(f)`: what an array is asked for (it has only its length) is System.Arrays's, as
                    // TypeScript's arrays have it, called with the array first
                    if candidates.is_empty() && receiver_type.kind() == TypeKind::Array {
                        let methods = self.array_methods(&name);
                        if !methods.is_empty() {
                            let holder = methods[0].container().and_then(|c| c.as_type().cloned()).expect("a holder type");
                            candidates.extend(methods);
                            array = receiver.take();
                            static_owner = Some(self.types.aggregate(&holder, &[]).into());
                        }
                    }

                    // `text.padStart(3, "0")`: what a string has beyond its own methods is System.Texts's, called with the
                    // string first
                    if candidates.is_empty() && receiver_type == self.types.string() {
                        let texts = self.library_methods("Texts", &name);
                        if !texts.is_empty() {
                            let holder = texts[0].container().and_then(|c| c.as_type().cloned()).expect("a holder type");
                            candidates.extend(texts);
                            array = receiver.take();
                            static_owner = Some(self.types.aggregate(&holder, &[]).into());
                        }
                    }

                    // `typeof(Mob).getFields()`: reflection is System.Types's, called with the type first
                    let handle = receiver_type.as_aggregate().is_some_and(|a| {
                        let definition = a.definition();
                        definition.is_built_in() && definition.name() == Builtins::TYPE_HANDLE_NAME
                    });
                    if candidates.is_empty() && handle {
                        let reflection = self.library_methods("Types", &name);
                        if !reflection.is_empty() {
                            let holder = reflection[0].container().and_then(|c| c.as_type().cloned()).expect("a holder type");
                            candidates.extend(reflection);
                            array = receiver.take();
                            static_owner = Some(self.types.aggregate(&holder, &[]).into());
                        }
                    }

                    // `text.toUpper()` with `text` an `any`: found by what it holds when it runs
                    if let Some(dynamic) = receiver.clone().filter(|r| r.r#type() == self.types.any()) {
                        return self.bind_dynamic_call(syntax, dynamic, &name, name_span);
                    }
                }

                // A field or property holding a delegate, reached through whatever holds it. A method of
                // the same name wins — `x.F()` calls the method `F`, and the field is reached by naming
                // it in a variable first.
                if !candidates.is_empty() && !candidates.iter().any(|c| c.as_method().is_some_and(|m| m.kind() == SymbolKind::Method)) {
                    callee = Some(self.bind_expression(syntax.target.as_ref()));
                }
            }
            Some(Expression::NameExpression(named)) if self.find_local(&named.name).is_some() || self.find_parameter(&named.name).is_some() => {
                // A local or parameter in call position is a delegate being invoked, not a method name.
                callee = Some(self.bind_expression(syntax.target.as_ref()));
            }
            Some(Expression::NameExpression(field)) if self.is_delegate_field(&field.name) => {
                // A field holding a delegate, named bare: a static of this class, or a variable of the
                // script's (`Fn sq = (int x) { … }; sq(3)`). A method of the same name would win.
                callee = Some(self.bind_expression(syntax.target.as_ref()));
            }
            Some(Expression::NameExpression(_)) => {}
            _ => {
                // Anything else — an element of an array of delegates, the result of a call, a
                // parenthesised choice between two — can only be a value, so it is bound and then asked
                // whether it is callable.
                callee = Some(self.bind_expression(syntax.target.as_ref()));
            }
        }

        let mut arguments = self.bind_arguments(&syntax.arguments);
        if let Some(array) = &array {
            arguments = Self::with_first(array, &arguments);
        }

        for argument in Self::type_arguments_of(syntax.target.as_ref()) {
            let resolved = self.resolve_type_syntax(Some(argument));
            arguments.explicit_type_arguments.push(resolved);
        }

        if let Some(callee) = callee {
            return self.bind_delegate_call(callee, &arguments, syntax);
        }

        if let Some(Expression::NameExpression(bare)) = &syntax.target {
            name = bare.name.clone();
            name_span = bare.span;

            // A bare call names a static method on the enclosing type — an instance one needs
            // `self.`, for the same reason a field does. Then what this file imported from a type,
            // so a method of your own always wins and an import cannot quietly take over a name.
            if let Some(own) = &self.r#type {
                candidates.extend(own.lookup(&name));
            }

            if candidates.is_empty() {
                candidates.extend(self.compilation.imported_members(&self.file, &name));
            }

            // The public functions the System module declares outside any class (setTimeout,
            // queueMicrotask...) are named bare everywhere, as its types are
            if candidates.is_empty() {
                if let Some(system) = self.compilation.modules().get(Builtins::SYSTEM_MODULE).cloned() {
                    if let Some(global) = self.loose_holder_with(&system, &name) {
                        candidates.extend(
                            global.members().into_iter().filter(|m| m.is_static() && m.modifiers().has_flag(Modifier::Public) && m.name() == name),
                        );
                    }
                }
            }

            if candidates.is_empty() {
                let instance = self.r#type.is_some() && !self.lookup_members(Some(&self.self_type()), &name).is_empty();
                let mut notes = self.report(DiagId::UnknownName, name_span, format!("no method '{}' in scope", name));
                if instance {
                    notes.push(note(format!("'{}' is an instance method; write 'self.{}(...)'", name, name)));
                }

                drop(notes);
                return self.make_error(syntax.span);
            }
        }

        if candidates.is_empty() {
            // The type it was written through, receiver or not: a static call has no receiver, and
            // "'<type>' has no method" tells nobody which type was meant.
            let through = receiver
                .as_ref()
                .map(|r| r.r#type().to_string())
                .or_else(|| static_owner.as_ref().map(|s| s.to_string()))
                .unwrap_or_else(|| "<type>".to_string());
            self.report(DiagId::UnknownMember, name_span, format!("'{}' has no method '{}'", through, name));
            return self.make_error(syntax.span);
        }

        let resolved = self.bind_resolved_call(syntax, &candidates, &arguments, &name, name_span, receiver, static_owner);
        match &syntax.native {
            Some(native) => self.keep_component_props(resolved, native),
            None => resolved,
        }
    }

    /// System.Arrays's public functions of a name: the methods an array has.
    pub(crate) fn array_methods(&self, name: &str) -> Vec<Symbol> {
        self.library_methods("Arrays", name)
    }

    // The public statics of that name of one of System's classes (Arrays, Texts, Objects)
    pub(crate) fn library_methods(&self, holder: &str, name: &str) -> Vec<Symbol> {
        let holds = self.compilation.modules().get(Builtins::SYSTEM_MODULE).and_then(|system| system.types().into_iter().find(|t| t.name() == holder));
        match holds {
            None => Vec::new(),
            Some(holds) => holds
                .lookup(name)
                .into_iter()
                .filter(|m| m.as_method().is_some() && m.is_static() && m.modifiers().has_flag(Modifier::Public))
                .collect(),
        }
    }

    /// The arguments with one put before them: the array a method of System.Arrays is called on.
    pub(crate) fn with_first(first: &BoundExpression, rest: &ArgumentList) -> ArgumentList {
        let mut made = ArgumentList::new();
        made.add_value(first.clone(), ParameterMode::Value, first.span());
        for i in 0..rest.count() {
            made.add(
                rest.values[i].clone(),
                rest.modes[i],
                rest.spans[i],
                &rest.names[i],
                rest.from_group[i],
                &rest.labels[i],
                rest.may_be_not_given[i],
                rest.spare[i],
            );
        }

        for position in &rest.group_positions {
            made.group_positions.push(position + 1);
        }

        made.expanded = rest.expanded.as_ref().map(|expanded| Box::new(Self::with_first(first, expanded)));
        made
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bind_resolved_call(
        &mut self,
        syntax: &InvocationExpression,
        candidates: &[Symbol],
        arguments: &ArgumentList,
        name: &str,
        name_span: Span,
        receiver: Option<BoundExpression>,
        static_owner: Option<ASLType>,
    ) -> BoundExpression {
        // The type the call was written through, receiver or not. A static call names a closed
        // generic by its arguments, and those decide the parameter types as much as a receiver's.
        let receiver_type = receiver.as_ref().map(|r| r.r#type()).or_else(|| static_owner.clone());
        let Some(method) = self.resolve_overload(candidates, arguments, name, name_span, receiver_type.as_ref()) else {
            return self.make_error(syntax.span);
        };

        // Checked on the chosen overload, not on the candidate list: which method a call means is
        // decided by the arguments, and only then is there something to ask about.
        self.check_accessible(Some(&Symbol::Method(method.clone())), name_span);

        let own_named = self.r#type.as_ref().is_some_and(|t| !t.lookup(name).is_empty());
        if method.is_static() && receiver.is_some() {
            self.report(DiagId::StaticThroughInstance, name_span, format!("'{}' is static; call it through the type", method.name()));
        } else if !method.is_static() && receiver.is_none() && !self.is_static && own_named {
            self.report(DiagId::InstanceThroughType, name_span, format!("'{}' belongs to an instance; write 'self.{}(...)'", method.name(), name));
        } else if !method.is_static() && receiver.is_none() && (static_owner.is_some() || self.is_static && own_named) {
            // `Hero.heal(5)`, or `heal(5)` in a static method: there is no object for it to run on
            let message = match &static_owner {
                Some(owner) => format!("'{}' belongs to an instance of '{}'; call it on one", method.name(), owner),
                None => format!("'{}' belongs to an instance, and a static method has none", method.name()),
            };
            self.report(DiagId::InstanceThroughType, name_span, message);
        }

        // A generic method returns what its own parameters say once they are known: `Id<T>(T)` called
        // with an int returns an int, not a `T`.
        let bindings: HashMap<TypeParameterSymbol, ASLType> = self.infer_method_types(&method, arguments, receiver_type.as_ref());

        let owner = self.owner_of_member(&Symbol::Method(method.clone()), receiver_type.as_ref());
        let r#type = self.types.substitute_method(&self.substituted(&method.return_type(), owner.as_ref()), &bindings);
        let method_type_arguments: Vec<ASLType> =
            method.type_parameters().iter().map(|p| bindings.get(p).cloned().unwrap_or_else(|| self.types.error())).collect();
        let built = self.build_call_arguments(&method, arguments, syntax.span, receiver_type.as_ref());
        bound!(BoundCall {
            set_target: receiver,
            set_static_owner: static_owner,
            set_method: method,
            set_type: r#type,
            set_method_type_arguments: method_type_arguments,
            set_arguments: built,
            set_span: syntax.span,
        })
        .into()
    }

    // Whether a bare name is a field and not a method: one of this class's, or one the file declared
    pub(crate) fn is_delegate_field(&self, name: &str) -> bool {
        let own = self.r#type.as_ref().map(|t| t.lookup(name)).unwrap_or_default();
        let found = if !own.is_empty() { own } else { self.compilation.imported_members(&self.file, name) };
        !found.is_empty() && found.iter().all(|m| m.as_field().is_some())
    }

    // Whether a tag's name means only methods of React.Native: bound on trial, nothing kept
    pub(crate) fn is_native_component(&mut self, target: &Expression) -> bool {
        let reported = self.compilation.diagnostics_mut().count();
        self.trial += 1;
        let bound = self.bind_expression(Some(target));
        self.trial -= 1;

        self.compilation.diagnostics_mut().truncate_to(reported);
        match &bound {
            BoundExpression::MethodReference(reference) if !reference.candidates().is_empty() => reference.candidates().iter().all(|c| {
                c.as_method()
                    .and_then(|m| m.container())
                    .and_then(|holder| holder.as_type().cloned())
                    .and_then(|holder| holder.container())
                    .is_some_and(|module| matches!(&module, Symbol::Module(m) if m.name() == "React.Native"))
            }),
            _ => false,
        }
    }

    /// `super(...)` in a constructor, which runs the base class's constructor on this object.
    ///
    /// Without it a derived type cannot initialise what it inherits except by writing every base
    /// field itself, which it can only do for the ones it can see.
    pub(crate) fn bind_super_constructor_call(&mut self, syntax: &InvocationExpression) -> BoundExpression {
        if !self.method.as_ref().is_some_and(|m| m.kind() == SymbolKind::Constructor) {
            self.report(DiagId::NotCallable, syntax.span, "'super(...)' runs the base constructor and belongs in a constructor")
                .push(note("to call a base method, write 'super.name(...)'"));
            return self.make_error(syntax.span);
        }

        let Some(base_type) = self.r#type.as_ref().and_then(|t| t.base_symbol()) else {
            let name = self.r#type.as_ref().map_or(String::new(), |t| t.name().to_string());
            self.report(DiagId::NotCallable, syntax.span, format!("'{}' has no base class to call", name));
            return self.make_error(syntax.span);
        };

        let constructors: Vec<Symbol> =
            base_type.members().into_iter().filter(|m| m.as_method().is_some_and(|m| m.kind() == SymbolKind::Constructor)).collect();

        // A base that declares none has nothing to call. Every class implicitly extends the root, so
        // without this `super()` in a class with no `extends` would bind to nothing and emit nothing.
        if constructors.is_empty() {
            self.report(DiagId::NotCallable, syntax.span, format!("'{}' declares no constructor to call", base_type.name()));
            return self.make_error(syntax.span);
        }

        let arguments = self.bind_arguments(&syntax.arguments);
        let self_type = self.self_type();
        let Some(chosen) = self.resolve_overload(&constructors, &arguments, base_type.name(), syntax.span, Some(&self_type)) else {
            return self.make_error(syntax.span);
        };

        self.check_accessible(Some(&Symbol::Method(chosen.clone())), syntax.span);

        let base = self.r#type.as_ref().and_then(|t| t.base_type()).expect("a base type");
        let built = self.build_call_arguments(&chosen, &arguments, syntax.span, Some(&self_type));
        bound!(BoundCall {
            // A Super target is what tells the generator to call directly rather than virtually —
            // required here, since a constructor is never overridden and dispatch would find this one.
            set_target: Some(bound!(BoundSuper { set_type: base, set_span: syntax.span }).into()),
            set_method: chosen,
            set_arguments: built,
            set_type: self.types.void(),
            set_span: syntax.span,
        })
        .into()
    }

    pub(crate) fn bind_delegate_call(&mut self, callee: BoundExpression, arguments: &ArgumentList, syntax: &InvocationExpression) -> BoundExpression {
        // `f(1)` with `f` an `any`: called as the function it holds when it runs
        if callee.r#type() == self.types.any() {
            let name = match &syntax.target {
                Some(Expression::NameExpression(named)) => named.name.clone(),
                Some(Expression::MemberAccessExpression(member)) => member.name.clone(),
                _ => "the value".to_string(),
            };
            return self.invoke_dynamic(callee, arguments, &name, syntax.span);
        }

        let callee_type = callee.r#type();
        let Some(signature) = Self::delegate_invoke_of(Some(&callee_type)) else {
            self.report(DiagId::NotADelegate, syntax.span, format!("'{}' is not a delegate and cannot be called", callee_type));
            return self.make_error(syntax.span);
        };

        let call = bound!(BoundDelegateCall {
            set_target: callee,
            set_invoke: signature.clone(),

            // `Maker<int>` declares `function invoke(): T`, and the call yields an int. The invoke is declared
            // on the delegate DEFINITION, so its signature means nothing until the arguments go in.
            set_type: self.substituted(&signature.return_type(), Some(&callee_type)),
            set_span: syntax.span,
        });

        // Matched the same way a method call is, so a delegate over a signature with a `{ }` group is
        // called the way that signature reads — with the rest defaulted. The alternative was a
        // delegate whose parameters are optional at the declaration and mandatory at the call, which
        // is not a signature the caller can see the shape of.
        let mut why_not = String::new();
        let mut reason = |text: String| why_not = text;
        let (mut slots, mut varargs) = (Vec::new(), Vec::new());
        let matched = Self::match_arguments(&signature, &Self::arguments_for(&signature, arguments), &mut slots, &mut varargs, Some(&mut reason));
        if !matched {
            self.report(DiagId::NoMatchingOverload, syntax.span, format!("'{}' {}", callee_type, why_not));
            return call.into();
        }

        call.set_arguments(self.build_call_arguments(&signature, arguments, syntax.span, Some(&callee_type)));
        call.into()
    }

    pub(crate) fn type_arguments_of(target: Option<&Expression>) -> &[TypeSyntax] {
        match target {
            Some(Expression::MemberAccessExpression(access)) => &access.type_arguments,
            Some(Expression::NameExpression(name)) => &name.type_arguments,
            _ => &[],
        }
    }

    /// Binds the arguments of one call, both readings of a trailing brace included.
    pub(crate) fn bind_arguments(&mut self, syntax: &[Rc<ArgumentSyntax>]) -> ArgumentList {
        let mut arguments = ArgumentList::new();

        for argument in syntax {
            if argument.is_spread && argument.placement == ArgumentPlacement::Positional {
                self.spread_items(&mut arguments, argument);
                continue;
            }

            if argument.is_spread {
                self.spread_into(&mut arguments, argument);
                continue;
            }

            // What is passed by `ref` or `out` is the variable, written by the call (BinderNarrowing)
            let written = matches!(argument.mode, ParameterMode::Ref | ParameterMode::Out);
            let value = if written { self.bind_place(argument.value.as_ref()) } else { self.bind_expression(argument.value.as_ref()) };
            if written {
                self.forget(&value);
            }
            let group = match argument.placement {
                ArgumentPlacement::Attribute => ArgumentList::ANY_GROUP,
                ArgumentPlacement::Group => 1,
                _ => 0,
            };
            arguments.add(value, argument.mode, argument.span, &argument.name, group, &argument.label, false, false);
        }

        // Markup with a `{...spread}`: a prop given again wins over what came before, as in TypeScript (no braces to expand)
        if syntax.iter().any(|a| a.is_spread && a.placement != ArgumentPlacement::Positional) {
            return self.overridden(&arguments);
        }

        self.expand_groups(syntax, &mut arguments);
        arguments
    }

    /// `f(...items)`: a tuple's items each the argument at its place (it is read once for each: a name); anything else
    /// whose items can be walked goes into the `...rest` parameter, item by item.
    pub(crate) fn spread_items(&mut self, arguments: &mut ArgumentList, argument: &ArgumentSyntax) {
        let bound = self.bind_expression(argument.value.as_ref());
        let value = self.plain(bound);
        if value.is_error() {
            arguments.add_value(value, ParameterMode::Value, argument.span);
            return;
        }

        if let Some(items) = value.r#type().as_array().and_then(|a| a.items().map(|i| i.len())) {
            if self.reference_of(Some(&value)).is_none() {
                self.report(DiagId::CannotConvert, argument.span, "a tuple spread is read once for each item: name it first (`const pair = ...;` then `f(...pair)`)");
                arguments.add_value(self.make_error(argument.span), ParameterMode::Value, argument.span);
                return;
            }

            for i in 0..items {
                let index = Expression::LiteralExpression(Rc::new(LiteralExpression { literal: TokenKind::IntLiteral, text: i.to_string(), span: argument.span }));
                let element = Expression::ElementAccessExpression(Rc::new(ElementAccessExpression {
                    target: argument.value.clone(),
                    indices: vec![index],
                    span: argument.span,
                }));
                let read = self.bind_expression(Some(&element));
                arguments.add_value(read, ParameterMode::Value, argument.span);
            }

            return;
        }

        let part = self.spread_part(value);
        let spread = if part.is_error() {
            part
        } else {
            bound!(BoundSpreadArgument { set_type: part.r#type(), set_operand: part, set_span: argument.span }).into()
        };
        arguments.add_value(spread, ParameterMode::Value, argument.span);
    }

    /// `<View {...rest} />`: every field of a value of an object type, each a prop as if written there (an optional
    /// one only when it holds something: TypeScript's spread of an optional property). Extra fields go nowhere, as a
    /// spread's are never checked as excess.
    pub(crate) fn spread_into(&mut self, arguments: &mut ArgumentList, argument: &ArgumentSyntax) {
        let bound = self.bind_expression(argument.value.as_ref());
        let value = self.plain(bound);
        if value.is_error() {
            return;
        }

        let Some(shape) = Self::shape_of(&value.r#type()) else {
            let message = if value.r#type().kind() == TypeKind::Any {
                "a spread is of an object type: give it one (`const props: ViewProps = ...`)".to_string()
            } else {
                format!("spread types may only be created from object types, and '{}' is none", value.r#type())
            };
            self.report(DiagId::CannotConvert, argument.span, message);
            return;
        };

        if self.reference_of(Some(&value)).is_none() {
            self.report(DiagId::CannotConvert, argument.span, "a spread reads its value once for each field: name it first (`const props = ...;` then `{...props}`)");
            return;
        }

        for field in shape.members().into_iter().filter_map(|m| m.as_field().cloned()).filter(|f| !f.is_static()) {
            let read = bound!(BoundFieldAccess {
                set_target: Some(value.clone()),
                set_field: field.clone(),
                set_type: field.r#type(),
                set_span: argument.span,
                set_category: ValueCategory::Value,
            });
            arguments.add(read.into(), ParameterMode::Value, argument.span, field.name(), ArgumentList::ANY_GROUP, "", field.is_optional(), true);
        }
    }

    /// A prop given more than once with a spread among them, as one: the later wins, an optional field of a spread only
    /// when it holds something (`spread.style ?? style`). A prop written before a spread that always has it is
    /// overwritten, and said so (TypeScript's 2783).
    pub(crate) fn overridden(&mut self, arguments: &ArgumentList) -> ArgumentList {
        let mut merged = ArgumentList::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for i in 0..arguments.count() {
            let name = &arguments.names[i];
            let known = if name.is_empty() || arguments.from_group[i] != ArgumentList::ANY_GROUP { None } else { at.get(name).copied() };
            let Some(known) = known.filter(|&k| arguments.spare[i] || merged.spare[k]) else {
                if !name.is_empty() && arguments.from_group[i] == ArgumentList::ANY_GROUP {
                    at.entry(name.clone()).or_insert(merged.count());
                }
                merged.add(
                    arguments.values[i].clone(),
                    arguments.modes[i],
                    arguments.spans[i],
                    name,
                    arguments.from_group[i],
                    &arguments.labels[i],
                    arguments.may_be_not_given[i],
                    arguments.spare[i],
                );
                continue;
            };

            let later = arguments.values[i].clone();
            if arguments.may_be_not_given[i] {
                let held = later.r#type().as_nullable().map(|n| n.element()).unwrap_or_else(|| later.r#type());
                let still_maybe = merged.may_be_not_given[known];
                let right = self.convert(merged.values[known].clone(), &held, merged.spans[known]);
                merged.values[known] = bound!(BoundBinary {
                    set_operator: TokenKind::QuestionQuestion,
                    set_type: if still_maybe { later.r#type() } else { held },
                    set_left: later,
                    set_right: right,
                    set_span: arguments.spans[i],
                })
                .into();
                merged.spare[known] = merged.spare[known] && arguments.spare[i];
                continue;
            }

            if !merged.spare[known] {
                self.report(DiagId::DuplicateMember, merged.spans[known], format!("'{}' is specified more than once, so this usage will be overwritten", name))
                    .push(Note::new(arguments.spans[i], "this spread always has it"));
            }

            merged.values[known] = later;
            merged.spans[known] = arguments.spans[i];
            merged.may_be_not_given[known] = false;
            merged.spare[known] = arguments.spare[i];
        }

        merged
    }

    /// Builds the second reading of a call that wrote `{ … }` where an argument goes.
    ///
    /// A brace there is two things at once: an object literal, and one of the call's named groups written
    /// the way the declaration writes it — `Rect(3, { fill: "#" })`. Nothing here decides which;
    /// both readings are built and the method the call reaches picks one. The values are bound
    /// **once** and shared, so a bad expression inside the braces is reported once.
    pub(crate) fn expand_groups(&mut self, syntax: &[Rc<ArgumentSyntax>], arguments: &mut ArgumentList) {
        let mut braces: Vec<usize> = Vec::new();
        for i in 0..syntax.len().min(arguments.count()) {
            if syntax[i].name.is_empty()
                && syntax[i].mode == ParameterMode::Value
                && (matches!(syntax[i].value, Some(Expression::ObjectLiteralExpression(_))) && matches!(arguments.values[i], BoundExpression::ObjectLiteral(_))
                    || self.is_given_props(&arguments.values[i]))
            {
                braces.push(i);
            }
        }

        if braces.is_empty() {
            return;
        }

        let mut expanded = ArgumentList::new();

        // The arguments that are not braces keep their order, because they are positional and the
        // order is what they are. Each group's members follow, tagged with which group they came out
        // of — a name means nothing without that, since two groups may both have a `width`.
        let mut slot_of = vec![0i32; braces.len()];
        let mut slot = 0;
        let mut next_brace = 0;

        for i in 0..arguments.count() {
            if next_brace < braces.len() && braces[next_brace] == i {
                slot_of[next_brace] = slot;
                next_brace += 1;
                slot += 1;
                continue;
            }

            expanded.add(arguments.values[i].clone(), arguments.modes[i], arguments.spans[i], &arguments.names[i], 0, &arguments.labels[i], false, false);

            if arguments.names[i].is_empty() {
                slot += 1;
            }
        }

        for (g, &brace) in braces.iter().enumerate() {
            let at = arguments.spans[brace];
            if let BoundExpression::ObjectLiteral(group) = &arguments.values[brace] {
                for (key, value) in group.members() {
                    expanded.add(value, ParameterMode::Value, at, &key, (g + 1) as u8, "", false, false);
                }
            } else {
                // A value of an object type (`f(n, opts)`): each of its fields, read off it, an optional one taking the
                // parameter's default where it holds none
                let given = arguments.values[brace].clone();
                let definition = given.r#type().as_aggregate().expect("an object type").definition();
                for field in definition.members().into_iter().filter_map(|m| m.as_field().cloned()).filter(|f| !f.is_static()) {
                    let read = bound!(BoundFieldAccess {
                        set_target: Some(given.clone()),
                        set_field: field.clone(),
                        set_type: field.r#type(),
                        set_span: at,
                        set_category: ValueCategory::Value,
                    });
                    expanded.add(read.into(), ParameterMode::Value, at, field.name(), (g + 1) as u8, "", field.is_optional(), true);
                }
            }

            expanded.group_positions.push(slot_of[g]);
        }

        arguments.expanded = Some(Box::new(expanded));
    }

    // A value of an object type that is read again as often as it has fields: a local, a parameter, `self`, or a field
    // of one (anything else would run once per field)
    pub(crate) fn is_given_props(&self, value: &BoundExpression) -> bool {
        value.r#type().as_aggregate().is_some_and(|a| a.definition().is_shape()) && self.reference_of(Some(value)).is_some()
    }

    pub(crate) fn bind_object_creation(&mut self, syntax: &ObjectCreationExpression) -> BoundExpression {
        let r#type = self.resolve_type_syntax(syntax.r#type.as_ref());
        if r#type.is_error() {
            return self.make_error(syntax.span);
        }

        let Some(aggregate) = r#type.as_aggregate() else {
            self.report(DiagId::CannotConvert, syntax.span, format!("'{}' cannot be constructed with 'new'", r#type));
            return self.make_error(syntax.span);
        };

        let definition = aggregate.definition();
        if let Some(refusal) = self.check_constructible(&definition, &r#type, syntax) {
            return refusal;
        }

        let arguments = self.bind_arguments(&syntax.arguments);
        let creation = bound!(BoundObjectCreation { set_type: r#type.clone(), set_span: syntax.span });

        let constructors: Vec<Symbol> =
            definition.members().into_iter().filter(|m| m.as_method().is_some_and(|m| m.kind() == SymbolKind::Constructor)).collect();

        if constructors.is_empty()
            || definition.aggregate_kind() == AggregateKind::Struct
                && arguments.count() == 0
                && !constructors.iter().filter_map(|c| c.as_method()).any(|m| m.parameters().is_empty())
        {
            // A struct always has an implicit zeroing constructor; a class with none declared has one
            // only when nothing is passed to it.
            if arguments.count() > 0 {
                self.report(DiagId::NoMatchingOverload, syntax.span, format!("'{}' has no constructor taking arguments", definition.name()));
                return self.make_error(syntax.span);
            }

            return creation.into();
        }

        let constructor = self.resolve_overload(&constructors, &arguments, definition.name(), syntax.span, Some(&r#type));
        creation.set_constructor(constructor.clone());
        let Some(constructor) = constructor else {
            return self.make_error(syntax.span);
        };

        self.check_accessible(Some(&Symbol::Method(constructor.clone())), syntax.span);
        creation.set_arguments(self.build_call_arguments(&constructor, &arguments, syntax.span, Some(&r#type)));
        creation.into()
    }

    /// Refuses the types `new` cannot make: an abstract one is a promise with a hole in it, an
    /// interface is all hole, and a static class is a place to put functions rather than a thing
    /// there is one of.
    pub(crate) fn check_constructible(&mut self, definition: &TypeSymbol, r#type: &ASLType, syntax: &ObjectCreationExpression) -> Option<BoundExpression> {
        let at = syntax.r#type.as_ref().map_or(syntax.span, |t| t.span());

        if definition.modifiers().has_flag(Modifier::Static) {
            self.report(DiagId::NewAbstract, at, format!("'{}' is static and cannot be constructed", r#type)).push(note_in(
                definition.span(),
                format!("call its members through the type: '{}.Member(...)'", definition.name()),
                definition.file(),
            ));
            return Some(self.make_error(syntax.span));
        }

        let is_interface = definition.aggregate_kind() == AggregateKind::Interface;
        if !definition.modifiers().has_flag(Modifier::Abstract) && !is_interface {
            return None;
        }

        self.report(
            DiagId::NewAbstract,
            at,
            format!("'{}' is {} and cannot be constructed", r#type, if is_interface { "an interface" } else { "abstract" }),
        )
        .push(note_in(
            definition.span(),
            if is_interface { "construct a class that implements it" } else { "construct a class that extends it" },
            definition.file(),
        ));
        Some(self.make_error(syntax.span))
    }

    pub(crate) fn bind_array_creation(&mut self, syntax: &ArrayCreationExpression) -> BoundExpression {
        let element = self.resolve_type_syntax(syntax.element_type.as_ref());
        if element.is_void() {
            self.report(DiagId::VoidNotAllowed, syntax.element_type.as_ref().map_or(syntax.span, |t| t.span()), "'void' cannot be an array element");
            return self.make_error(syntax.span);
        }

        let mut elements: Vec<BoundExpression> = Vec::with_capacity(syntax.elements.len());
        for value in &syntax.elements {
            let bound = self.bind_expression(Some(value));
            elements.push(self.convert(bound, &element, value.span()));
        }
        let count = elements.len();

        let bound = bound!(BoundArrayCreation {
            set_element_type: element.clone(),
            set_elements: elements,
            set_type: if element.is_error() { self.types.error() } else { self.types.array(&element, 1).into() },
            set_span: syntax.span,
        });

        if let Some(length_syntax) = &syntax.length {
            let written = self.bind_expression(Some(length_syntax));
            let int = self.types.int();
            let length = self.convert(written, &int, length_syntax.span());
            bound.set_length(Some(length.clone()));

            // A written length and a list of elements have to agree, or one of the two is a lie about
            // what the array holds.
            if syntax.has_elements {
                if let Some(constant) = Self::as_constant(Some(&length)) {
                    if constant.int_value() != count as i64 {
                        self.report(
                            DiagId::CannotConvert,
                            syntax.span,
                            format!(
                                "the length says {} and {} element{} given",
                                constant.int_value(),
                                count,
                                if count == 1 { " was" } else { "s were" }
                            ),
                        );
                    }
                }
            }
        } else {
            // `new int[] { 1, 2, 3 }` — the elements ARE the length.
            bound.set_length(Some(bound!(BoundLiteral { set_type: self.types.int(), set_int_value: count as i64, set_span: syntax.span }).into()));
        }

        bound.into()
    }
}

use crate::diagnostics::Note;
use crate::source::Span;
