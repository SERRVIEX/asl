use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, note, note_in, Binder};
use crate::semantics::binder_narrowing::Facts;
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::semantics::shared_variables::SharedVariables;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::expressions::{DestructuredExpression, Expression, LiteralExpression, NameExpression, PatternLabelExpression};
use crate::syntax::node::{Modifier, Node, ParameterMode};
use crate::syntax::statements::*;

/// Binding statements, and the control flow they make.
impl Binder {
    pub(crate) fn is_async(&self) -> bool {
        self.method.as_ref().is_some_and(|m| m.modifiers().has_flag(Modifier::Async))
    }

    /// The field initialisers of one type, as a body.
    ///
    /// * `statics` - Whether to take the static fields or the instance ones.
    ///
    /// Returns one assignment per initialised field, in declaration order.
    ///
    /// These were parsed, recorded on the symbol, and then read by nothing at all — so
    /// `public int n = 5` silently meant zero, and because the expression was never bound,
    /// `public int n = "wrong"` compiled clean. Binding them here is what type-checks them, and
    /// making them a body is what lets the generator run them between the allocation and the
    /// constructor without knowing anything about fields.
    pub fn bind_field_initializers(&mut self, statics: bool) -> BoundBlock {
        let mut statements: Vec<BoundStatement> = Vec::new();
        let Some(owner) = self.r#type.clone() else {
            return BoundBlock::new();
        };

        let fields: Vec<FieldSymbol> = owner.members().iter().filter_map(|m| m.as_field().cloned()).collect();
        for field in fields {
            // A script's own variable set where its line stands is not set again as the file loads (a struct still made)
            if field.is_static() != statics || field.set_by_script() && field.initializer().is_some() {
                continue;
            }

            // A struct field with no value is a struct of zeros, not a null: a struct is an object
            // of its own here, and `body.Pos.X = 1` must not fault
            let value: BoundExpression;
            let field_type = field.r#type();
            let struct_type = field_type.as_aggregate().filter(|a| a.definition().aggregate_kind() == AggregateKind::Struct);
            if let Some(inferred) = field.inferred_initializer() {
                // Its type is this value's, bound already (InferField)
                value = inferred;
            } else if let Some(initializer) = field.initializer() {
                // Converted to the field's type, so a narrower literal widens and a wrong one is
                // reported here rather than accepted and dropped.
                let bound_value = self.bind_expression(Some(&initializer));
                value = self.convert(bound_value, &field_type, initializer.span());
            } else if struct_type.as_ref().is_some_and(|s| !field.is_constant() && !s.type_arguments().iter().any(|a| a.as_type_parameter().is_some())) {
                value = bound!(BoundObjectCreation { set_type: field_type.clone(), set_span: field.span() }).into();
            } else {
                continue;
            }

            // A `const` is worked out now. The store below still happens, so the field is there for
            // anything that reads the program rather than runs it.
            if field.is_constant() {
                field.set_constant(Self::fold_constant(&value));
            }

            let self_type = self.self_type();
            let access = bound!(BoundFieldAccess {
                set_field: field.clone(),
                set_type: field_type.clone(),
                set_category: ValueCategory::Variable,
                set_span: field.span(),
                set_target: if statics { None } else { Some(bound!(BoundSelf { set_type: self_type.clone(), set_span: field.span() }).into()) },
                set_static_owner: if statics { Some(self_type.clone()) } else { None },
            });

            statements.push(
                bound!(BoundExpressionStatement {
                    set_expression: bound!(BoundAssignment {
                        set_target: access.into(),
                        set_value: value,
                        set_type: field_type.clone(),
                        set_span: field.span(),
                    })
                    .into(),
                    set_span: field.span(),
                })
                .into(),
            );
        }

