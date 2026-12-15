use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, note, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::expressions::AwaitExpression;
use crate::syntax::node::{Modifier, ParameterMode};

/// An async function: the promise it returns, its awaits, and the machine it becomes.
///
/// An async function returns a `Promise<T>` (or a `Promise`, written `Promise<void>`).
/// Its body becomes a state machine as an iterator's does: every parameter and local a field, the body
/// one `step` method cut at its awaits. The function itself makes the machine and hands it to
/// `AsyncRun.start` (the library), which runs the body until its first await and gives back the
/// promise. An await hands the promise it waits for to the run and returns; when that promise settles
/// the run steps the machine again, which goes on from where it stopped, with the value or with the
/// rejection thrown there.
///
/// A frame does not survive the return an await makes, so nothing may be held in one across it: an
/// await inside an expression has what was worked out before it (`f(a(), await b)`'s `a()`)
/// put in a local of the machine first, and the await itself moved to a statement of its own. That is
/// [`Binder::spill_awaits`], run on the bound body once it is complete.
impl Binder {
    // Whether a type is the library's Promise, either arity
    pub(crate) fn is_promise(definition: &TypeSymbol) -> bool {
        definition.instantiated_from().unwrap_or_else(|| definition.clone()).qualified_name() == "System.Promise"
    }

    /// What an async function's body needs, or null (reported) when its return type is no promise.
    pub(crate) fn start_async(&mut self) -> Option<AsyncContext> {
        let method = self.method.clone()?;

        // Its return type being worked out (`async function load() { ... }`): its awaits bound as an async
        // function's, what it returns collected as it is (InferReturnType makes it a Promise of that)
        let return_type = method.return_type();
        let inferring = self.inferred_returns.is_some() && return_type.is_error();
        let promise = return_type.as_aggregate();
        if !inferring && promise.as_ref().is_none_or(|p| !Self::is_promise(&p.definition())) {
            if !return_type.is_error() {
                self.report(
                    DiagId::AsyncNotPromise,
                    method.span(),
                    format!("an async function returns a 'Promise', and '{}' returns '{}'", method.name(), return_type),
                )
                .push(note("write ': Promise<int>' (what it gives back), or ': Promise<void>' when it gives nothing"));
            }

            return None;
        }

        let result = if inferring {
            self.types.any()
        } else {
            let promise = promise.expect("a promise");
            if promise.type_arguments().is_empty() {
                self.types.void()
            } else {
                promise.type_arguments()[0].clone()
            }
        };
        self.async_library(&result)
    }

    /// The library an async body runs on, for a promise of that (void: a `Promise`); null when it is not there.
    pub(crate) fn async_library(&self, result: &ASLType) -> Option<AsyncContext> {
        let run = self.compilation.find_type("System.AsyncRun", 0)?;
        let like = self.compilation.find_type("System.PromiseLike", 0)?;
        let body = self.compilation.find_type("System.AsyncBody", 0)?;

        let find = |name: &str| run.members().iter().filter_map(|m| m.as_method().cloned()).find(|m| m.name() == name);
        let start = find(if result.is_void() { "startVoid" } else { "start" })?;
        let suspend = find("suspend")?;
        let resumed = find("resumed")?;
        let finish = find("finish")?;

        Some(AsyncContext {
            result: result.clone(),
            like: self.types.aggregate(&like, &[]).into(),
            body: self.types.aggregate(&body, &[]).into(),
            run,
            start,
            suspend,
            resumed,
            finish,
        })
    }

    /// The return type an async function written without one has: a `Promise` of what it returns
    /// (`Promise<void>` when it returns nothing).
    pub(crate) fn promise_of(&self, result: &ASLType) -> ASLType {
        if result.is_void() || result.is_error() {
            return match self.compilation.find_type("System.Promise", 0) {
                Some(plain) => self.types.aggregate(&plain, &[]).into(),
                None => result.clone(),
            };
        }

        match self.compilation.find_type("System.Promise", 1) {
            Some(generic) => self.types.aggregate(&generic, std::slice::from_ref(result)).into(),
            None => result.clone(),
        }
    }

    /// What awaiting a value of this type gives: void for a `Promise`, `T` for a
    /// `Promise<T>`, null for something that is no promise.
    pub(crate) fn awaited_type(&self, r#type: &ASLType) -> Option<ASLType> {
        let aggregate = r#type.as_aggregate()?;

        if Self::is_promise(&aggregate.definition()) {
            return Some(if aggregate.type_arguments().is_empty() { self.types.void() } else { aggregate.type_arguments()[0].clone() });
        }

        if aggregate.definition().qualified_name() == "System.PromiseLike" {
            Some(self.types.any())
        } else {
            None
        }
    }

