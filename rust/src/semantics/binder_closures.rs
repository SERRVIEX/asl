use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::semantics::binder::{bound, note, note_in, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::expressions::AnonymousMethodExpression;
use crate::syntax::node::{Modifier, ParameterMode};

/// Anonymous methods, what they capture, and giving them a delegate to be.
impl Binder {
    /// Binds a function written where a value was expected.
    ///
    /// It becomes an ordinary class with an ordinary method: nothing below the binder knows a closure
    /// is special, which is what keeps the generator, the verifier and the backend simple.
    pub(crate) fn bind_anonymous_method(&mut self, syntax: &AnonymousMethodExpression, types: Option<&[ASLType]>, returns: Option<&ASLType>) -> BoundExpression {
        let Some(owner) = self.r#type.clone() else {
            self.report(DiagId::SelfInStatic, syntax.span, "an anonymous method needs an enclosing type");
            return self.make_error(syntax.span);
        };
        let file = Some(self.file.file());

        // Generic over every type parameter in reach (the type's, then the method's): inside `Make<T>` a
        // captured `List<T>` is a `List<int>` in the int instantiation, and the closure's layout and its
        // Invoke are made for each, as any generic type's are
        // Its name one no other member of the type has: overloads each count their closures from 0, and two
        // `then$0`s would be one type where they are instantiated
        let method_name = self.method.as_ref().map_or("body".to_string(), |m| m.name().to_string());
        let mut closure_name;
        loop {
            closure_name = format!("{}${}", method_name, self.closure_counter);
            self.closure_counter += 1;
            if !owner.members().iter().any(|m| m.name() == closure_name) {
                break;
            }
        }
        let closure_type = TypeSymbol::new(closure_name, AggregateKind::Class);
        closure_type.set_container(Some(Symbol::Type(owner.clone())));
        closure_type.set_modifiers(Modifier::Internal | Modifier::Final);
        let owners = owner.type_parameters();
        let mut type_parameters = owners.clone();
        if let Some(method) = &self.method {
            type_parameters.extend(method.type_parameters().into_iter().filter(|p| !owners.contains(p)));
        }
        closure_type.set_type_parameters(type_parameters);
        closure_type.set_inherited_type_parameters(owners.len() as i32);
        closure_type.set_span(syntax.span);
        closure_type.set_file(file.clone());
        if self.trial == 0 {
            owner.members_mut().push(Symbol::Type(closure_type.clone()));
        }

        let invoke = MethodSymbol::new(SymbolKind::Method, "invoke");
        invoke.set_container(Some(Symbol::Type(closure_type.clone())));
        invoke.set_modifiers(Modifier::Internal);
        invoke.set_span(syntax.span);
        invoke.set_file(file.clone());
        invoke.set_return_type(self.types.void());
        closure_type.members_mut().push(Symbol::Method(invoke.clone()));

        let anonymous = bound!(BoundAnonymousMethod {
            set_span: syntax.span,
            set_closure_type: Some(closure_type.clone()),
            set_invoke: invoke.clone(),
            set_is_async: syntax.is_async,
        });

        // An async one's locals, its parameters' first: every one a field of its machine
        let first_local = self.all_locals.len();

        self.push_scope();
        self.closure_scope_floor.push(self.scopes.len() - 1);
        self.closure_stack.push(anonymous.clone());

        let mut parameters: Vec<ParameterSymbol> = Vec::with_capacity(syntax.parameters.len());
        let mut parameter_locals: Vec<LocalSymbol> = Vec::with_capacity(syntax.parameters.len());
        for (i, parameter_syntax) in syntax.parameters.iter().enumerate() {
            let r#type = match types {
                Some(types) => types[i].clone(),
                None => {
                    let written = self.resolve_type_syntax(parameter_syntax.r#type.as_ref());
                    if parameter_syntax.is_varargs {
                        self.types.array(&written, 1).into()
                    } else {
                        written
                    }
                }
            };
            let parameter = ParameterSymbol::new(parameter_syntax.name.clone(), r#type, i as i32);
            parameter.set_container(Some(Symbol::Method(invoke.clone())));
            parameter.set_mode(parameter_syntax.mode);
            parameter.set_default_value(parameter_syntax.default_value.clone());
            parameter.set_is_varargs(parameter_syntax.is_varargs);
            parameter.set_span(parameter_syntax.name_span);
            parameter.set_file(file.clone());
            self.compilation.check_attributes(self.r#type.as_ref(), &self.file, &parameter_syntax.attributes);

            // An alias cannot outlive the frame it points into, and a closure can. An error rather
            // than a warning: the alternative is a dangling pointer with safe-looking syntax.
            if parameter.mode() != ParameterMode::Value {
                self.report(DiagId::RefModeMismatch, parameter_syntax.span, format!("an anonymous method cannot take '{}'", Self::mode_word(parameter.mode())))
                    .push(note("the alias would outlive the frame it points into"));
            }

            parameters.push(parameter.clone());

            let local = self.declare_local(parameter.name(), parameter.r#type(), parameter_syntax.name_span, false, false);
            local.set_is_assigned(true);
            parameter_locals.push(local);
        }

        anonymous.set_parameters(parameters.clone());
        anonymous.set_parameter_locals(parameter_locals.clone());
        invoke.set_parameters(parameters);

        let previous = self.current_closure.replace(anonymous.clone());

        // A parameter an inner function shares: copied into its box first, the name meaning the box
        self.push_scope();
        let mut boxes: Vec<BoundStatement> = Vec::new();
        for parameter_local in &parameter_locals {
            if !self.is_shared(parameter_local.name(), &parameter_local.r#type(), false) {
                continue;
            }
            let read: BoundExpression = bound!(BoundLocal {
                set_local: parameter_local.clone(),
                set_type: parameter_local.r#type(),
                set_span: parameter_local.span(),
                set_category: ValueCategory::Variable,
            })
            .into();
            if let Some((r#box, value, creation)) = self.share(&parameter_local.r#type(), Some(read), parameter_local.span()) {
                let held = self.declare_local(parameter_local.name(), r#box, parameter_local.span(), false, false);
                held.set_shared_value(Some(value));
                held.set_shared_type(Some(parameter_local.r#type()));
                held.set_is_assigned(true);
                let declaration = bound!(BoundLocalDeclaration { set_span: parameter_local.span() });
                declaration.declarations_mut().push(BoundDeclarator::new(held, Some(creation)));
                boxes.push(declaration.into());
            }
        }

        // Its awaits bound as an async function's; what its promise holds is the delegate's to say
        let outer_async = self.r#async.clone();
        if syntax.is_async {
            let any = self.types.any();
            self.r#async = self.async_library(&any);
        }
        let body_syntax = syntax.body.clone();
        let body = self.bind_inside_function(|binder| binder.bind_block(body_syntax.as_deref()));
        anonymous.set_body(Some(body.clone()));
        self.r#async = outer_async;
        if syntax.is_async {
            anonymous.locals_mut().extend(self.all_locals[first_local..].iter().cloned());
        }
        if let Some(written) = &syntax.return_type {
            let written = self.resolve_type_syntax(Some(written));
            self.returning(&anonymous, syntax, &written);
        }

        if returns == Some(&self.types.any()) {
            let any = self.types.any();
            for returned in anonymous.returns() {
                if let Some(value) = returned.value().filter(|v| matches!(v, BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_))) {
                    let span = value.span();
                    returned.set_value(Some(self.convert(value, &any, span)));
                }
            }
        }

        // `a => b => a + b`: the inner function is typed while the outer's parameters are in scope
        if let Some(returns) = returns.filter(|r| Self::delegate_invoke_of(Some(r)).is_some()) {
            for returned in anonymous.returns() {
                if let Some(BoundExpression::UntypedLambda(inner)) = returned.value() {
                    returned.set_value(Some(self.bind_untyped_lambda_to(&inner, returns, returned.span())));
                }
            }
        }

        if !boxes.is_empty() {
            boxes.extend(body.statements());
            body.set_statements(boxes);
        }

        self.pop_scope();
        self.current_closure = previous;

        self.closure_stack.pop();
        self.closure_scope_floor.pop();
        self.pop_scope();

        anonymous.set_syntax(syntax.body.clone());
        if syntax.is_arrow && self.trial == 0 {
            if let Some(arrow) = &syntax.body {
                self.arrows.insert(Rc::as_ptr(arrow) as usize);
            }
        }

        if self.trial == 0 {
            self.closures.push(anonymous.clone());
        }

        // The generated method's body, registered so it is generated like any other. Nothing below
        // the binder knows a closure is special: it is an ordinary class with an ordinary method.
        if self.trial == 0 {
            self.compilation.add_closure(&invoke, &anonymous);
        }

        // Untyped until it meets a delegate. An anonymous method has no type of its own — two
        // delegates with the same shape are different types, and picking one here would be arbitrary.
        anonymous.set_type(self.types.any());
        anonymous.into()
    }

    pub(crate) fn dynamic_lambda(&mut self, lambda: &BoundUntypedLambda) -> BoundAnonymousMethod {
        if self.trial == 0 {
            if let Some(known) = self.dynamic_lambdas.get(lambda) {
                return known.clone();
            }
        }
        let syntax = lambda.syntax();
        let mut types: Vec<ASLType> = Vec::with_capacity(syntax.parameters.len());
        for p in &syntax.parameters {
            let r#type = if p.r#type.is_some() {
                let written = self.resolve_type_syntax(p.r#type.as_ref());
                if p.is_varargs {
                    self.types.array(&written, 1).into()
                } else {
                    written
                }
            } else if p.is_varargs {
                self.types.array(&self.types.any(), 1).into()
            } else if let Some(value) = &p.default_value {
                self.bind_expression(Some(value)).r#type()
            } else {
                self.types.any()
            };
            types.push(r#type);
        }
        let any = self.types.any();
        let BoundExpression::AnonymousMethod(made) = self.bind_anonymous_method(&syntax, Some(&types), Some(&any)) else {
            panic!("an anonymous method is bound inside a type");
        };
        self.dynamic_anonymous(&made);
        if self.trial == 0 {
            self.dynamic_lambdas.insert(lambda.clone(), made.clone());
        }
        made
    }

    pub(crate) fn dynamic_anonymous(&mut self, anonymous: &BoundAnonymousMethod) -> BoundAnonymousMethod {
        if anonymous.r#type().kind() != TypeKind::Any {
            return anonymous.clone();
        }
        let any = self.types.any();
        for returned in anonymous.returns() {
            let value = match returned.value() {
                Some(value) => {
                    let span = value.span();
                    self.convert(value, &any, span)
                }
                None => bound!(BoundLiteral { set_type: any.clone(), set_is_null: true }).into(),
            };
            returned.set_value(Some(value));
        }
        let body = anonymous.body().expect("a body");
        let mut statements = body.statements();
        statements.push(bound!(BoundReturn { set_value: Some(bound!(BoundLiteral { set_type: any.clone(), set_is_null: true }).into()) }).into());
        body.set_statements(statements);

        // An async one gives back the promise of what it returns
        let returns = if anonymous.is_async() { self.promise_of(&any) } else { any.clone() };
        if anonymous.is_async() {
            self.build_closure_async(anonymous, &any);
        }
        anonymous.invoke().set_return_type(returns.clone());
        let r#type = TypeSymbol::new("$Function", AggregateKind::Delegate);
        r#type.set_container(anonymous.closure_type().map(Symbol::Type));
        let invoke = MethodSymbol::new(SymbolKind::Method, "invoke");
        invoke.set_container(Some(Symbol::Type(r#type.clone())));
        invoke.set_return_type(returns);
        let parameters: Vec<ParameterSymbol> = anonymous
            .parameters()
            .iter()
            .map(|p| {
                let copy = ParameterSymbol::new(p.name(), p.r#type(), p.ordinal());
                copy.set_container(Some(Symbol::Method(invoke.clone())));
                copy.set_default_value(p.default_value());
                copy.set_is_varargs(p.is_varargs());
                copy
            })
            .collect();
        invoke.set_parameters(parameters);
        r#type.members_mut().push(Symbol::Method(invoke));
        anonymous.set_type(self.types.aggregate(&r#type, &[]).into());
        anonymous.clone()
    }

    /// An arrow function with untyped parameters meets its delegate: bound now, its
    /// parameters the delegate's.
    pub(crate) fn bind_untyped_lambda_to(&mut self, lambda: &BoundUntypedLambda, delegate_type: &ASLType, span: Span) -> BoundExpression {
        let Some(signature) = Self::delegate_invoke_of(Some(delegate_type)) else {
            self.report(DiagId::NotADelegate, span, format!("a function needs a delegate type, and '{}' is not one", delegate_type));
            return self.make_error(span);
        };
        let syntax = lambda.syntax();
        let signature_parameters = signature.parameters();

        // Fewer is fine, as TypeScript's: a function need not take what it does not read (`onPress={() => go()}`)
        if syntax.parameters.len() > signature_parameters.len() {
            self.report(
                DiagId::HandlerMismatch,
                span,
                format!(
                    "'{}' takes {} parameter{}, and this takes {}",
                    delegate_type,
                    signature_parameters.len(),
                    if signature_parameters.len() == 1 { "" } else { "s" },
                    syntax.parameters.len()
                ),
            );
            return self.make_error(span);
        }

        let mut types: Vec<ASLType> = Vec::with_capacity(syntax.parameters.len());
        for (i, parameter) in syntax.parameters.iter().enumerate() {
            types.push(match &parameter.r#type {
                Some(written) => self.resolve_type_syntax(Some(written)),
                None => self.substituted(&signature_parameters[i].r#type(), Some(delegate_type)),
            });
        }

        let returns = self.substituted(&signature.return_type(), Some(delegate_type));
        let bound = self.bind_anonymous_method(&syntax, Some(&types), Some(&returns));
        match &bound {
            BoundExpression::AnonymousMethod(anonymous) => self.bind_anonymous_method_to(anonymous, delegate_type, span),
            _ => bound,
        }
    }

    /// Gives an anonymous method the delegate type it is being assigned to.
    pub(crate) fn bind_anonymous_method_to(&mut self, anonymous: &BoundAnonymousMethod, delegate_type: &ASLType, span: Span) -> BoundExpression {
        let Some(signature) = Self::delegate_invoke_of(Some(delegate_type)) else {
            self.report(DiagId::NotADelegate, span, format!("an anonymous method needs a delegate type, and '{}' is not one", delegate_type));
            return self.make_error(span);
        };
        let signature_parameters = signature.parameters();

        // Its own parameters (one an earlier delegate added, as below, is not: an overload tried first may pass more)
        if anonymous.parameters().iter().any(|p| p.name().starts_with('$')) {
            let own: Vec<ParameterSymbol> = anonymous.parameters().into_iter().filter(|p| !p.name().starts_with('$')).collect();
            anonymous.set_parameters(own.clone());
            anonymous.invoke().set_parameters(own);
        }

        let parameters = anonymous.parameters();
        if parameters.len() > signature_parameters.len() {
            self.report(
                DiagId::HandlerMismatch,
                span,
                format!(
                    "'{}' takes {} parameter{}, and this takes {}",
                    delegate_type,
                    signature_parameters.len(),
                    if signature_parameters.len() == 1 { "" } else { "s" },
                    parameters.len()
                ),
            )
            .push(note_in(signature.span(), "declared here", signature.file()));
            return self.make_error(span);
        }

        for (i, parameter) in parameters.iter().enumerate() {
            let wanted = self.substituted(&signature_parameters[i].r#type(), Some(delegate_type));
            // A parameter written `any` takes what the delegate passes, as TypeScript's (`onPress={(e: any) => ...}`): its
            // body was bound reading an `any`, and the function is the delegate's
            if parameter.r#type() == self.types.any() && wanted != self.types.any() {
                if self.trial == 0 {
                    parameter.set_type(wanted);
                }
                continue;
            }

            if wanted != parameter.r#type() {
                self.report(
                    DiagId::HandlerMismatch,
                    parameter.span(),
                    format!("parameter {} is '{}', and '{}' declares '{}'", i + 1, parameter.r#type(), delegate_type, wanted),
                );
                return self.make_error(span);
            }
        }

        // The parameters it does not take, still passed: its Invoke is the delegate's, the ones past its own never read
        if parameters.len() < signature_parameters.len() {
            let mut padded = parameters.clone();
            for i in parameters.len()..signature_parameters.len() {
                let extra = ParameterSymbol::new(format!("${}", i), self.substituted(&signature_parameters[i].r#type(), Some(delegate_type)), i as i32);
                extra.set_container(Some(Symbol::Method(anonymous.invoke())));
                extra.set_span(anonymous.span());
                extra.set_file(Some(self.file.file()));
                padded.push(extra);
            }

            anonymous.set_parameters(padded.clone());
            anonymous.invoke().set_parameters(padded);
        }

        // The delegate's own arguments put in, once, for everything below: a `Maker<int>` returns an
        // int and not a `T`, and the body's returns are checked against what the caller will see.
        let mut return_type = self.substituted(&signature.return_type(), Some(delegate_type));

        // The delegate supplies the return type, which is why an anonymous method needs no annotation.
        anonymous.invoke().set_return_type(return_type.clone());
        anonymous.set_type(delegate_type.clone());

        // An async one gives back its promise, and its returns what the promise holds: given to a delegate that
        // returns nothing (`onPress={async () => { await save(); }}`), its promise is let go, as TypeScript's
        if anonymous.is_async() && !(return_type.is_void() || return_type.kind() == TypeKind::Any) {
            let held = self.awaited_type(&return_type);
            match (held, return_type.as_aggregate()) {
                (Some(held), Some(promised)) if Self::is_promise(&promised.definition()) => return_type = held,
                _ => {
                    self.report(
                        DiagId::AsyncNotPromise,
                        span,
                        format!("an async function returns a 'Promise', and '{}' returns '{}'", delegate_type, return_type),
                    );
                    return self.make_error(span);
                }
            }
        }

        // `x => Log(x)` given to an Action: the value is not returned, the call is the point
        if return_type.is_void() {
            if let (Some(arrow_body), Some(void_body)) = (anonymous.syntax(), anonymous.body()) {
                if self.arrows.contains(&(Rc::as_ptr(&arrow_body) as usize)) {
                    let statements = void_body.statements();
                    if let [BoundStatement::Return(only)] = statements.as_slice() {
                        if let Some(value) = only.value() {
                            void_body.set_statements(vec![bound!(BoundExpressionStatement { set_expression: value, set_span: only.span() }).into()]);
                            anonymous.returns_mut().clear();
                        }
                    }
                }
            }
        }

        for returned in anonymous.returns() {
            if return_type.is_void() {
                if returned.value().is_some() {
                    self.report(DiagId::ReturnValueInVoid, returned.span(), format!("'{}' returns 'void', so 'return' takes no value", delegate_type));
                }

                continue;
            }

            let Some(value) = returned.value() else {
                self.report(
                    DiagId::MissingReturnValue,
                    returned.span(),
                    format!("'{}' returns '{}', so 'return' needs a value", delegate_type, return_type),
                );
                continue;
            };

            returned.set_value(Some(self.convert(value, &return_type, returned.span())));
        }

        if !return_type.is_void() {
            if let Some(body) = anonymous.body() {
                if !Self::always_exits(Some(&body.into())) {
                    self.report(
                        DiagId::NotAllPathsReturn,
                        span,
                        format!("'{}' returns '{}', and not every path of this anonymous method returns a value", delegate_type, return_type),
                    );
                }
            }
        }

        if anonymous.is_async() {
            self.build_closure_async(anonymous, &return_type);
        }

        anonymous.clone().into()
    }

    /// `(x: int): string => ...`: its returns each made the type written (what the promise holds, for an
    /// async one), and that its own type's return.
    pub(crate) fn returning(&mut self, anonymous: &BoundAnonymousMethod, syntax: &AnonymousMethodExpression, written: &ASLType) {
        if written.is_error() {
            return;
        }
        let mut gives = written.clone();
        if syntax.is_async {
            if !written.as_aggregate().is_some_and(|promised| Self::is_promise(&promised.definition())) {
                let at = syntax.return_type.as_ref().map_or(syntax.span, |t| t.span());
                self.report(DiagId::AsyncNotPromise, at, format!("an async function returns a 'Promise', and this returns '{}'", written))
                    .push(note("write ': Promise<int>' (what it gives back), or ': Promise<void>' when it gives nothing"));
                return;
            }

            gives = self.awaited_type(written).expect("a promise's value");
        }

        anonymous.set_written_return(Some(written.clone()));

        // `(x): void => log(x)`: the call is the point
        if gives.is_void() && syntax.is_arrow {
            if let Some(arrow_body) = anonymous.body() {
                let statements = arrow_body.statements();
                if let [BoundStatement::Return(only)] = statements.as_slice() {
                    if let Some(value) = only.value() {
                        arrow_body.set_statements(vec![bound!(BoundExpressionStatement { set_expression: value, set_span: only.span() }).into()]);
                        anonymous.returns_mut().clear();
                    }
                }
            }
        }

        for returned in anonymous.returns() {
            match returned.value() {
                Some(_) if gives.is_void() => {
                    self.report(DiagId::ReturnValueInVoid, returned.span(), "this function returns 'void', so 'return' takes no value");
                }
                None if !gives.is_void() => {
                    self.report(DiagId::MissingReturnValue, returned.span(), format!("this function returns '{}', so 'return' needs a value", gives));
                }
                Some(given) => {
                    let span = given.span();
                    returned.set_value(Some(self.convert(given, &gives, span)));
                }
                None => {}
            }
        }

        if !gives.is_void() {
            if let Some(body) = anonymous.body() {
                if !Self::always_exits(Some(&body.into())) {
                    self.report(DiagId::NotAllPathsReturn, syntax.span, format!("this function returns '{}', and not every path returns a value", gives));
                }
            }
        }
    }

    /// An async function written in place, once a delegate has said what its promise holds: its returns
    /// settle the promise, its awaits are statements of their own, and its invoke makes the machine.
    ///
    /// * `anonymous` - The function.
    /// * `result` - What its promise holds (void for nothing).
    pub(crate) fn build_closure_async(&mut self, anonymous: &BoundAnonymousMethod, result: &ASLType) {
        let Some(body) = anonymous.body() else {
            return;
        };
        let Some(library) = self.async_library(result) else {
            return;
        };

        for returned in anonymous.returns() {
            let value = self.async_result(returned.value(), returned.span());
            returned.set_value(Some(value));
        }

        if !Self::always_exits(Some(&body.clone().into())) {
            let value = self.async_result(None, anonymous.span());
            let mut statements = body.statements();
            statements.push(bound!(BoundReturn { set_value: Some(value), set_span: anonymous.span() }).into());
            body.set_statements(statements);
        }

        // What spilling keeps across an await is a local of the machine too
        let before = self.all_locals.len();
        self.spill_awaits(&body);
        anonymous.locals_mut().extend(self.all_locals[before..].iter().cloned());

        if self.trial > 0 {
            return;
        }
        let Some(owner) = self.r#type.clone() else {
            return;
        };
        let file = Some(self.file.file());

        let closure_type = anonymous.closure_type().expect("a closure type");
        let machine = TypeSymbol::new(format!("{}$async", closure_type.name()), AggregateKind::Class);
        machine.set_container(Some(Symbol::Type(owner.clone())));
        machine.set_modifiers(Modifier::Internal | Modifier::Final);
        machine.set_span(anonymous.span());
        machine.set_file(file.clone());
        machine.set_interfaces(vec![library.body.clone()]);
        machine.set_type_parameters(closure_type.type_parameters());
        machine.set_inherited_type_parameters(closure_type.inherited_type_parameters());
        if let Some(built) = anonymous.machine() {
            owner.members_mut().retain(|m| m.as_type() != Some(&built));
        }
        anonymous.set_machine(Some(machine.clone()));
        owner.members_mut().push(Symbol::Type(machine.clone()));

        let field = |name: String, r#type: ASLType| -> FieldSymbol {
            let field = FieldSymbol::new(name, r#type);
            field.set_container(Some(Symbol::Type(machine.clone())));
            field.set_modifiers(Modifier::Internal);
            field.set_span(anonymous.span());
            field.set_file(file.clone());
            machine.members_mut().push(Symbol::Field(field.clone()));
            field
        };

        let step = MethodSymbol::new(SymbolKind::Method, "step");
        step.set_container(Some(Symbol::Type(machine.clone())));
        step.set_modifiers(Modifier::Public);
        step.set_span(anonymous.span());
        step.set_file(file.clone());
        step.set_return_type(self.types.void());
        let run = ParameterSymbol::new("run", self.types.aggregate(&library.run, &[]).into(), 0);
        run.set_container(Some(Symbol::Method(step.clone())));
        run.set_span(anonymous.span());
        run.set_file(file.clone());
        step.set_parameters(vec![run]);
        machine.members_mut().push(Symbol::Method(step.clone()));

        let info = AsyncInfo::new();
        info.set_machine(machine.clone());
        info.set_state_field(field("state".to_string(), self.types.int()));
        info.set_self_field(anonymous.self_field().map(|own| field("capture$self".to_string(), own.r#type())));
        info.set_is_closure(true);
        info.set_step(step);
        info.set_result(library.result.clone());
        info.set_body_type(library.body.clone());
        info.set_start(library.start.clone());
        info.set_suspend(library.suspend.clone());
        info.set_resumed(library.resumed.clone());
        info.set_finish(library.finish.clone());

        if let (Some(self_field), Some(held)) = (anonymous.self_field(), info.self_field()) {
            info.copies_mut().push((self_field, held));
        }
        for capture in anonymous.captures() {
            let held = field(format!("capture${}", capture.field.name()), capture.field.r#type());
            info.slots_mut().push(BoundCapture::new(capture.captured.clone(), held.clone()));
            info.copies_mut().push((capture.field.clone(), held));
        }

        // A parameter arrives as the invoke's and is named as a local: both the one field
        let parameter_locals = anonymous.parameter_locals();
        for (i, parameter) in anonymous.parameters().into_iter().enumerate() {
            let slot = field(format!("arg${}", i), parameter.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Parameter(parameter), slot.clone()));
            if i < parameter_locals.len() {
                info.slots_mut().push(BoundCapture::new(Symbol::Local(parameter_locals[i].clone()), slot));
            }
        }

        let mut seen: Vec<LocalSymbol> = Vec::new();
        for local in anonymous.locals() {
            if seen.contains(&local) {
                continue;
            }
            seen.push(local.clone());
            if parameter_locals.contains(&local) {
                continue;
            }
            let count = info.slots().len();
            let slot = field(format!("local${}${}", local.name(), count), local.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Local(local), slot));
        }

        self.compilation.add_async(&anonymous.invoke(), info);
    }

    /// Gives a named method the delegate type it is being assigned to.
    ///
    /// Matched **exactly**, not convertibly. A delegate is called through a signature, so a
    /// parameter the caller may pass anything convertible to is one the callee would receive
    /// unconverted.
    pub(crate) fn bind_method_reference_to(&mut self, reference: &BoundMethodReference, delegate_type: &ASLType, span: Span) -> BoundExpression {
        let candidates = reference.candidates();
        if *delegate_type == self.types.any() {
            let methods: Vec<MethodSymbol> = candidates.iter().filter_map(|c| c.as_method().cloned()).collect();
            return bound!(BoundDelegateCreation {
                set_method: methods[0].clone(),
                set_candidates: methods,
                set_receiver: reference.receiver(),
                set_type: self.types.any(),
                set_span: span,
            })
            .into();
        }

        let Some(invoke) = Self::delegate_invoke_of(Some(delegate_type)) else {
            self.report(DiagId::NotCallable, span, format!("'{}' is a method; call it with '()'", reference.name())).push(note(format!(
                "a method can be used as a value only where a delegate is expected, and '{}' is not one",
                delegate_type
            )));
            return self.make_error(span);
        };
        let invoke_parameters = invoke.parameters();

        let mut found: Option<MethodSymbol> = None;
        for candidate in &candidates {
            let Some(method) = candidate.as_method() else {
                continue;
            };

            // Its types as the receiver has them: a `List<int>`'s `add` takes an int
            let owner = self.owner_of_member(candidate, reference.receiver().map(|r| r.r#type()).as_ref());
            let parameters = method.parameters();
            if self.substituted(&method.return_type(), owner.as_ref()) != self.substituted(&invoke.return_type(), Some(delegate_type)) || parameters.len() != invoke_parameters.len() {
                continue;
            }

            let mut matches = true;
            for i in 0..invoke_parameters.len() {
                matches &= self.substituted(&parameters[i].r#type(), owner.as_ref()) == self.substituted(&invoke_parameters[i].r#type(), Some(delegate_type))
                    && parameters[i].mode() == invoke_parameters[i].mode();
            }

            if matches {
                found = Some(method.clone());
                break;
            }
        }

        let Some(found) = found else {
            let wanted: Vec<String> = invoke_parameters.iter().map(|p| self.substituted(&p.r#type(), Some(delegate_type)).to_string()).collect();
            let returns = self.substituted(&invoke.return_type(), Some(delegate_type));
            let mut notes = self.report(
                DiagId::HandlerMismatch,
                span,
                format!("no overload of '{}' matches '{}', which is {}({})", reference.name(), delegate_type, returns, wanted.join(", ")),
            );

            for method in candidates.iter().filter_map(|c| c.as_method()) {
                let got: Vec<String> = method.parameters().iter().map(|p| p.r#type().to_string()).collect();
                notes.push(note_in(method.span(), format!("candidate is {}({})", method.return_type(), got.join(", ")), method.file()));
            }

            drop(notes);
            return self.make_error(span);
        };

        if !found.is_static() && reference.receiver().is_none() {
            self.report(DiagId::UnknownName, span, format!("no name '{}' in scope", reference.name()))
                .push(note(format!("'{}' is an instance method; write 'self.{}'", reference.name(), reference.name())));
            return self.make_error(span);
        }

        self.check_accessible(Some(&Symbol::Method(found.clone())), span);
        bound!(BoundDelegateCreation {
            set_receiver: if found.is_static() { None } else { reference.receiver() },
            set_method: found,

            // A static method has no receiver to carry, and the delegate must not hold one: it would
            // keep an object alive for a call that never looks at it.
            set_type: delegate_type.clone(),
            set_span: span,
        })
        .into()
    }

    /// Records a capture and gives it a field on the closure, once per captured symbol.
    pub(crate) fn capture_into(&mut self, closure: &BoundAnonymousMethod, source: &Symbol, r#type: &ASLType, span: Span) {
        if closure.captures().iter().any(|existing| existing.captured == *source) {
            return;
        }

        let field = FieldSymbol::new(format!("capture${}", source.name()), r#type.clone());
        field.set_container(closure.closure_type().map(Symbol::Type));
        field.set_modifiers(Modifier::Internal);
        field.set_span(span);
        field.set_file(Some(self.file.file()));

        if let Some(closure_type) = closure.closure_type() {
            closure_type.members_mut().push(Symbol::Field(field.clone()));
        }
        let mut captures = closure.captures();
        captures.push(BoundCapture::new(source.clone(), field));
        closure.set_captures(captures);
    }

    /// Captures a local into every closure between the reference and the declaration.
    ///
    /// Every level, not only the innermost: each one is what copies the value into the next, so a
    /// capture the middle closure does not hold is one the inner cannot be given. Outermost first, so
    /// the middle of a nest holds what the inside will ask it for.
    pub(crate) fn capture_local(&mut self, local: &LocalSymbol, span: Span) {
        if self.current_closure.is_none() || self.closure_scope_floor.is_empty() {
            return;
        }

        let declared_at = self.scopes.iter().rposition(|scope| scope.contains(local)).unwrap_or(self.scopes.len());

        for level in 0..self.closure_stack.len() {
            if declared_at < self.closure_scope_floor[level] && local.is_ref() {
                self.report(DiagId::RefModeMismatch, span, format!("'{}' is a ref local, and an anonymous function cannot hold it", local.name()))
                    .push(note("the function may outlive the variable it names; copy the value into a local first"));
                return;
            }

            if declared_at < self.closure_scope_floor[level] {
                let closure = self.closure_stack[level].clone();
                self.capture_into(&closure, &Symbol::Local(local.clone()), &local.r#type(), span);
            }
        }
    }

    /// Captures a parameter of the enclosing method into every closure being bound.
    ///
    /// A closure's own parameters are declared as locals, so they never reach here.
    pub(crate) fn capture_parameter(&mut self, parameter: &ParameterSymbol, span: Span) {
        // An alias names the caller's variable, and a function may outlive the call (C#'s CS1628)
        if parameter.mode() != ParameterMode::Value && !self.closure_stack.is_empty() {
            self.report(
                DiagId::RefModeMismatch,
                span,
                format!("'{}' is passed by '{}', and an anonymous function cannot use it", parameter.name(), Self::mode_word(parameter.mode())),
            )
            .push(note("the function may outlive the call; copy the value into a local first"));
            return;
        }

        for level in self.closure_stack.clone() {
            self.capture_into(&level, &Symbol::Parameter(parameter.clone()), &parameter.r#type(), span);
        }
    }

    /// `self` inside a closure is the enclosing instance, which it has to hold on to.
    pub(crate) fn capture_self(&mut self, span: Span) {
        if self.is_static || self.r#type.is_none() {
            return;
        }

        for closure in self.closure_stack.clone() {
            if closure.captures_self() {
                continue;
            }
            closure.set_captures_self(true);
            let field = FieldSymbol::new("capture$self", self.self_type());
            field.set_container(closure.closure_type().map(Symbol::Type));
            field.set_modifiers(Modifier::Internal);
            field.set_span(span);
            field.set_file(Some(self.file.file()));
            closure.set_self_field(Some(field.clone()));

            if let Some(closure_type) = closure.closure_type() {
                closure_type.members_mut().push(Symbol::Field(field));
            }
        }
    }

    /// Refuses a capture of something the body assigns.
    ///
    /// Captured **by value**, so a later write would not be seen inside and an earlier one would
    /// change what was captured depending on where the closure sits. Checked once the
    /// whole body is bound, because the write may come after the closure.
    pub(crate) fn check_captures(&mut self) {
        for closure in self.closures.clone() {
            for capture in closure.captures() {
                let Some(local) = capture.captured.as_local().filter(|l| l.write_count() > 0).cloned() else {
                    continue;
                };

                self.report(DiagId::CapturedReassigned, local.span(), format!("'{}' is captured by a closure, so it cannot be assigned afterwards", local.name()))
                    .extend([
                        note_in(closure.span(), "captured here", Some(self.file.file())),
                        note("a closure copies what it captures; make a new variable for the new value"),
                    ]);
            }
        }
    }
}