        bound!(BoundBlock { set_statements: statements })
    }

    /// Binds a whole method body.
    ///
    /// * `body` - The body's syntax.
    ///
    /// Returns the bound block.
    pub fn bind_body(&mut self, body: &Rc<BlockStatement>) -> BoundBlock {
        // Decided from the syntax, before anything is bound. An iterator's `return` means something
        // else, its yielded values convert to an element type rather than to the declared return
        // type, and both questions are asked while binding rather than after it.
        self.is_iterator = self.method.is_some() && Self::contains_yield(Some(&Statement::BlockStatement(body.clone())));
        if self.is_iterator {
            self.element_type = Some(self.iterator_element_type());
        }

        // An async function's: its promise's type and the library it runs on, known before its awaits
        // and returns are bound
        self.r#async = if self.is_async() && !self.is_iterator { self.start_async() } else { None };

        // An async function's and an iterator's frame is put away between steps: an alias into the caller's has
        // nothing to point at by then (C#'s CS1988, CS1623)
        if self.is_async() || self.is_iterator {
            let parameters = self.method.as_ref().map(|m| m.parameters()).unwrap_or_default();
            for aliased in parameters.iter().filter(|p| p.mode() != ParameterMode::Value) {
                let what = if self.is_iterator { "an iterator" } else { "an async function" };
                self.report(DiagId::RefModeMismatch, aliased.span(), format!("{} cannot take '{}' parameters", what, Self::mode_word(aliased.mode())))
                    .push(note("its frame is put away between steps, and the variable the alias names may be gone; return the value instead"));
            }
        }

        // The variables an anonymous function here shares, found before anything is bound: the write
        // that makes one shared may come after the function
        self.shared = if self.is_iterator { Default::default() } else { SharedVariables::r#in(Some(body)) };

        self.push_scope();

        // A shared parameter: copied into its box first, and from then on the name means the box
        let mut boxes: Vec<BoundStatement> = Vec::new();
        let parameters = self.method.as_ref().map(|m| m.parameters()).unwrap_or_default();
        for parameter in parameters {
            if parameter.mode() != ParameterMode::Value || !self.is_shared(&parameter.scope_name(), &parameter.r#type(), false) {
                continue;
            }

            let read: BoundExpression = bound!(BoundParameter {
                set_parameter: parameter.clone(),
                set_type: parameter.r#type(),
                set_span: parameter.span(),
                set_category: ValueCategory::Variable,
            })
            .into();
            if let Some((r#box, value, creation)) = self.share(&parameter.r#type(), Some(read), parameter.span()) {
                let held = self.declare_local(&parameter.scope_name(), r#box, parameter.span(), false, true);
                held.set_shared_value(Some(value));
                held.set_shared_type(Some(parameter.r#type()));
                held.set_is_assigned(true);
                let declaration = bound!(BoundLocalDeclaration { set_span: parameter.span() });
                declaration.declarations_mut().push(BoundDeclarator::new(held, Some(creation)));
                boxes.push(declaration.into());
            }
        }

        let bound = self.bind_block(Some(body));
        if !boxes.is_empty() {
            boxes.extend(bound.statements());
            bound.set_statements(boxes);
        }

        self.pop_scope();

        // After the whole body, because a write to a captured variable may come below the closure.
        self.check_captures();

        if self.is_iterator {
            self.keep_loops(Some(&bound.clone().into()));
            self.build_iterator();
        }

        let Some(method) = self.method.clone() else {
            return bound;
        };

        // An async function with nothing to give back may run off its end: its promise still settles
        if self.r#async.as_ref().is_some_and(|a| a.result.is_void()) && !Self::always_exits(Some(&bound.clone().into())) {
            let result = self.async_result(None, method.span());
            let mut statements = bound.statements();
            statements.push(bound!(BoundReturn { set_value: Some(result), set_span: method.span() }).into());
            bound.set_statements(statements);
        }

        // An iterator returns its elements through `yield`, so its `Iterable<T>` return is not
        // something a path has to produce — which is why this is asked after the body, not before.
        let return_type = method.return_type();
        if !self.saw_yield
            && method.kind() != SymbolKind::Constructor
            && !return_type.is_void()
            && !return_type.is_error()
            && !Self::always_exits(Some(&bound.clone().into()))
        {
            self.report(
                DiagId::NotAllPathsReturn,
                method.span(),
                format!("'{}' returns '{}', and not every path returns a value", method.name(), return_type),
            );
        }

        self.check_out_parameters(&bound);

        // Its awaits each a statement of its own, then every local a field of the machine
        // (Not while its return type is being worked out: that binding is a trial, and nothing it makes is kept)
        if self.r#async.is_some() && self.inferred_returns.is_none() {
            self.spill_awaits(&bound);
            self.build_async();
        }

        bound
    }

    /// `let` and `const` with no type written take the initializer's type exactly.
    ///
    /// No conversion is applied and none is searched for, which is what makes it inference rather
    /// than a guess.
    ///
    /// A field with no type written (`const Rows = Make();`): its initializer bound, its type that value's.
    pub fn infer_field(&mut self, field: &FieldSymbol) {
        let mut value = field.initializer().map(|initializer| self.bind_expression(Some(&initializer)));
        if let Some(natural) = value.as_ref().and_then(|v| self.function_type(v)) {
            value = value.map(|v| self.convert(v, &natural, field.span()));
        }

        let value = value.map(|v| self.natural(v));
        field.set_type(self.infer_auto(value.clone(), field.span()));
        field.set_inferred_initializer(if value.is_none() || field.r#type().is_error() { None } else { value });
    }

    /// The return type of a function written without one: what its returns give — one type, numbers mixed a
    /// double, a type and null that type, objects of different types an `any` — or void when it returns nothing.
    /// Its body is bound on trial to find out, nothing it says kept (binding it for real reports it).
    pub fn infer_return_type(&mut self, body: &Rc<BlockStatement>) -> ASLType {
        let reported = self.compilation.diagnostics().count();
        self.inferred_returns = Some(Vec::new());
        self.trial += 1;
        self.bind_body(body);
        self.trial -= 1;
        self.compilation.diagnostics_mut().truncate_to(reported);

        let mut common: Option<ASLType> = None;
        let mut nulls = false;
        let returns = self.inferred_returns.take().unwrap_or_default();
        for value in &returns {
            let natural = if matches!(value, BoundExpression::ObjectLiteral(_) | BoundExpression::ArrayLiteral(_)) {
                self.natural_type(value)
            } else {
                None
            };
            let r#type = natural.unwrap_or_else(|| value.r#type());
            if r#type.is_error() {
                continue;
            }
            if r#type.is_null() {
                nulls = true;
                continue;
            }

            common = Some(match common {
                None => r#type,
                Some(c) if c == r#type => c,
                Some(c) if c.is_numeric() && r#type.is_numeric() => self.arithmetic_result(&c, &r#type),
                Some(c) if self.conversions.has_implicit(&r#type, &c) => c,
                Some(c) if self.conversions.has_implicit(&c, &r#type) => r#type,
                Some(_) => self.types.any(),
            });
        }

        self.inferred_returns = None;
        let inferred = match common {
            None => {
                if nulls {
                    self.types.any()
                } else {
                    self.types.void()
                }
            }
            Some(common) if nulls && common.is_value_type() => self.types.nullable(&common),
            Some(common) => common,
        };

        // An async function gives back a promise of what it returns
        if self.is_async() {
            self.promise_of(&inferred)
        } else {
            inferred
        }
    }

    /// What a `const` initialiser comes to, when the compiler can see it.
    ///
    /// A literal, a conversion of one, or another `const` that has already been folded — which
    /// works because the initialisers of every type are bound before anything is generated, so this
    /// is a copy rather than a re-evaluation. Null when the expression is not something the compiler
    /// can evaluate, which the caller may then report.
    pub(crate) fn fold_constant(expression: &BoundExpression) -> Option<BoundLiteral> {
        match expression {
            BoundExpression::Literal(literal) => Some(literal.clone()),
            BoundExpression::Conversion(conversion) => Self::fold_constant(&conversion.operand()),
            BoundExpression::FieldAccess(access) => access.field().constant(),
            _ => None,
        }
    }

    /// Builds the state machine, once the body is bound and every local is known.
    ///
    /// The machine **implements** what the method promised to return, which is what makes
    /// returning it convert and what makes a `foreach` over the result work.
    pub(crate) fn build_iterator(&mut self) {
        let (Some(method), Some(owner)) = (self.method.clone(), self.r#type.clone()) else {
            return;
        };
        let Some(element) = self.element_type.clone().filter(|e| !e.is_error()) else {
            return;
        };
        let file = Some(self.file.file());

        // (Overloads each have one: the name no other member has)
        let mut machine_name = format!("{}$iter", method.name());
        let mut n = 1;
        while owner.members().iter().any(|m| m.name() == machine_name) {
            machine_name = format!("{}$iter{}", method.name(), n);
            n += 1;
        }
        let machine = TypeSymbol::new(machine_name, AggregateKind::Class);
        machine.set_container(Some(Symbol::Type(owner.clone())));
        machine.set_modifiers(Modifier::Internal | Modifier::Final);
        machine.set_span(method.span());
        machine.set_file(file.clone());
        machine.set_interfaces(vec![method.return_type()]);
        // Generic over every type parameter in reach, as a closure's type is: a `Box<int>`'s machine holds ints
        let owners = owner.type_parameters();
        let mut type_parameters = owners.clone();
        type_parameters.extend(method.type_parameters().into_iter().filter(|p| !owners.contains(p)));
        machine.set_type_parameters(type_parameters);
        machine.set_inherited_type_parameters(owners.len() as i32);

        owner.members_mut().push(Symbol::Type(machine.clone()));

        let field = |name: String, r#type: ASLType| -> FieldSymbol {
            let field = FieldSymbol::new(name, r#type);
            field.set_container(Some(Symbol::Type(machine.clone())));
            field.set_modifiers(Modifier::Internal);
            field.set_span(method.span());
            field.set_file(file.clone());
            machine.members_mut().push(Symbol::Field(field.clone()));
            field
        };

        let make_method = |name: &str, return_type: ASLType| -> MethodSymbol {
            let made = MethodSymbol::new(SymbolKind::Method, name);
            made.set_container(Some(Symbol::Type(machine.clone())));
            made.set_modifiers(Modifier::Internal);
            made.set_span(method.span());
            made.set_file(file.clone());
            made.set_return_type(return_type);
            machine.members_mut().push(Symbol::Method(made.clone()));
            made
        };

        let info = IteratorInfo::new();
        info.set_element_type(element.clone());
        info.set_machine(machine.clone());
        info.set_state_field(field("state".to_string(), self.types.int()));
        info.set_closing_field(field("closing".to_string(), self.types.bool()));
        info.set_current_field(field("value".to_string(), element.clone()));
        info.set_self_field(if self.uses_self && !self.is_static { Some(field("capture$self".to_string(), self.self_type())) } else { None });

        // The three the iterable contract names. GetIterator returns the machine itself.
        info.set_next(make_method("next", self.types.bool()));
        info.set_current(make_method("current", element.clone()));
        info.set_get_iterator(make_method("getIterator", self.types.aggregate(&machine, &[]).into()));
        info.set_close(make_method("$close", self.types.void()));

        // A parameter is read after the first resume, by which time the caller's frame has gone — so
        // it is copied in when the machine is made, exactly as a closure copies a capture. Every
        // local for the same reason: the body stops between statements and comes back.
        for parameter in method.parameters() {
            let slot = field(format!("arg${}", parameter.name()), parameter.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Parameter(parameter), slot));
        }

        for local in self.all_locals.clone() {
            let slot = field(format!("local${}", local.name()), local.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Local(local), slot));
        }

        self.compilation.add_iterator(&method, info);
    }

    /// An `out` parameter is a promise the callee makes.
    ///
    /// The caller stops treating its variable as its own, so a path that leaves without writing hands
    /// back whatever was already there.
    pub(crate) fn check_out_parameters(&mut self, body: &BoundBlock) {
        let Some(method) = self.method.clone() else {
            return;
        };
        if !(method.modifiers() & (Modifier::Abstract | Modifier::Extern)).is_none() {
            return;
        }

        let statement: BoundStatement = body.clone().into();
        for parameter in method.parameters() {
            if parameter.mode() != ParameterMode::Out {
                continue;
            }

            if self.saw_yield {
                self.report(DiagId::RefModeMismatch, parameter.span(), "an iterator cannot take 'ref' or 'out'")
                    .push(note("the body resumes after the frame the alias points into has gone"));
                continue;
            }

            if !Self::always_assigns(Some(&statement), &parameter) {
                self.report(
                    DiagId::OutNotAssigned,
                    parameter.span(),
                    format!(
                        "'{}' is an 'out' parameter, and not every path through '{}' assigns it",
                        parameter.name(),
                        method.name()
                    ),
                )
                .push(note(
                    "the caller stops treating its variable as its own, so a path that leaves without writing hands back whatever was already there",
                ));
            }
        }
    }

    pub(crate) fn iterator_element_type(&mut self) -> ASLType {
        let return_type = self.method.as_ref().map(|m| m.return_type());
        let span = self.method.as_ref().map_or(Span::default(), |m| m.span());
        if let Some(aggregate) = return_type.as_ref().and_then(|t| t.as_aggregate()) {
            if aggregate.type_arguments().len() == 1 {
                return aggregate.type_arguments()[0].clone();
            }

            self.report(
                DiagId::BadIteratorReturn,
                span,
                format!(
                    "an iterator returns a generic type with one argument, and '{}' has {}",
                    return_type.as_ref().unwrap(),
                    aggregate.type_arguments().len()
                ),
            )
            .push(note("declare it as 'Iterable<T>' for the element type T"));
            return self.types.error();
        }

        let written = return_type.map_or(String::new(), |t| t.to_string());
        self.report(DiagId::BadIteratorReturn, span, format!("an iterator must return a generic type, not '{}'", written))
            .push(note("declare it as 'Iterable<T>' for the element type T"));
        self.types.error()
    }

    pub(crate) fn bind_block(&mut self, syntax: Option<&BlockStatement>) -> BoundBlock {
        let Some(syntax) = syntax else {
            return BoundBlock::new();
        };

        self.push_scope();
        let mut statements: Vec<BoundStatement> = Vec::with_capacity(syntax.statements.len());
        for statement in &syntax.statements {
            if let Some(bound) = self.bind_statement(Some(statement)) {
                statements.push(bound);
            }
        }

        self.pop_scope();
        bound!(BoundBlock { set_statements: statements, set_span: syntax.span })
    }

    pub(crate) fn bind_statement(&mut self, syntax: Option<&Statement>) -> Option<BoundStatement> {
        let syntax = syntax?;
        match syntax {
            Statement::BlockStatement(block) => Some(self.bind_block(Some(block)).into()),
            Statement::LocalDeclarationStatement(declaration) => Some(self.bind_local_declaration(declaration)),
            Statement::IfStatement(branch) => Some(self.bind_if(branch)),
            Statement::WhileStatement(r#loop) => Some(self.bind_while(r#loop)),
            Statement::DoWhileStatement(r#loop) => Some(self.bind_do_while(r#loop)),
            Statement::ForStatement(r#loop) => Some(self.bind_for(r#loop)),
            Statement::ForeachStatement(r#loop) => self.bind_forgetting(syntax, |binder| Some(binder.bind_foreach(r#loop))),
            Statement::SwitchStatement(selection) => self.bind_forgetting(syntax, |binder| Some(binder.bind_switch(selection))),
            Statement::ReturnStatement(returned) => Some(self.bind_return(returned)),
            Statement::TryStatement(attempt) => self.bind_forgetting(syntax, |binder| Some(binder.bind_try(attempt))),
            Statement::UsingStatement(held) => self.bind_forgetting(syntax, |binder| Some(binder.bind_using(held))),
            Statement::ThrowStatement(thrown) => Some(self.bind_throw(thrown)),
            Statement::ExpressionStatement(expression) => Some(self.bind_expression_statement(expression)),
            Statement::BreakStatement(_) => Some(self.bind_break(syntax)),
            Statement::ContinueStatement(_) => Some(self.bind_continue(syntax)),
            Statement::YieldReturnStatement(yielded) => Some(self.bind_yield_return(yielded)),
            Statement::YieldBreakStatement(_) => Some(self.bind_yield_break(syntax)),
            Statement::EmptyStatement(_) => Some(bound!(BoundNoOp { set_span: syntax.span() }).into()),
        }
    }

    pub(crate) fn bind_break(&mut self, syntax: &Statement) -> BoundStatement {
        if self.loop_depth == 0 && self.switch_depth == 0 {
            self.report(DiagId::BreakOutsideLoop, syntax.span(), "'break' is only inside a loop or a switch");
        }

        bound!(BoundBreak { set_span: syntax.span() }).into()
    }

    pub(crate) fn bind_continue(&mut self, syntax: &Statement) -> BoundStatement {
        if self.loop_depth == 0 {
            self.report(DiagId::ContinueOutsideLoop, syntax.span(), "'continue' is only inside a loop");
        }

        bound!(BoundContinue { set_span: syntax.span() }).into()
    }

    pub(crate) fn bind_yield_return(&mut self, syntax: &YieldReturnStatement) -> BoundStatement {
        self.saw_yield = true;
        let value = self.bind_expression(syntax.value.as_ref());

        // The element type comes from the method's own return type: `Iterable<int>` yields ints.
        let value = match self.element_type.clone() {
            None => value,
            Some(element) => self.convert(value, &element, syntax.span),
        };
        bound!(BoundYieldReturn { set_value: value, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_yield_break(&mut self, syntax: &Statement) -> BoundStatement {
        self.saw_yield = true;
        bound!(BoundYieldBreak { set_span: syntax.span() }).into()
    }

    /// An anonymous function's own type, when nothing says what it should be: the library's
    /// `Func` of its parameter types and what it returns, or `Action` when it returns nothing.
    pub(crate) fn natural_delegate(&mut self, anonymous: &BoundAnonymousMethod) -> Option<ASLType> {
        let parameters: Vec<ASLType> = anonymous.parameters().iter().map(|p| p.r#type()).collect();

        // What it was written to give back
        if let Some(written) = anonymous.written_return() {
            return self.delegate_of(parameters, written);
        }

        // A null says nothing about the type it would be
        let returned: Option<BoundExpression> = anonymous.returns().iter().find_map(|r| r.value());
        if returned.as_ref().is_some_and(|r| r.is_error() || matches!(r, BoundExpression::Literal(literal) if literal.is_null())) {
            return None;
        }

        // An async one gives back the promise of what it returns
        let result = returned.map_or_else(|| self.types.void(), |r| r.r#type());
        let result = if anonymous.is_async() { self.promise_of(&result) } else { result };
        self.delegate_of(parameters, result)
    }

    // The library's Func of these parameters and what is returned, or its Action when nothing is; None when they are too many
    fn delegate_of(&mut self, mut arguments: Vec<ASLType>, returned: ASLType) -> Option<ASLType> {
        let (name, most) = if returned.is_void() { ("System.Action", 4) } else { ("System.Func", 5) };
        if !returned.is_void() {
            arguments.push(returned);
        }
        if arguments.len() > most {
            return None;
        }

        let definition = self.compilation.find_type(name, arguments.len() as i32)?;
        (definition.own_arity() == arguments.len() as i32).then(|| self.types.aggregate(&definition, &arguments).into())
    }

    // The type of a function nothing gives one: written in place, or a method named and not called
    fn function_type(&mut self, value: &BoundExpression) -> Option<ASLType> {
        match value {
            BoundExpression::AnonymousMethod(anonymous) if anonymous.r#type().kind() == TypeKind::Any => self.natural_delegate(anonymous),
            BoundExpression::MethodReference(reference) => self.method_delegate(reference),
            _ => None,
        }
    }

    /// A named method's own type; `None` when the name is of several methods, or the method's type has no `Func` or `Action`.
    pub(crate) fn method_delegate(&mut self, reference: &BoundMethodReference) -> Option<ASLType> {
        let candidates = reference.candidates();
        let [candidate] = candidates.as_slice() else { return None };
        let method = candidate.as_method()?;
        let parameters = method.parameters();
        if !method.type_parameters().is_empty() || parameters.iter().any(|p| p.mode() != ParameterMode::Value) {
            return None;
        }

        let owner = self.owner_of_member(candidate, reference.receiver().map(|r| r.r#type()).as_ref());
        let arguments = parameters.iter().map(|p| self.substituted(&p.r#type(), owner.as_ref())).collect();
        let returned = self.substituted(&method.return_type(), owner.as_ref());
        self.delegate_of(arguments, returned)
    }

    /// Whether a variable of this name and type is shared with an anonymous function ([`SharedVariables`]).
    pub(crate) fn is_shared(&self, name: &str, r#type: &ASLType, is_const: bool) -> bool {
        !is_const && self.shared.written.contains(name)
            || self.shared.changed.contains(name)
                && (r#type.as_type_parameter().is_some()
                    || r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Struct))
    }

    /// The box a shared variable of this type lives in, its field, and the `new` that makes
    /// it holding the initial value (or nothing, when there is none); null when there is no box to have.
    pub(crate) fn share(&mut self, r#type: &ASLType, initial: Option<BoundExpression>, span: Span) -> Option<(ASLType, FieldSymbol, BoundExpression)> {
        if r#type.is_error() || r#type.is_void() {
            return None;
        }
        let definition = self.compilation.find_type("System.Captured", 1)?;
        let value = definition.members().iter().filter_map(|m| m.as_field().cloned()).find(|f| f.name() == "value")?;

        let r#box: ASLType = self.types.aggregate(&definition, std::slice::from_ref(r#type)).into();
        let arguments = if initial.is_none() { 0 } else { 1 };
        let constructor = definition
            .members()
            .iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|m| m.kind() == SymbolKind::Constructor && m.parameters().len() == arguments)?;

        let creation = bound!(BoundObjectCreation {
            set_constructor: Some(constructor),
            set_arguments: match initial {
                None => Vec::new(),
                Some(initial) => vec![BoundArgument::new(initial, ParameterMode::Value)],
            },
            set_type: r#box.clone(),
            set_span: span,
        });
        Some((r#box, value, creation.into()))
    }

    pub(crate) fn bind_local_declaration(&mut self, syntax: &LocalDeclarationStatement) -> BoundStatement {
        if syntax.is_ref {
            return self.bind_ref_local(syntax);
        }

        let bound = bound!(BoundLocalDeclaration { set_span: syntax.span });
        let mut declared: Option<ASLType> = if syntax.is_auto { None } else { Some(self.resolve_type_syntax(syntax.r#type.as_ref())) };

        if let Some(aggregate) = declared.as_ref().and_then(|d| d.as_aggregate()) {
            let definition = aggregate.definition();
            if definition.modifiers().has_flag(Modifier::Static) {
                // A static class is a place to put functions, so there is no value of it to hold.
                let at = syntax.r#type.as_ref().map_or(syntax.span, |t| t.span());
                self.report(
                    DiagId::StaticTypeUsed,
                    at,
                    format!("'{}' is static, so there is no value of it to declare", declared.as_ref().unwrap()),
                )
                .push(note_in(definition.span(), "call its members through the type instead", definition.file()));
                declared = Some(self.types.error());
            }
        }

        for declarator in &syntax.declarators {
            let mut initializer: Option<BoundExpression> =
                declarator.initializer.as_ref().map(|initializer| self.bind_expression(Some(initializer)));

            let r#type: ASLType;
            let natural_of = match &initializer {
                Some(value) if declared.is_none() => self.function_type(value),
                _ => None,
            };
            if let Some(declared) = &declared {
                r#type = declared.clone();
                if let Some(value) = initializer.take() {
                    initializer = Some(self.convert(value, &r#type, declarator.name_span));
                }
            } else if let Some(natural) = natural_of {
                // `const add = (a: int, b: int) => a + b;` is a Func<int, int, int>, and so is `const add = Numbers.add;`
                r#type = natural.clone();
                let value = initializer.take().unwrap();
                initializer = Some(self.convert(value, &natural, declarator.name_span));
            } else {
                initializer = initializer.map(|value| self.natural(value));
                r#type = self.infer_auto(initializer.clone(), declarator.name_span);
            }

            if self.is_shared(&declarator.name, &r#type, syntax.is_const) {
                if let Some((r#box, value, creation)) = self.share(&r#type, initializer.clone(), declarator.name_span) {
                    // Shared with an anonymous function: kept in a Captured<T> both of them hold
                    let held = self.declare_local(&declarator.name, r#box, declarator.name_span, syntax.is_const, false);
                    held.set_shared_value(Some(value));
                    held.set_shared_type(Some(r#type.clone()));
                    held.set_is_assigned(true);
                    bound.declarations_mut().push(BoundDeclarator::new(held, Some(creation)));
                    continue;
                }
            }

            let local = self.declare_local(&declarator.name, r#type, declarator.name_span, syntax.is_const, false);
            local.set_is_assigned(initializer.is_some());
            bound.declarations_mut().push(BoundDeclarator::new(local, initializer));
        }

        bound.into()
    }

    /// `ref p = ref items[i];`: a local that is another name for a variable (a local, a parameter, a field, an array's
    /// element), its type that variable's exactly. What it names is settled once, where it is declared; every read and
    /// write after goes to that variable. A `ref final` one may name what is read-only and writes nothing.
    fn bind_ref_local(&mut self, syntax: &LocalDeclarationStatement) -> BoundStatement {
        let declarator = &syntax.declarators[0];
        let initializer = declarator.initializer.as_ref();
        let target = self.bind_expression(initializer);
        let at = initializer.map_or(syntax.span, |i| i.span());
        let ref_final = syntax.is_ref_final;
        if !target.is_error() {
            let named = match &target {
                BoundExpression::Local(_) | BoundExpression::Parameter(_) | BoundExpression::FieldAccess(_) => true,
                BoundExpression::ElementAccess(access) => access.indexer().is_none() && access.target().r#type().as_array().is_some(),
                _ => false,
            };
            if self.r#async.is_some() || self.is_iterator {
                self.report(DiagId::RefModeMismatch, syntax.span, "a ref local cannot be declared in an async function or an iterator")
                    .push(note("its frame is put away between steps, and a reference into it with it"));
            } else if !named || !(target.is_variable() || (ref_final && target.is_storage())) {
                let message = if !named {
                    "'ref' needs a variable: a local, a parameter, a field or an array's element"
                } else {
                    "this is read-only: name it with 'ref final'"
                };
                self.report(DiagId::RefArgNotVariable, at, message)
                    .push(note("a property or an indexer is a call, and a result has nowhere to live"));
            }
        }

        let r#type = target.r#type();
        if !syntax.is_auto && !target.is_error() {
            let declared = self.resolve_type_syntax(syntax.r#type.as_ref());
            if declared != r#type {
                let span = syntax.r#type.as_ref().map_or(syntax.span, |t| t.span());
                self.report(DiagId::CannotConvert, span, format!("a ref local names a '{}', and is one exactly, not a '{}'", r#type, declared));
            }
        }

        if !ref_final {
            Self::note_write(&target);
        }

        let local = self.declare_local(&declarator.name, r#type, declarator.name_span, false, false);
        local.set_is_ref(true);
        local.set_is_ref_final(ref_final);
        local.set_is_assigned(true);
        let bound = bound!(BoundLocalDeclaration { set_span: syntax.span });
        bound.declarations_mut().push(BoundDeclarator::new(local, Some(target)));
        bound.into()
    }

    pub(crate) fn infer_auto(&mut self, initializer: Option<BoundExpression>, span: Span) -> ASLType {
        // `let x;`: nothing says what it will hold, so anything
        let Some(initializer) = initializer else {
            return self.types.any();
        };

        if initializer.r#type().is_void() {
            self.report(DiagId::VoidNotAllowed, span, "a declaration with no type cannot take it from a call that returns 'void'");
            return self.types.error();
        }

        // `let x = null;`: nothing says what it will hold, so anything
        if initializer.r#type().is_null() {
            return self.types.any();
        }

        // A function whose parameters have no types, or whose result says nothing about its own
        let untyped = match &initializer {
            BoundExpression::UntypedLambda(_) => true,
            BoundExpression::AnonymousMethod(anonymous) => anonymous.r#type().kind() == TypeKind::Any,
            _ => false,
        };
        if untyped {
            self.report(DiagId::CannotConvert, span, "a declaration with no type cannot tell this function's type").push(note(
                "write it: 'const twice: Func<int, int> = x => x * 2;', or type the parameters: '(x: int) => x * 2'",
            ));
            return self.types.error();
        }

        // A method of several overloads, or one whose type has to be written
        if let BoundExpression::MethodReference(reference) = &initializer {
            self.report(
                DiagId::CannotConvert,
                span,
                format!("a declaration with no type cannot tell which function '{}' is", reference.name()),
            )
            .push(note("write its type: 'const twice: (x: int) => int = Numbers.twice;'"));
            return self.types.error();
        }

        initializer.r#type()
    }

    // Each branch knows what the condition proves for it (BinderNarrowing)
    pub(crate) fn bind_if(&mut self, syntax: &IfStatement) -> BoundStatement {
        self.bind_if_narrowing(syntax)
    }

    pub(crate) fn bind_while(&mut self, syntax: &Rc<WhileStatement>) -> BoundStatement {
        // The body is entered again by the back edge: what it writes is not known at its top
        self.forget_written_in(&Node::Statement(Statement::WhileStatement(syntax.clone())));
        let entry: Facts = self.facts.clone();
        let from = self.written.len();

        let bound_condition = self.bind_expression(syntax.condition.as_ref());
        let condition = self.require_bool(bound_condition, "condition of 'while'");
        let (when_true, when_false) = self.proves(&condition);

        self.loop_depth += 1;
        self.facts = Self::with(&self.facts, &when_true);
        let body = self.bind_statement(syntax.body.as_ref()).unwrap_or_else(|| bound!(BoundNoOp { set_span: syntax.span }).into());
        self.loop_depth -= 1;

        // Out by the condition being false, unless a `break` leaves from inside
        self.facts = self.restored(entry, from);
        if !Self::contains_own_break(Some(&body)) {
            self.facts = Self::with(&self.facts, &when_false);
        }
        bound!(BoundWhile { set_condition: condition, set_body: body, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_do_while(&mut self, syntax: &Rc<DoWhileStatement>) -> BoundStatement {
        self.forget_written_in(&Node::Statement(Statement::DoWhileStatement(syntax.clone())));
        let entry: Facts = self.facts.clone();
        let from = self.written.len();

        self.loop_depth += 1;
        let body = self.bind_statement(syntax.body.as_ref()).unwrap_or_else(|| bound!(BoundNoOp { set_span: syntax.span }).into());
        self.loop_depth -= 1;

        let bound_condition = self.bind_expression(syntax.condition.as_ref());
        let condition = self.require_bool(bound_condition, "condition of 'do'");
        self.facts = self.restored(entry, from);
        if !Self::contains_own_break(Some(&body)) {
            let (_, when_false) = self.proves(&condition);
            self.facts = Self::with(&self.facts, &when_false);
        }
        bound!(BoundWhile { set_is_do_while: true, set_body: body, set_condition: condition, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_for(&mut self, syntax: &Rc<ForStatement>) -> BoundStatement {
        let bound = bound!(BoundFor { set_span: syntax.span });

        // The initializer's locals are scoped to the loop, so `for (int i = 0; ...)` twice in a row
        // is two separate `i`s rather than a redeclaration.
        self.push_scope();
        let initializer = self.bind_statement(syntax.initializer.as_ref());
        bound.set_initializer(initializer.clone());
        let renewals = self.renewals(initializer.as_ref(), syntax.span);
        bound.set_renewals(renewals);

        // The condition, the increments and the body run again by the back edge (BinderNarrowing)
        self.forget_written_in(&Node::Statement(Statement::ForStatement(syntax.clone())));
        let entry: Facts = self.facts.clone();
        let from = self.written.len();
        let mut when_true = Facts::new();
        let mut when_false = when_true.clone();
        if syntax.condition.is_some() {
            let bound_condition = self.bind_expression(syntax.condition.as_ref());
            let condition = self.require_bool(bound_condition, "condition of 'for'");
            (when_true, when_false) = self.proves(&condition);
            bound.set_condition(Some(condition));
        }

        self.facts = Self::with(&self.facts, &when_true);
        let increments: Vec<BoundExpression> = syntax.increments.iter().map(|e| self.bind_expression(Some(e))).collect();
        bound.set_increments(increments);

        self.loop_depth += 1;
        let body = self.bind_statement(syntax.body.as_ref()).unwrap_or_else(|| bound!(BoundNoOp { set_span: syntax.span }).into());
        bound.set_body(body.clone());
        self.loop_depth -= 1;
        self.pop_scope();

        self.facts = self.restored(entry, from);
        if syntax.condition.is_some() && !Self::contains_own_break(Some(&body)) {
            self.facts = Self::with(&self.facts, &when_false);
        }

        bound.into()
    }

    /// A new box each pass for every loop variable an anonymous function shares, holding the value it has: a function
    /// made in a pass keeps that pass's value — a list of rows
    /// built in a `for` loop, each row's markup reading `items[i]`, gets its own row and not the last.
    pub(crate) fn renewals(&mut self, initializer: Option<&BoundStatement>, span: Span) -> Vec<BoundExpression> {
        let mut renewals: Vec<BoundExpression> = Vec::new();
        let Some(BoundStatement::LocalDeclaration(declaration)) = initializer else {
            return renewals;
        };
        let declarators = declaration.declarations().clone();
        for declarator in declarators {
            let r#box = declarator.local;
            let (Some(value), Some(held)) = (r#box.shared_value(), r#box.shared_type()) else {
                continue;
            };
            let current: BoundExpression = bound!(BoundFieldAccess {
                set_target: Some(
                    bound!(BoundLocal { set_local: r#box.clone(), set_type: r#box.r#type(), set_span: span, set_category: ValueCategory::Variable })
                        .into()
                ),
                set_field: value,
                set_type: held.clone(),
                set_span: span,
                set_category: ValueCategory::Variable,
            })
            .into();
            let Some((_, _, creation)) = self.share(&held, Some(current), span) else {
                continue;
            };
            renewals.push(
                bound!(BoundAssignment {
                    set_target: bound!(BoundLocal {
                        set_local: r#box.clone(),
                        set_type: r#box.r#type(),
                        set_span: span,
                        set_category: ValueCategory::Variable,
                    })
                    .into(),
                    set_value: creation,
                    set_type: r#box.r#type(),
                    set_span: span,
                })
                .into(),
            );
        }

        renewals
    }

    pub(crate) fn bind_foreach(&mut self, syntax: &Rc<ForeachStatement>) -> BoundStatement {
        let collection = self.bind_expression(syntax.collection.as_ref());
        let bound = bound!(BoundForeach { set_collection: collection, set_span: syntax.span });

        self.push_scope();

        let element_type = if bound.collection().is_error() { self.types.error() } else { self.resolve_element_type(&bound, syntax) };

        // `foreach (const [key, value] in Object.entries(o))`: an element that is a tuple, an array or an any is taken
        // apart as `const [key, value] = element;` would take it, first thing in the body
        let mut body: Option<Statement> = syntax.body.clone();
        if syntax.is_destructuring && (element_type.as_array().is_some() || element_type.kind() == TypeKind::Any) && syntax.body.is_some() {
            let held = format!("$element{}", self.elements);
            self.elements += 1;
            let element = self.declare_local(&held, element_type.clone(), syntax.span, false, false);
            element.set_is_assigned(true);
            bound.set_locals(vec![element]);
            let unpacked = LocalDeclarationStatement {
                is_const: true,
                is_let_or_const: true,
                is_auto: true,
                declarators: syntax
                    .names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        VariableDeclarator::new(
                            n.name.clone(),
                            n.name_span,
                            Some(Expression::DestructuredExpression(Rc::new(DestructuredExpression {
                                source: Some(Expression::NameExpression(Rc::new(NameExpression {
                                    name: held.clone(),
                                    span: n.name_span,
                                    ..Default::default()
                                }))),
                                index: i as i32,
                                is_item: true,
                                span: n.name_span,
                                ..Default::default()
                            }))),
                        )
                    })
                    .collect(),
                span: syntax.span,
                ..Default::default()
            };
            let original = syntax.body.clone().unwrap();
            let body_span = original.span();
            body = Some(Statement::BlockStatement(Rc::new(BlockStatement {
                statements: vec![Statement::LocalDeclarationStatement(Rc::new(unpacked)), original],
                span: body_span,
            })));
        } else if syntax.is_destructuring {
            self.declare_destructured(&bound, syntax, &element_type);
        } else {
            let r#type = element_type.clone();
            let local = self.declare_local(&syntax.names[0].name, r#type, syntax.names[0].name_span, false, false);
            local.set_is_assigned(true);
            bound.set_locals(vec![local]);
        }

        self.loop_depth += 1;
        let bound_body = self.bind_statement(body.as_ref()).unwrap_or_else(|| bound!(BoundNoOp { set_span: syntax.span }).into());
        bound.set_body(bound_body);
        self.loop_depth -= 1;
        self.pop_scope();

        bound.into()
    }

    /// What a collection's elements are.
    ///
    /// Anything with a `GetIterator()` is enumerable. Bound against the **contract** rather
    /// than against a named library type, because the shape is what the language actually depends on
    /// and a library that spells it differently is still a library.
    pub(crate) fn resolve_element_type(&mut self, bound: &BoundForeach, syntax: &ForeachStatement) -> ASLType {
        let source = bound.collection().r#type();
        let place = syntax.collection.as_ref().map_or(syntax.span, |c| c.span());

        // A string walks its characters: as the char[] it converts to, by index like any array
        if source.kind() == TypeKind::String {
            let characters: ASLType = self.types.array(&self.types.char(), 1).into();
            let converted = self.convert_explicit(bound.collection(), &characters, place);
            bound.set_collection(converted);
            return self.types.char();
        }

        if let Some(array) = source.as_array() {
            return array.element();
        }

        let r#where = place;

        let get_iterator = self
            .lookup_members(Some(&source), "getIterator")
            .into_iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|m| m.parameters().is_empty());

        let Some(get_iterator) = get_iterator else {
            self.report(DiagId::NotEnumerable, r#where, format!("'{}' cannot be iterated", source))
                .push(note("an array can, and so can a type with 'getIterator()'"));
            return self.types.error();
        };

        bound.set_get_iterator(Some(get_iterator.clone()));

        // Through the type GetIterator was DECLARED on, not through the receiver. A
        // `Map<string, int>` reaches it via `Iterable<KeyValue<string, int>>`, and substituting the
        // map's own arguments there gives `Iterator<string>` — an element type nothing ever holds.
        let owner = self.owner_of_member(&Symbol::Method(get_iterator.clone()), Some(&source));
        let iterator_type = self.substituted(&get_iterator.return_type(), owner.as_ref());
        bound.set_iterator_type(Some(iterator_type.clone()));

        let current = self
            .lookup_members(Some(&iterator_type), "current")
            .into_iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|m| m.parameters().is_empty());
        bound.set_current(current.clone());

        let next = self
            .lookup_members(Some(&iterator_type), "next")
            .into_iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|m| m.parameters().is_empty() && m.return_type().kind() == TypeKind::Bool);
        bound.set_next(next.clone());

        let (Some(current), Some(_)) = (current, next) else {
            self.report(DiagId::NotEnumerable, r#where, format!("'{}' is not an iterator", iterator_type))
                .push(note("an iterator has 'next(): bool' and a 'current()' that returns the element"));
            return self.types.error();
        };

        let owner = self.owner_of_member(&Symbol::Method(current.clone()), Some(&iterator_type));
        self.substituted(&current.return_type(), owner.as_ref())
    }

    pub(crate) fn declare_destructured(&mut self, bound: &BoundForeach, syntax: &ForeachStatement, element_type: &ASLType) {
        let fields: Vec<FieldSymbol> = match element_type.as_aggregate() {
            Some(aggregate) => aggregate.definition().members().iter().filter_map(|m| m.as_field().cloned()).filter(|f| !f.is_static()).collect(),
            None => Vec::new(),
        };

        if !element_type.is_error() && fields.len() < syntax.names.len() {
            self.report(
                DiagId::BadDestructure,
                syntax.span,
                format!(
                    "'{}' has {} field{}, and {} names were given",
                    element_type,
                    fields.len(),
                    if fields.len() == 1 { "" } else { "s" },
                    syntax.names.len()
                ),
            );
        }

        let mut locals: Vec<LocalSymbol> = Vec::with_capacity(syntax.names.len());
        let mut chosen: Vec<Option<FieldSymbol>> = Vec::with_capacity(syntax.names.len());

        for (i, name) in syntax.names.iter().enumerate() {
            // Through the element type: a `KeyValue<string, int>` has a `TValue Value`, and `TValue`
            // means int only once the argument is put in.
            let r#type = if i < fields.len() {
                let owner = self.owner_of_member(&Symbol::Field(fields[i].clone()), Some(element_type));
                self.substituted(&fields[i].r#type(), owner.as_ref())
            } else {
                self.types.error()
            };

            let local = self.declare_local(&name.name, r#type, name.name_span, false, false);
            local.set_is_assigned(true);
            locals.push(local);
            chosen.push(fields.get(i).cloned());
        }

        bound.set_locals(locals);
        bound.set_destructured_fields(chosen);
    }

    pub(crate) fn bind_switch(&mut self, syntax: &Rc<SwitchStatement>) -> BoundStatement {
        let value = self.bind_expression(syntax.value.as_ref());
        let mut sections: Vec<BoundSwitchSection> = Vec::with_capacity(syntax.sections.len());

        self.switch_depth += 1;
        let entry: Facts = self.facts.clone();

        // What a pattern label (`case int n when n < 0:`) tests: the value, read once
        let receiver = bound!(BoundConditionalReceiver {
            set_type: value.r#type(),
            set_span: syntax.value.as_ref().map_or(syntax.span, |v| v.span()),
            set_category: ValueCategory::Value,
        });
        let mut named: Option<Vec<LiteralValue>> = Some(Vec::new());
        for section in &syntax.sections {
            self.facts = entry.clone(); // each section is entered from the switch, not from the one above it

            // In the section's scope: the name a pattern gives (`case Dog d:`) is its body's
            self.push_scope();
            let mut labels: Vec<BoundExpression> = Vec::with_capacity(section.labels.len());
            for label in &section.labels {
                let bound_label = match label {
                    Expression::PatternLabelExpression(pattern) => self.bind_pattern_label(pattern, &receiver, &value),
                    _ if value.is_error() => self.bind_expression(Some(label)),
                    _ => {
                        let bound_label = self.bind_expression(Some(label));
                        self.convert(bound_label, &value.r#type(), label.span())
                    }
                };
                labels.push(bound_label);
            }

            // `switch (shape.kind)`: a section knows the members its labels are the kind of (BinderNarrowing)
            // The default, last, knows the members none of the labels above it named
            if !value.is_error() {
                if let Some(discriminant) = self.discriminant(&value) {
                    let values: Vec<Option<LiteralValue>> = labels.iter().map(Self::literal_value).collect();
                    if section.has_default {
                        let last = syntax.sections.last().is_some_and(|l| Rc::ptr_eq(l, section));
                        if labels.is_empty() && last {
                            if let Some(named) = &named {
                                let (_, others) = self.by_discriminant(&discriminant, named);
                                self.facts = Self::with(&self.facts, &others);
                            }
                        }
                    } else if !values.is_empty() && values.iter().all(Option::is_some) {
                        let known: Vec<LiteralValue> = values.iter().flatten().cloned().collect();
                        let (matched, _) = self.by_discriminant(&discriminant, &known);
                        self.facts = Self::with(&self.facts, &matched);
                    }

                    match &mut named {
                        Some(list) if values.iter().all(Option::is_some) => list.extend(values.into_iter().flatten()),
                        _ => named = None,
                    }
                }
            }
            let mut statements: Vec<BoundStatement> = Vec::with_capacity(section.statements.len());
            for statement in &section.statements {
                if let Some(inner) = self.bind_statement(Some(statement)) {
                    statements.push(inner);
                }
            }

            self.pop_scope();
            sections.push(BoundSwitchSection::new(labels, section.has_default, statements));
        }

        self.switch_depth -= 1;

        bound!(BoundSwitch { set_value: value, set_receiver: Some(receiver), set_sections: sections, set_span: syntax.span }).into()
    }

    pub(crate) fn bind_pattern_label(
        &mut self,
        pattern: &PatternLabelExpression,
        receiver: &BoundConditionalReceiver,
        value: &BoundExpression,
    ) -> BoundExpression {
        if value.is_error() {
            return self.make_error(pattern.span);
        }

        self.receivers.push(receiver.clone());
        let condition = match &pattern.condition {
            None => None,
            Some(condition) => {
                let bound_condition = self.bind_expression(Some(condition));
                Some(self.require_bool(bound_condition, "pattern"))
            }
        };
        self.receivers.pop();
        bound!(BoundPatternLabel { set_condition: condition, set_type: self.types.bool(), set_span: pattern.span }).into()
    }

    /// An expression that is a statement: one that does something.
    ///
    /// A call, an assignment, `++` or `--`, `new` and `await` act; anything else
    /// only makes a value, and a statement throws its value away. `"total " + total;` on its own
    /// line is almost always a `return` somebody forgot, so it is an error rather than nothing.
    pub(crate) fn bind_expression_statement(&mut self, syntax: &ExpressionStatement) -> BoundStatement {
        let inner = syntax.expression.as_ref();
        let acts = match inner {
            None => true,
            Some(
                Expression::InvocationExpression(_)
                | Expression::ObjectCreationExpression(_)
                | Expression::AssignmentExpression(_)
                | Expression::AwaitExpression(_)
                | Expression::PostfixExpression(_),
            ) => true,
            Some(Expression::ConditionalAccessExpression(access)) => {
                matches!(access.access, Some(Expression::InvocationExpression(_) | Expression::AssignmentExpression(_)))
            }
            Some(Expression::UnaryExpression(unary)) => matches!(unary.operator, TokenKind::PlusPlus | TokenKind::MinusMinus),
            _ => false,
        };
        let bound = self.bind_expression(inner);
        if !acts && !bound.is_error() {
            self.report(DiagId::NotAStatement, syntax.span, "this makes a value and does nothing with it").push(note(
                "to give it back, write 'return' before it; a statement is a call, an assignment, '++', '--', 'new' or 'await'",
            ));
        }

        if self.linting() && !bound.is_error() {
            self.discarded(&bound, syntax.span);
        }

        bound!(BoundExpressionStatement { set_expression: bound, set_span: syntax.span }).into()
    }

    // A statement's value thrown away: a result that was the call's only work (C#'s CA1806), a promise neither awaited
    // nor kept (C#'s CS4014)
    fn discarded(&mut self, bound: &BoundExpression, span: Span) {
        const PURE_HOLDERS: [&str; 13] = [
            "System.Int", "System.Long", "System.Double", "System.Float", "System.Bool", "System.Char", "System.Math",
            "System.Texts", "System.TOML", "System.XML", "System.JSON", "System.Text.Strings", "System.Text.Numbers",
        ];
        let BoundExpression::Call(call) = bound else {
            return;
        };
        let method = call.method();
        let returns = method.return_type();
        if returns.is_void() || returns.is_error() {
            return;
        }

        let name = method.name().to_string();
        if returns.definition().is_some_and(|promise| Self::is_promise(&promise)) {
            let closure_not_async = self.current_closure.as_ref().is_some_and(|c| !c.is_async());
            if self.r#async.is_some() && !closure_not_async {
                self.report(
                    DiagId::NotAwaited,
                    span,
                    format!("'{name}' gives a promise, and it is neither awaited nor kept: what follows runs before it is done"),
                )
                .push(note(format!("write 'await {name}(...)', or keep it ('const job = {name}(...);') to await later")));
            }
            return;
        }

        let on_string = call.target().is_some_and(|t| t.r#type().kind() == TypeKind::String);
        let holder = match method.container() {
            Some(Symbol::Type(holder)) => PURE_HOLDERS.contains(&holder.instantiated_from().unwrap_or_else(|| holder.clone()).qualified_name().as_str()),
            _ => false,
        };
        let root_member = matches!(name.as_str(), "toString" | "equals" | "getHashCode" | "compareTo" | "getType");
        if (holder || on_string || root_member) && method.parameters_ref().iter().all(|p| p.mode() == ParameterMode::Value) {
            let hint = if on_string {
                "a string never changes: keep the new one ('const upper = name.toUpper();')".to_string()
            } else {
                format!("keep it: 'const result = ...{name}(...);'")
            };
            self.report(DiagId::UnusedResult, span, format!("the result of '{name}' is thrown away, and working it out is all '{name}' does"))
                .push(note(hint));
        }
    }

    pub(crate) fn bind_return(&mut self, syntax: &ReturnStatement) -> BoundStatement {
        let bound = bound!(BoundReturn { set_span: syntax.span });

        // Working out a return type that was not written: what each return gives, nothing converted
        if self.inferred_returns.is_some() && self.current_closure.is_none() {
            if let Some(value) = &syntax.value {
                let bound_value = self.bind_expression(Some(value));
                let value = self.plain(bound_value);
                bound.set_value(Some(value.clone()));
                if let Some(returns) = self.inferred_returns.as_mut() {
                    returns.push(value);
                }
            }

            return bound.into();
        }

        // Inside a closure there is no return type yet: it belongs to the delegate this will be
        // assigned to, and that has not happened. Collected now, checked when it does.
        if let Some(closure) = self.current_closure.clone() {
            if let Some(value) = &syntax.value {
                let bound_value = self.bind_expression(Some(value));
                bound.set_value(Some(bound_value));
            }

            closure.returns_mut().push(bound.clone());
            return bound.into();
        }

        let mut expected = self.method.as_ref().map_or_else(|| self.types.void(), |m| m.return_type());
        let is_constructor = self.method.as_ref().is_some_and(|m| m.kind() == SymbolKind::Constructor);
        let method_name = self.method.as_ref().map_or(String::new(), |m| m.name().to_string());

        // An async function returns the VALUE, not the promise: `async function f(): Promise<int>`
        // ends with `return 5;`, and the promise its caller was handed is what the 5 goes into
        if let Some(context) = &self.r#async {
            expected = context.result.clone();
        }

        // In an iterator a bare `return;` ends the sequence, exactly as `yield break` does, and a
        // `return value;` is meaningless — the values leave through `yield`.
        if self.is_iterator {
            if let Some(value) = &syntax.value {
                self.report(DiagId::IteratorReturnValue, value.span(), "an iterator returns its values through 'yield return'")
                    .push(note("a bare 'return;' ends the sequence, the same as 'yield break;'"));
                let bound_value = self.bind_expression(Some(value));
                bound.set_value(Some(bound_value));
            }

            return bound.into();
        }

        let Some(value_syntax) = &syntax.value else {
            if self.r#async.is_some() && expected.is_void() {
                let result = self.async_result(None, syntax.span);
                bound.set_value(Some(result));
                return bound.into();
            }

            // A bare `return;` ends a script early, giving back nothing
            if self.method.as_ref().is_some_and(|m| m.is_script_body()) && expected == self.types.any() {
                let null = Expression::LiteralExpression(Rc::new(LiteralExpression {
                    literal: TokenKind::Null,
                    text: "null".to_string(),
                    span: syntax.span,
                }));
                let value = self.bind_expression(Some(&null));
                bound.set_value(Some(value));
                return bound.into();
            }

            if !expected.is_void() && !expected.is_error() && !is_constructor && !self.saw_yield {
                self.report(
                    DiagId::MissingReturnValue,
                    syntax.span,
                    format!("'{}' returns '{}', so 'return' needs a value", method_name, expected),
                );
            }

            return bound.into();
        };

        let value = self.bind_expression(Some(value_syntax));
        if expected.is_void() || is_constructor {
            self.report(
                DiagId::ReturnValueInVoid,
                value_syntax.span(),
                if is_constructor {
                    "a constructor does not return a value".to_string()
                } else {
                    format!("'{}' returns 'void', so 'return' takes no value", method_name)
                },
            );
            bound.set_value(Some(value));
            return bound.into();
        }

        let mut converted = self.convert(value, &expected, value_syntax.span());
        if self.r#async.is_some() {
            converted = self.async_result(Some(converted), value_syntax.span());
        }
        bound.set_value(Some(converted));

        bound.into()
    }

    pub(crate) fn bind_try(&mut self, syntax: &Rc<TryStatement>) -> BoundStatement {
        let mut catches: Vec<BoundCatch> = Vec::with_capacity(syntax.catches.len());
        let entry: Facts = self.facts.clone();
        let body = self.bind_block(syntax.body.as_deref());

        for clause in &syntax.catches {
            // A throw may come from anywhere in the body: what it went on to prove is not known here
            self.facts = entry.clone();
            self.push_scope();

            let mut exception_type: Option<ASLType> = None;
            let mut local: Option<LocalSymbol> = None;

            if let Some(type_syntax) = &clause.exception_type {
                let resolved = self.resolve_type_syntax(Some(type_syntax));
                self.check_exception(&resolved, type_syntax.span(), "only an exception can be caught");

                if !clause.name.is_empty() {
                    let declared = self.declare_local(&clause.name, resolved.clone(), clause.name_span, false, false);
                    declared.set_is_assigned(true);
                    local = Some(declared);
                }
                exception_type = Some(resolved);
            }

            self.catch_depth += 1;
            let handler = self.bind_block(clause.body.as_deref());
            self.catch_depth -= 1;
            self.pop_scope();

            catches.push(BoundCatch::new(exception_type, local, handler));
        }

        self.facts = entry;
        let finally_block = syntax.finally_block.as_ref().map(|block| self.bind_block(Some(block)));
        bound!(BoundTry { set_body: body, set_catches: catches, set_finally_block: finally_block, set_span: syntax.span }).into()
    }

    /// `using` IS try/finally.
    ///
    /// The only thing it adds is writing the call for you, so it is desugared here: building the same
    /// bound tree means the generator, the unwind edges and the duplicated finally are all the ones
    /// that already work.
    pub(crate) fn bind_using(&mut self, syntax: &Rc<UsingStatement>) -> BoundStatement {
        self.push_scope();

        let mut resource = self.bind_expression(syntax.resource.as_ref());
        let mut target = resource.clone();
        let mut declaration: Option<BoundLocalDeclaration> = None;

        // The declaration form gets a local, so the body can name it and the dispose call has
        // something to reach after the body has gone.
        if syntax.declares {
            let declared = match &syntax.r#type {
                None => resource.r#type(),
                Some(written) => self.resolve_type_syntax(Some(written)),
            };
            if syntax.r#type.is_some() {
                resource = self.convert(resource, &declared, syntax.span);
            }

            let local = self.declare_local(&syntax.name, declared, syntax.name_span, false, false);
            local.set_is_assigned(true);

            let made = bound!(BoundLocalDeclaration { set_span: syntax.span });
            made.declarations_mut().push(BoundDeclarator::new(local.clone(), Some(resource.clone())));
            declaration = Some(made);

            target = bound!(BoundLocal {
                set_local: local.clone(),
                set_type: local.r#type(),
                set_span: syntax.span,
                set_category: ValueCategory::Variable,
            })
            .into();
        }

        // Disposable is a shape, the way enumerable is: a `Dispose()` taking nothing.
        let mut dispose: Option<MethodSymbol> = None;
        if !target.is_error() {
            dispose = self
                .lookup_members(Some(&target.r#type()), "dispose")
                .into_iter()
                .filter_map(|m| m.as_method().cloned())
                .find(|m| m.parameters().is_empty());

            if dispose.is_none() {
                self.report(
                    DiagId::NotDisposable,
                    syntax.resource.as_ref().map_or(syntax.span, |r| r.span()),
                    format!("'{}' has no 'dispose()'", target.r#type()),
                )
                .push(note("'using' releases what it holds however the block is left, and that is the call it makes"));
            }
        }

        let cleanup = bound!(BoundBlock { set_span: syntax.span });
        if let Some(dispose) = dispose {
            cleanup.set_statements(vec![bound!(BoundExpressionStatement {
                set_expression: bound!(BoundCall {
                    set_target: Some(target.clone()),
                    set_method: dispose.clone(),
                    set_type: dispose.return_type(),
                    set_span: syntax.span,
                })
                .into(),
                set_span: syntax.span,
            })
            .into()]);
        }

        let inner = self.bind_statement(syntax.body.as_ref());
        let attempt = bound!(BoundTry {
            set_body: bound!(BoundBlock { set_statements: inner.into_iter().collect(), set_span: syntax.span }),
            set_finally_block: Some(cleanup),
            set_span: syntax.span,
        });

        self.pop_scope();

        // The declaration has to run before the try, or the resource would be acquired inside the
        // region that releases it.
        match declaration {
            None => attempt.into(),
            Some(declaration) => bound!(BoundBlock { set_statements: vec![declaration.into(), attempt.into()], set_span: syntax.span }).into(),
        }
    }

    pub(crate) fn bind_throw(&mut self, syntax: &ThrowStatement) -> BoundStatement {
        let bound = bound!(BoundThrow { set_span: syntax.span });

        if let Some(value) = &syntax.value {
            let bound_value = self.bind_expression(Some(value));
            let r#type = bound_value.r#type();
            bound.set_value(Some(bound_value));
            self.check_exception(&r#type, value.span(), "only an exception can be thrown");
        } else if self.catch_depth == 0 {
            // A bare `throw;` rethrows what was caught, keeping its stack trace. Outside a catch
            // there is nothing to rethrow.
            self.report(DiagId::RethrowOutsideCatch, syntax.span, "a bare 'throw' rethrows the exception being handled, and there is none here");
        }

        bound.into()
    }

    /// Everything thrown and everything caught is an `Exception`, or something extending one.
    ///
    /// The alternative is a language where a handler has to know every type a program might raise,
    /// and where catching the root is not a guarantee. One root is what makes that guarantee true.
    ///
    /// Enforced only when the library is present. A program compiled without it can still throw,
    /// because the rule is about the library's promise and not about the machine.
    pub(crate) fn check_exception(&mut self, r#type: &ASLType, span: Span, what: &str) -> bool {
        if r#type.is_error() {
            return true;
        }

        let Some(root) = self.compilation.find_type("System.Exception", -1) else {
            return true;
        };

        let mut current = r#type.as_aggregate().map(|a| a.definition());
        while let Some(at) = current {
            if at == root {
                return true;
            }
            current = at.base_symbol();
        }

        self.report(DiagId::NotAnException, span, format!("'{}' is not an exception, and {}", r#type, what))
            .push(note_in(root.span(), "extend 'Exception', or one of the kinds that already do", root.file()));
        false
    }
}