    /// `await promise`: the function stops here and goes on with the promise's value.
    pub(crate) fn bind_await(&mut self, syntax: &AwaitExpression) -> BoundExpression {
        let operand = self.bind_expression(syntax.operand.as_ref());
        if operand.is_error() {
            return self.make_error(syntax.span);
        }

        let closure_not_async = self.current_closure.as_ref().is_some_and(|c| !c.is_async());
        let Some(context) = self.r#async.clone().filter(|_| !closure_not_async) else {
            let why = if self.current_closure.is_some() {
                "a function written inside another is not async itself: write it 'async () => { ... }'".to_string()
            } else {
                format!("mark '{}' async, returning a Promise", self.method.as_ref().map_or("it".to_string(), |m| m.name().to_string()))
            };
            self.report(DiagId::AwaitOutsideAsync, syntax.span, "'await' is only allowed in an async function").push(note(why));
            return self.make_error(syntax.span);
        };

        // An `any` is waited for when it holds a promise, as JavaScript's: what it settles with, or the value itself
        if operand.r#type().kind() == TypeKind::Any {
            let awaited = context.run.members().iter().filter_map(|m| m.as_method().cloned()).find(|m| m.name() == "awaited");
            if let Some(awaited) = awaited {
                let call = bound!(BoundCall {
                    set_method: awaited,
                    set_static_owner: Some(self.types.aggregate(&context.run, &[]).into()),
                    set_type: context.like.clone(),
                    set_span: syntax.span,
                    set_arguments: vec![BoundArgument::new(operand, ParameterMode::Value)],
                });
                return bound!(BoundAwait { set_promise: call.into(), set_type: self.types.any(), set_span: syntax.span }).into();
            }
        }

        // A value that is no promise is what awaiting it gives
        let Some(produced) = self.awaited_type(&operand.r#type()) else {
            return operand;
        };

        let promise = self.convert(operand, &context.like, syntax.span);
        let r#await = bound!(BoundAwait {
            set_promise: promise,
            set_type: if produced.is_void() { self.types.void() } else { self.types.any() },
            set_span: syntax.span,
        });

        if produced.is_void() || produced == self.types.any() {
            return r#await.into();
        }

        // The value comes back as `any` (boxed, when it is a number): made what the promise holds
        bound!(BoundConversion {
            set_operand: r#await.into(),
            set_is_explicit: true,
            set_is_unboxing: produced.is_value_type(),
            set_type: produced,
            set_span: syntax.span,
        })
        .into()
    }

    /// An async function's `return value;`: the value, as the `any` the run settles
    /// the caller's promise with (the generator calls `finish`).
    pub(crate) fn async_result(&mut self, value: Option<BoundExpression>, span: Span) -> BoundExpression {
        match value {
            None => bound!(BoundLiteral { set_is_null: true, set_type: self.types.any(), set_span: span }).into(),
            Some(value) => {
                let any = self.types.any();
                self.convert(value, &any, span)
            }
        }
    }

    /// Builds the machine, once the body is bound, spilled, and every local is known.
    pub(crate) fn build_async(&mut self) {
        let (Some(method), Some(owner), Some(context)) = (self.method.clone(), self.r#type.clone(), self.r#async.clone()) else {
            return;
        };
        let file = Some(self.file.file());

        // (Overloads each have one: the name no other member has)
        let mut machine_name = format!("{}$async", method.name());
        let mut n = 1;
        while owner.members().iter().any(|m| m.name() == machine_name) {
            machine_name = format!("{}$async{}", method.name(), n);
            n += 1;
        }
        let machine = TypeSymbol::new(machine_name, AggregateKind::Class);
        machine.set_container(Some(Symbol::Type(owner.clone())));
        machine.set_modifiers(Modifier::Internal | Modifier::Final);
        machine.set_span(method.span());
        machine.set_file(file.clone());
        machine.set_interfaces(vec![context.body.clone()]);
        // Generic over every type parameter in reach, as a closure's type is: a `Box<int>`'s machine holds ints
        let mut type_parameters = owner.type_parameters();
        let owners = owner.type_parameters();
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

        let run_type: ASLType = self.types.aggregate(&context.run, &[]).into();
        let step = MethodSymbol::new(SymbolKind::Method, "step");
        step.set_container(Some(Symbol::Type(machine.clone())));
        step.set_modifiers(Modifier::Public);
        step.set_span(method.span());
        step.set_file(file.clone());
        step.set_return_type(self.types.void());
        let run = ParameterSymbol::new("run", run_type, 0);
        run.set_container(Some(Symbol::Method(step.clone())));
        run.set_span(method.span());
        run.set_file(file.clone());
        step.set_parameters(vec![run]);
        machine.members_mut().push(Symbol::Method(step.clone()));

        let info = AsyncInfo::new();
        info.set_machine(machine.clone());
        info.set_state_field(field("state".to_string(), self.types.int()));
        info.set_self_field(if self.uses_self && !self.is_static { Some(field("capture$self".to_string(), self.self_type())) } else { None });
        info.set_step(step);
        info.set_result(context.result.clone());
        info.set_body_type(context.body.clone());
        info.set_start(context.start.clone());
        info.set_suspend(context.suspend.clone());
        info.set_resumed(context.resumed.clone());
        info.set_finish(context.finish.clone());

        // A parameter is read after the first await, when the caller's frame has gone; every local
        // for the same reason
        for parameter in method.parameters() {
            let slot = field(format!("arg${}", parameter.name()), parameter.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Parameter(parameter), slot));
        }

        for local in &self.all_locals {
            let count = info.slots().len();
            let slot = field(format!("local${}${}", local.name(), count), local.r#type());
            info.slots_mut().push(BoundCapture::new(Symbol::Local(local.clone()), slot));
        }

        self.compilation.add_async(&method, info);
    }

    // ---- spilling -------------------------------------------------------------------------------------

    /// Moves every await in the body to a statement of its own: `const t = await p;`.
    ///
    /// What is worked out before an await in the same expression is kept in a local of its own first, so
    /// it is evaluated in the order it was written and survives the stop. `&&`, `||`
    /// and `?:` with an await on the side that may not run become an `if`; a loop whose test
    /// awaits tests at the top of its body.
    pub(crate) fn spill_awaits(&mut self, body: &BoundBlock) {
        let statements = self.spill_all(body.statements());
        body.set_statements(statements);
    }

    pub(crate) fn spill_all(&mut self, statements: Vec<BoundStatement>) -> Vec<BoundStatement> {
        let mut spilled = Vec::new();
        for statement in statements {
            spilled.extend(self.spill(statement));
        }

        spilled
    }

    // One statement, as the statements it becomes
    pub(crate) fn spill(&mut self, statement: BoundStatement) -> Vec<BoundStatement> {
        let mut before: Vec<BoundStatement> = Vec::new();
        match &statement {
            BoundStatement::Block(block) => self.spill_awaits(block),

            BoundStatement::ExpressionStatement(expression) if Self::has_await(Some(&expression.expression())) => {
                // `await p;` with nothing to keep: the await is the statement
                match expression.expression() {
                    BoundExpression::Await(bare) if bare.r#type().is_void() => {
                        let promise = self.spill_value(bare.promise(), &mut before);
                        bare.set_promise(promise);
                    }
                    value => {
                        let value = self.spill_value(value, &mut before);
                        expression.set_expression(value);
                    }
                }
            }

            BoundStatement::LocalDeclaration(declaration) if declaration.declarations().iter().any(|d| Self::has_await(d.initializer.as_ref())) => {
                // One declaration a declarator, so each initialiser's awaits come right before it
                for declarator in declaration.declarations() {
                    let one = bound!(BoundLocalDeclaration { set_span: declaration.span() });
                    let initializer = declarator.initializer.clone().map(|i| self.spill_value(i, &mut before));
                    one.declarations_mut().push(BoundDeclarator { initializer, ..declarator.clone() });
                    before.push(one.into());
                }

                return before;
            }

            BoundStatement::Return(returned) if Self::has_await(returned.value().as_ref()) => {
                let value = self.spill_value(returned.value().expect("a value"), &mut before);
                returned.set_value(Some(value));
            }

            BoundStatement::Throw(thrown) if Self::has_await(thrown.value().as_ref()) => {
                let value = self.spill_value(thrown.value().expect("a value"), &mut before);
                thrown.set_value(Some(value));
            }

            BoundStatement::If(branch) => {
                if Self::has_await(Some(&branch.condition())) {
                    let condition = self.spill_value(branch.condition(), &mut before);
                    branch.set_condition(condition);
                }

                let then = branch.then_branch();
                let span = then.span();
                let spilled = self.spill(then);
                branch.set_then_branch(Self::block(spilled, span));
                if let Some(otherwise) = branch.else_branch() {
                    let span = otherwise.span();
                    let spilled = self.spill(otherwise);
                    branch.set_else_branch(Some(Self::block(spilled, span)));
                }
            }

            BoundStatement::While(r#loop) => {
                let body = r#loop.body();
                let span = body.span();
                let spilled = self.spill(body);
                r#loop.set_body(Self::block(spilled, span));
                if Self::has_await(Some(&r#loop.condition())) {
                    if r#loop.is_do_while() {
                        self.unsupported(r#loop.condition().span());
                    } else {
                        let tested = self.tested_inside(r#loop.condition(), r#loop.body());
                        r#loop.set_body(tested);
                        let condition_span = r#loop.condition().span();
                        r#loop.set_condition(self.r#true(condition_span).into());
                    }
                }
            }

            BoundStatement::For(r#loop) => {
                let body = r#loop.body();
                let span = body.span();
                let spilled = self.spill(body);
                r#loop.set_body(Self::block(spilled, span));
                if Self::has_await_statement(r#loop.initializer().as_ref()) || r#loop.increments().iter().any(|i| Self::has_await(Some(i))) {
                    self.unsupported(r#loop.span());
                } else if let Some(condition) = r#loop.condition().filter(|c| Self::has_await(Some(c))) {
                    let tested = self.tested_inside(condition, r#loop.body());
                    r#loop.set_body(tested);
                    r#loop.set_condition(None);
                }
            }

            BoundStatement::Foreach(r#loop) => {
                if Self::has_await(Some(&r#loop.collection())) {
                    let collection = self.spill_value(r#loop.collection(), &mut before);
                    r#loop.set_collection(collection);
                }

                // The loop's own state outlives an await in its body only as fields
                let int = self.types.int();
                r#loop.set_kept_collection(Some(self.temporary(r#loop.collection().r#type(), r#loop.span())));
                r#loop.set_kept_cursor(Some(self.temporary(r#loop.iterator_type().unwrap_or(int), r#loop.span())));

                let body = r#loop.body();
                let span = body.span();
                let spilled = self.spill(body);
                r#loop.set_body(Self::block(spilled, span));
            }

            BoundStatement::Switch(selection) => {
                if Self::has_await(Some(&selection.value())) {
                    let value = self.spill_value(selection.value(), &mut before);
                    selection.set_value(value);
                }

                let sections: Vec<BoundSwitchSection> = selection
                    .sections()
                    .into_iter()
                    .map(|s| BoundSwitchSection { statements: self.spill_all(s.statements.clone()), ..s })
                    .collect();
                selection.set_sections(sections);
            }

            BoundStatement::Try(attempt) => {
                self.spill_awaits(&attempt.body());
                for handler in attempt.catches() {
                    self.spill_awaits(&handler.body);
                }

                if let Some(last) = attempt.finally_block() {
                    self.spill_awaits(&last);
                }
            }

            BoundStatement::YieldReturn(yielded) if Self::has_await(Some(&yielded.value())) => self.unsupported(yielded.span()),

            _ => {}
        }

        before.push(statement);
        before
    }

    /// Every `foreach` in an iterator's body keeps what it walks and where it is in locals, fields of
    /// the machine, as an async function's do: a `yield` in the loop returns, and a frame does not come back.
    pub(crate) fn keep_loops(&mut self, statement: Option<&BoundStatement>) {
        match statement {
            Some(BoundStatement::Block(block)) => {
                for inner in block.statements() {
                    self.keep_loops(Some(&inner));
                }
            }
            Some(BoundStatement::Foreach(r#loop)) => {
                if r#loop.kept_collection().is_none() {
                    r#loop.set_kept_collection(Some(self.temporary(r#loop.collection().r#type(), r#loop.span())));
                }
                if r#loop.kept_cursor().is_none() {
                    let int = self.types.int();
                    r#loop.set_kept_cursor(Some(self.temporary(r#loop.iterator_type().unwrap_or(int), r#loop.span())));
                }
                self.keep_loops(Some(&r#loop.body()));
            }
            Some(BoundStatement::If(branch)) => {
                self.keep_loops(Some(&branch.then_branch()));
                self.keep_loops(branch.else_branch().as_ref());
            }
            Some(BoundStatement::While(r#loop)) => self.keep_loops(Some(&r#loop.body())),
            Some(BoundStatement::For(r#loop)) => self.keep_loops(Some(&r#loop.body())),
            Some(BoundStatement::Switch(selection)) => {
                for section in selection.sections() {
                    for inner in &section.statements {
                        self.keep_loops(Some(inner));
                    }
                }
            }
            Some(BoundStatement::Try(attempt)) => {
                self.keep_loops(Some(&attempt.body().into()));
                for handler in attempt.catches() {
                    self.keep_loops(Some(&handler.body.clone().into()));
                }
                self.keep_loops(attempt.finally_block().map(BoundStatement::from).as_ref());
            }
            _ => {}
        }
    }

    // `while (await ok()) { ... }` as `while (true) { const t = await ok(); if (t) { } else { break; } ... }`
    pub(crate) fn tested_inside(&mut self, condition: BoundExpression, body: BoundStatement) -> BoundStatement {
        let mut test: Vec<BoundStatement> = Vec::new();
        let span = condition.span();
        let value = self.spill_value(condition, &mut test);
        test.push(
            bound!(BoundIf {
                set_condition: value,
                set_then_branch: bound!(BoundBlock { set_span: span }).into(),
                set_else_branch: Some(bound!(BoundBreak { set_span: span }).into()),
                set_span: span,
            })
            .into(),
        );
        let body_span = body.span();
        test.push(body);
        bound!(BoundBlock { set_statements: test, set_span: body_span }).into()
    }

    /// An expression with its awaits moved into `before`: what is left
    /// awaits nothing, and reads what the statements before it worked out.
    pub(crate) fn spill_value(&mut self, expression: BoundExpression, before: &mut Vec<BoundStatement>) -> BoundExpression {
        if !Self::has_await(Some(&expression)) {
            return expression;
        }

        match &expression {
            BoundExpression::Await(r#await) => {
                let promise = self.spill_value(r#await.promise(), before);
                r#await.set_promise(promise);
                if r#await.r#type().is_void() {
                    before.push(bound!(BoundExpressionStatement { set_expression: expression.clone(), set_span: r#await.span() }).into());
                    return bound!(BoundLiteral { set_is_null: true, set_type: self.types.any(), set_span: r#await.span() }).into();
                }

                self.keep(expression.clone(), before)
            }

            BoundExpression::Conversion(conversion) => {
                let operand = self.spill_value(conversion.operand(), before);
                conversion.set_operand(operand);
                expression
            }

            BoundExpression::TypeCast(cast) => {
                let operand = self.spill_value(cast.operand(), before);
                cast.set_operand(operand);
                expression
            }

            BoundExpression::TypeTest(test) => {
                let operand = self.spill_value(test.operand(), before);
                test.set_operand(operand);
                expression
            }

            BoundExpression::Unary(unary) if !matches!(unary.operator(), TokenKind::PlusPlus | TokenKind::MinusMinus) => {
                let operand = self.spill_value(unary.operand(), before);
                unary.set_operand(operand);
                expression
            }

            BoundExpression::Binary(logical)
                if matches!(logical.operator(), TokenKind::AmpersandAmpersand | TokenKind::PipePipe) && Self::has_await(Some(&logical.right())) =>
            {
                // The right side runs only when the left does not decide
                let span = logical.span();
                let result = self.temporary(logical.r#type(), span);
                let left = self.spill_value(logical.left(), before);
                before.push(Self::declare(&result, Some(left), span).into());
                let mut right: Vec<BoundStatement> = Vec::new();
                let value = self.spill_value(logical.right(), &mut right);
                right.push(Self::assign(&result, value, span));
                let and = logical.operator() == TokenKind::AmpersandAmpersand;
                let right = Self::block(right, span);
                before.push(
                    bound!(BoundIf {
                        set_condition: Self::read(&result, span).into(),
                        set_then_branch: if and { right.clone() } else { bound!(BoundBlock { set_span: span }).into() },
                        set_else_branch: if and { None } else { Some(right) },
                        set_span: span,
                    })
                    .into(),
                );
                Self::read(&result, span).into()
            }

            BoundExpression::Binary(binary) => {
                let parts = self.ordered(vec![binary.left(), binary.right()], before, 0);
                binary.set_left(parts[0].clone());
                binary.set_right(parts[1].clone());
                expression
            }

            BoundExpression::Sequence(sequence) => {
                let mut all = sequence.before();
                all.push(sequence.value());
                let mut parts = self.ordered(all, before, 0);
                let value = parts.pop().expect("a value");
                sequence.set_before(parts);
                sequence.set_value(value);
                expression
            }

            BoundExpression::DynamicMethodCall(method) => {
                let parts = self.ordered(vec![method.target(), method.arguments()], before, 0);
                method.set_target(parts[0].clone());
                method.set_arguments(parts[1].clone());
                expression
            }

            BoundExpression::DynamicInvoke(invoke) => {
                let parts = self.ordered(vec![invoke.callee(), invoke.arguments()], before, 0);
                invoke.set_callee(parts[0].clone());
                invoke.set_arguments(parts[1].clone());
                expression
            }

            BoundExpression::DynamicBinary(binary) => {
                let parts = self.ordered(vec![binary.left(), binary.right()], before, 0);
                binary.set_left(parts[0].clone());
                binary.set_right(parts[1].clone());
                expression
            }

            BoundExpression::Conditional(choice) if Self::has_await(Some(&choice.when_true())) || Self::has_await(Some(&choice.when_false())) => {
                let span = choice.span();
                let result = self.temporary(choice.r#type(), span);
                before.push(Self::declare(&result, None, span).into());
                let condition = self.spill_value(choice.condition(), before);
                let mut when_true: Vec<BoundStatement> = Vec::new();
                let a = self.spill_value(choice.when_true(), &mut when_true);
                when_true.push(Self::assign(&result, a, span));
                let mut when_false: Vec<BoundStatement> = Vec::new();
                let b = self.spill_value(choice.when_false(), &mut when_false);
                when_false.push(Self::assign(&result, b, span));
                before.push(
                    bound!(BoundIf {
                        set_condition: condition,
                        set_then_branch: Self::block(when_true, span),
                        set_else_branch: Some(Self::block(when_false, span)),
                        set_span: span,
                    })
                    .into(),
                );
                Self::read(&result, span).into()
            }

            BoundExpression::Conditional(choice) => {
                let condition = self.spill_value(choice.condition(), before);
                choice.set_condition(condition);
                expression
            }

            BoundExpression::Call(call) if call.arguments().iter().all(|a| a.mode == ParameterMode::Value || !Self::has_await(Some(&a.value))) => {
                let mut parts: Vec<BoundExpression> = Vec::new();
                if let Some(target) = call.target() {
                    parts.push(target);
                }

                parts.extend(call.arguments().iter().map(|a| a.value.clone()));
                let fixed = if matches!(call.target(), Some(BoundExpression::Super(_))) { 1 } else { 0 };
                let spilled = self.ordered(parts, before, fixed);
                let mut at = 0;
                if call.target().is_some() {
                    call.set_target(Some(spilled[at].clone()));
                    at += 1;
                }

                let arguments: Vec<BoundArgument> = call
                    .arguments()
                    .into_iter()
                    .map(|a| {
                        let value = spilled[at].clone();
                        at += 1;
                        BoundArgument { value, ..a }
                    })
                    .collect();
                call.set_arguments(arguments);
                expression
            }

            BoundExpression::DelegateCall(call) => {
                let mut parts = vec![call.target()];
                parts.extend(call.arguments().iter().map(|a| a.value.clone()));
                let spilled = self.ordered(parts, before, 0);
                call.set_target(spilled[0].clone());
                let arguments: Vec<BoundArgument> =
                    call.arguments().into_iter().enumerate().map(|(i, a)| BoundArgument { value: spilled[i + 1].clone(), ..a }).collect();
                call.set_arguments(arguments);
                expression
            }

            BoundExpression::ObjectCreation(creation) => {
                let parts: Vec<BoundExpression> = creation.arguments().iter().map(|a| a.value.clone()).collect();
                let spilled = self.ordered(parts, before, 0);
                let arguments: Vec<BoundArgument> =
                    creation.arguments().into_iter().enumerate().map(|(i, a)| BoundArgument { value: spilled[i].clone(), ..a }).collect();
                creation.set_arguments(arguments);
                expression
            }

            BoundExpression::FieldAccess(field) if field.target().is_some() => {
                let target = self.spill_value(field.target().expect("a target"), before);
                field.set_target(Some(target));
                expression
            }

            BoundExpression::PropertyAccess(property) if property.target().is_some() && property.indices().is_empty() => {
                let target = self.spill_value(property.target().expect("a target"), before);
                property.set_target(Some(target));
                expression
            }

            BoundExpression::ArrayLength(length) => {
                let target = self.spill_value(length.target(), before);
                length.set_target(target);
                expression
            }

            BoundExpression::StringLength(length) => {
                let target = self.spill_value(length.target(), before);
                length.set_target(target);
                expression
            }

            BoundExpression::DynamicMember(member) => {
                let target = self.spill_value(member.target(), before);
                member.set_target(target);
                expression
            }

            BoundExpression::DynamicTruthy(truthy) => {
                let value = self.spill_value(truthy.value(), before);
                truthy.set_value(value);
                expression
            }

            BoundExpression::ElementAccess(element) => {
                let mut parts = vec![element.target()];
                parts.extend(element.indices());
                let mut spilled = self.ordered(parts, before, 0);
                let target = spilled.remove(0);
                element.set_target(target);
                element.set_indices(spilled);
                expression
            }

            BoundExpression::StringIndex(index) => {
                let spilled = self.ordered(vec![index.target(), index.index()], before, 0);
                index.set_target(spilled[0].clone());
                index.set_index(spilled[1].clone());
                expression
            }

            BoundExpression::DynamicIndex(index) => {
                let spilled = self.ordered(vec![index.target(), index.index()], before, 0);
                index.set_target(spilled[0].clone());
                index.set_index(spilled[1].clone());
                expression
            }

            BoundExpression::ArrayLiteral(array) => {
                let elements = self.ordered(array.elements(), before, 0);
                array.set_elements(elements);
                expression
            }

            BoundExpression::ObjectLiteral(literal) if literal.natural().is_none() => {
                let members = literal.members();
                let spilled = self.ordered(members.iter().map(|(_, v)| v.clone()).collect(), before, 0);
                literal.set_members(members.into_iter().zip(spilled).map(|((key, _), value)| (key, value)).collect());
                expression
            }

            BoundExpression::ArrayCreation(creation) if creation.length().is_some() && creation.elements().is_empty() => {
                let length = self.spill_value(creation.length().expect("a length"), before);
                creation.set_length(Some(length));
                expression
            }

            BoundExpression::ArrayCreation(creation) if creation.length().is_none_or(|l| !Self::has_await(Some(&l))) => {
                let elements = self.ordered(creation.elements(), before, 0);
                creation.set_elements(elements);
                expression
            }

            BoundExpression::Assignment(assignment) if matches!(assignment.target(), BoundExpression::Local(_) | BoundExpression::Parameter(_)) => {
                let value = self.spill_value(assignment.value(), before);
                assignment.set_value(value);
                expression
            }

            BoundExpression::Assignment(assignment) if matches!(&assignment.target(), BoundExpression::FieldAccess(f) if f.target().is_some()) => {
                let BoundExpression::FieldAccess(field) = assignment.target() else { unreachable!() };
                let spilled = self.ordered(vec![field.target().expect("a receiver"), assignment.value()], before, 0);
                field.set_target(Some(spilled[0].clone()));
                assignment.set_value(spilled[1].clone());
                expression
            }

            BoundExpression::Assignment(assignment) if matches!(&assignment.target(), BoundExpression::FieldAccess(_)) => {
                let value = self.spill_value(assignment.value(), before);
                assignment.set_value(value);
                expression
            }

            BoundExpression::Assignment(assignment) if matches!(&assignment.target(), BoundExpression::ElementAccess(_)) => {
                let BoundExpression::ElementAccess(element) = assignment.target() else { unreachable!() };
                let mut parts = vec![element.target()];
                parts.extend(element.indices());
                parts.push(assignment.value());
                let mut spilled = self.ordered(parts, before, 0);
                let value = spilled.pop().expect("a value");
                let target = spilled.remove(0);
                element.set_target(target);
                element.set_indices(spilled);
                assignment.set_value(value);
                expression
            }

            _ => {
                self.unsupported(expression.span());
                expression
            }
        }
    }

    // Parts evaluated left to right: each one before the last that awaits is kept in a local, so the
    // await cannot see it change and it survives the stop. The first `fixed_count` are left as they are.
    pub(crate) fn ordered(&mut self, parts: Vec<BoundExpression>, before: &mut Vec<BoundStatement>, fixed_count: usize) -> Vec<BoundExpression> {
        let mut spilled = parts;
        let last = spilled.iter().rposition(|p| Self::has_await(Some(p)));

        let Some(last) = last else {
            return spilled;
        };

        for i in 0..last {
            let part = self.spill_value(spilled[i].clone(), before);
            spilled[i] = if i < fixed_count || Self::stable(&part) { part } else { self.keep(part, before) };
        }

        spilled[last] = self.spill_value(spilled[last].clone(), before);
        spilled
    }

    // What reads the same after an await as before it, and so needs no local
    pub(crate) fn stable(expression: &BoundExpression) -> bool {
        match expression {
            BoundExpression::Literal(_)
            | BoundExpression::Self_(_)
            | BoundExpression::Super(_)
            | BoundExpression::TypeExpression(_)
            | BoundExpression::EnumMemberAccess(_)
            | BoundExpression::Typeof(_)
            | BoundExpression::DefaultValue(_)
            | BoundExpression::AnonymousMethod(_) => true,
            BoundExpression::DelegateCreation(creation) => matches!(creation.receiver(), None | Some(BoundExpression::Self_(_))),
            _ => false,
        }
    }

    // `const t = value;`, and `t` where the value was
    pub(crate) fn keep(&mut self, value: BoundExpression, before: &mut Vec<BoundStatement>) -> BoundExpression {
        let kept = self.temporary(value.r#type(), value.span());
        let span = value.span();
        before.push(Self::declare(&kept, Some(value), span).into());
        Self::read(&kept, span).into()
    }

    pub(crate) fn temporary(&mut self, r#type: ASLType, span: Span) -> LocalSymbol {
        let local = LocalSymbol::new(format!("await${}", self.spilled), r#type);
        self.spilled += 1;
        local.set_container(self.method.clone().map(Symbol::Method));
        local.set_span(span);
        local.set_file(Some(self.file.file()));
        local.set_is_assigned(true);

        self.all_locals.push(local.clone());
        local
    }

    pub(crate) fn declare(local: &LocalSymbol, value: Option<BoundExpression>, span: Span) -> BoundLocalDeclaration {
        let declaration = bound!(BoundLocalDeclaration { set_span: span });
        declaration.declarations_mut().push(BoundDeclarator::new(local.clone(), value));
        declaration
    }

    pub(crate) fn assign(local: &LocalSymbol, value: BoundExpression, span: Span) -> BoundStatement {
        bound!(BoundExpressionStatement {
            set_expression: bound!(BoundAssignment {
                set_target: bound!(BoundLocal { set_local: local.clone(), set_type: local.r#type(), set_span: span, set_category: ValueCategory::Variable }).into(),
                set_value: value,
                set_type: local.r#type(),
                set_span: span,
            })
            .into(),
            set_span: span,
        })
        .into()
    }

    pub(crate) fn read(local: &LocalSymbol, span: Span) -> BoundLocal {
        bound!(BoundLocal { set_local: local.clone(), set_type: local.r#type(), set_span: span, set_category: ValueCategory::Variable })
    }

    pub(crate) fn r#true(&self, span: Span) -> BoundLiteral {
        bound!(BoundLiteral { set_bool_value: true, set_type: self.types.bool(), set_span: span })
    }

    pub(crate) fn block(mut statements: Vec<BoundStatement>, span: Span) -> BoundStatement {
        if statements.len() == 1 && matches!(statements[0], BoundStatement::Block(_)) {
            return statements.pop().expect("one statement");
        }
        bound!(BoundBlock { set_statements: statements, set_span: span }).into()
    }

    pub(crate) fn unsupported(&self, span: Span) {
        self.report(DiagId::AwaitNotHere, span, "'await' cannot be used here").push(note("await into a 'const' first, and use that here"));
    }

    // ---- finding awaits ---------------------------------------------------------------------------------

    pub(crate) fn has_await_statement(statement: Option<&BoundStatement>) -> bool {
        match statement {
            None => false,
            Some(BoundStatement::ExpressionStatement(expression)) => Self::has_await(Some(&expression.expression())),
            Some(BoundStatement::LocalDeclaration(declaration)) => declaration.declarations().iter().any(|d| Self::has_await(d.initializer.as_ref())),
            Some(BoundStatement::Block(block)) => block.statements().iter().any(|s| Self::has_await_statement(Some(s))),
            _ => false,
        }
    }

    // Not inside a function written in the body: an await there is that function's, and an error
    pub(crate) fn has_await(expression: Option<&BoundExpression>) -> bool {
        match expression {
            None => false,
            Some(BoundExpression::Await(_)) => true,
            Some(BoundExpression::AnonymousMethod(_)) => false,
            Some(expression) => Self::children(expression).iter().any(|c| Self::has_await(c.as_ref())),
        }
    }

    pub(crate) fn children(expression: &BoundExpression) -> Vec<Option<BoundExpression>> {
        fn values(arguments: Vec<BoundArgument>) -> impl Iterator<Item = Option<BoundExpression>> {
            arguments.into_iter().map(|a| Some(a.value))
        }
        fn all(items: Vec<BoundExpression>) -> impl Iterator<Item = Option<BoundExpression>> {
            items.into_iter().map(Some)
        }

        match expression {
            BoundExpression::FieldAccess(e) => vec![e.target()],
            BoundExpression::Call(e) => std::iter::once(e.target()).chain(values(e.arguments())).collect(),
            BoundExpression::ObjectCreation(e) => values(e.arguments()).collect(),
            BoundExpression::ArrayCreation(e) => std::iter::once(e.length()).chain(all(e.elements())).collect(),
            BoundExpression::ArrayLength(e) => vec![Some(e.target())],
            BoundExpression::DynamicMember(e) => vec![Some(e.target())],
            BoundExpression::DynamicBinary(e) => vec![Some(e.left()), Some(e.right())],
            BoundExpression::DynamicMethodCall(e) => vec![Some(e.target()), Some(e.arguments())],
            BoundExpression::DynamicInvoke(e) => vec![Some(e.callee()), Some(e.arguments())],
            BoundExpression::DynamicIndex(e) => vec![Some(e.target()), Some(e.index())],
            BoundExpression::ObjectSpread(e) => vec![Some(e.parts())],
            BoundExpression::DynamicTruthy(e) => vec![Some(e.value())],
            BoundExpression::StringLength(e) => vec![Some(e.target())],
            BoundExpression::StringIndex(e) => vec![Some(e.target()), Some(e.index())],
            BoundExpression::ElementAccess(e) => std::iter::once(Some(e.target())).chain(all(e.indices())).collect(),
            BoundExpression::Conversion(e) => vec![Some(e.operand())],
            BoundExpression::Unary(e) => vec![Some(e.operand())],
            BoundExpression::Binary(e) => vec![Some(e.left()), Some(e.right())],
            BoundExpression::Assignment(e) => vec![Some(e.target()), Some(e.value())],
            BoundExpression::Conditional(e) => vec![Some(e.condition()), Some(e.when_true()), Some(e.when_false())],
            BoundExpression::ConditionalAccess(e) => vec![Some(e.target()), Some(e.access())],
            BoundExpression::InitializedCreation(e) => std::iter::once(Some(e.creation())).chain(all(e.actions())).collect(),
            BoundExpression::Sequence(e) => all(e.before()).chain(std::iter::once(Some(e.value()))).collect(),
            BoundExpression::SwitchExpression(e) => {
                std::iter::once(Some(e.value())).chain(e.arms().into_iter().flat_map(|(condition, result)| [condition, Some(result)])).collect()
            }
            BoundExpression::TypeTest(e) => vec![Some(e.operand())],
            BoundExpression::TypeCast(e) => vec![Some(e.operand())],
            BoundExpression::PropertyAccess(e) => std::iter::once(e.target()).chain(all(e.indices())).collect(),
            BoundExpression::ObjectLiteral(e) => e.members().into_iter().map(|(_, v)| Some(v)).chain(std::iter::once(e.natural())).collect(),
            BoundExpression::ArrayLiteral(e) => std::iter::once(e.natural()).chain(all(e.elements())).collect(),
            BoundExpression::MethodReference(e) => vec![e.receiver()],
            BoundExpression::DelegateCreation(e) => vec![e.receiver()],
            BoundExpression::DelegateCall(e) => std::iter::once(Some(e.target())).chain(values(e.arguments())).collect(),
            _ => Vec::new(),
        }
    }
}

/// What an async body runs on: the library's run, its promise types and the calls the machine makes.
#[derive(Clone)]
pub(crate) struct AsyncContext {
    pub result: ASLType,
    pub run: TypeSymbol,
    pub like: ASLType,
    pub body: ASLType,
    pub start: MethodSymbol,
    pub suspend: MethodSymbol,
    pub resumed: MethodSymbol,
    pub finish: MethodSymbol,
}
