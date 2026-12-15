use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::{BytecodeInstruction, BytecodeOperand, FunctionRef};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::Op;
use super::optimise::Optimise;
use crate::semantics::bound_tree::{AsyncInfo, BoundAwait, BoundBlock, BoundReturn};
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{MethodSymbol, Symbol, TypeSymbol};

/// An async function: one bound body, two functions (see [`AsyncInfo`]).
impl<'a> BytecodeGenerator<'a> {
    pub(crate) fn generate_async_method(&mut self, method: &MethodSymbol, body: &BoundBlock, info: &AsyncInfo) {
        let (machine, constructed) = self.machine_at(&info.machine());
        let machine_type = BytecodeType::new(BytecodeTypeKind::Ptr, Some(machine.clone()));
        let start = self.generate_async_start(method, info, &machine, machine_type.clone());
        Optimise::run(&mut start.borrow_mut());
        let step_symbol = self.machine_method(&info.step(), constructed.as_ref());
        let step = self.generate_async_step(body, info, &step_symbol, machine_type);
        Optimise::run(&mut step.borrow_mut());
    }

    /// The machine as this body is generated: the generic machine at the arguments in reach (a
    /// `Box<int>`'s holds ints), or the machine itself where nothing is generic.
    pub(crate) fn machine_at(&mut self, machine: &TypeSymbol) -> (TypeSymbol, Option<ASLType>) {
        let parameters = machine.type_parameters();
        if parameters.is_empty() || self.substitution.borrow().is_empty() {
            return (machine.clone(), None);
        }

        let arguments: Vec<ASLType> = parameters
            .iter()
            .map(|p| {
                let parameter: ASLType = self.types.parameter(p).into();
                self.concrete(&parameter)
            })
            .collect();
        let constructed: ASLType = self.types.aggregate(machine, &arguments).into();
        let instantiated = self.instantiated_type(Some(&constructed)).unwrap_or_else(|| machine.clone());
        (instantiated, Some(constructed))
    }

    /// One of the machine's methods at those arguments: the name dispatch looks for on it.
    pub(crate) fn machine_method(&mut self, method: &MethodSymbol, constructed: Option<&ASLType>) -> MethodSymbol {
        match constructed {
            None => method.clone(),
            Some(constructed) => self.instantiated(Some(method), Some(constructed), &[]).unwrap_or_else(|| method.clone()),
        }
    }

    /// The function the caller sees: makes the machine, copies the arguments in, and hands it to
    /// `AsyncRun.start`, which runs the body up to its first await and returns the promise.
    fn generate_async_start(
        &mut self,
        method: &MethodSymbol,
        info: &AsyncInfo,
        machine_symbol: &TypeSymbol,
        machine_type: BytecodeType,
    ) -> FunctionRef {
        self.locals.clear();
        self.parameter_slots.clear();
        self.captured_fields.clear();
        self.captured_self = None;
        self.iterator = None;
        self.async_ = None;

        let start = self.module.add_function(Some(method.clone()), method.qualified_name());
        self.builder.begin(&start);
        start.borrow_mut().return_type = self.type_of(Some(&method.return_type()));

        let owner: Option<TypeSymbol> = method.container().and_then(|c| c.as_type().cloned());
        let has_receiver = owner.is_some() && !method.is_static();
        let self_type: Option<BytecodeType> = match (&owner, has_receiver) {
            (Some(owner), true) => {
                let own: ASLType = self.types.self_type(owner).into();
                Some(self.type_of(Some(&own)))
            }
            _ => None,
        };

        if let Some(self_type) = &self_type {
            let mut start = start.borrow_mut();
            start.parameter_types.push(self_type.clone());
            start.parameter_names.push("self".to_string());
        }

        for parameter in method.parameters() {
            let parameter_type = self.type_of(Some(&parameter.r#type()));
            let mut start = start.borrow_mut();
            start.parameter_types.push(parameter_type);
            start.parameter_names.push(parameter.name().to_string());
        }

        let entry = start.borrow_mut().add_block("bb0");
        self.builder.set_block(Some(entry));
        let machine = self.builder.emit_symbol(Op::New, machine_type, Some(Symbol::Type(machine_symbol.clone())), &[]);

        // A closure's: what it holds copied in (its captures, the instance it was written in)
        for (from, to) in info.copies() {
            let from_type = self.type_of(Some(&from.r#type()));
            let held = self.builder.emit_symbol(
                Op::FieldLoad,
                from_type.clone(),
                Some(Symbol::Field(from)),
                &[BytecodeOperand::parameter(0)],
            );
            self.builder.emit_void(Op::FieldStore, from_type, Some(Symbol::Field(to)), &[machine.clone(), held]);
        }

        if let (Some(self_field), Some(self_type), false) = (info.self_field(), &self_type, info.is_closure()) {
            self.builder.emit_void(
                Op::FieldStore,
                self_type.clone(),
                Some(Symbol::Field(self_field)),
                &[machine.clone(), BytecodeOperand::parameter(0)],
            );
        }

        let mut index = if has_receiver { 1 } else { 0 };
        let slots = info.slots();
        for parameter in method.parameters() {
            let named = Symbol::Parameter(parameter.clone());
            if let Some(slot) = slots.iter().find(|slot| slot.captured == named) {
                let parameter_type = self.type_of(Some(&parameter.r#type()));
                self.builder.emit_void(
                    Op::FieldStore,
                    parameter_type,
                    Some(Symbol::Field(slot.field.clone())),
                    &[machine.clone(), BytecodeOperand::parameter(index)],
                );
            }

            index += 1;
        }

        let result = info.result();
        let run: Option<MethodSymbol> = if result.is_void() {
            Some(info.start())
        } else {
            let concrete = self.concrete(&result);
            self.instantiated(Some(&info.start()), None, &[concrete])
        };

        // A function written in place given to a delegate that returns nothing: its promise let go
        let return_type = method.return_type();
        if return_type.is_void() {
            self.builder.emit_call(Op::Call, BytecodeType::Pointer, run.map(Symbol::Method), &[machine]);
            self.builder.emit_return(BytecodeOperand::default());
            return start;
        }

        let promise_type = self.type_of(Some(&return_type));
        let promise = self.builder.emit_call(Op::Call, promise_type, run.map(Symbol::Method), &[machine]);
        self.builder.emit_return(promise);
        start
    }

    /// `step(run)`: the original body, cut at its awaits, going on from where it stopped.
    fn generate_async_step(
        &mut self,
        body: &BoundBlock,
        info: &AsyncInfo,
        step_symbol: &MethodSymbol,
        machine_type: BytecodeType,
    ) -> FunctionRef {
        self.locals.clear();
        self.parameter_slots.clear();
        self.captured_fields.clear();
        self.captured_self = info.self_field();
        self.break_targets.clear();
        self.continue_targets.clear();
        self.resume_blocks.clear();
        self.finallies.clear();
        self.caught.clear();
        self.iterator = None;
        self.async_ = Some(info.clone());

        // Every parameter and local lives in a field: the body reads them through the machine
        for slot in info.slots() {
            self.captured_fields.insert(slot.captured.clone(), slot.field.clone());
        }

        let step = self.module.add_function(Some(step_symbol.clone()), step_symbol.qualified_name());
        self.builder.begin(&step);
        let run_type = self.type_of(Some(&info.step().parameters()[0].r#type()));
        let (dispatch, entry, gone) = {
            let mut function = step.borrow_mut();
            function.return_type = BytecodeType::Void;
            function.parameter_types.push(machine_type);
            function.parameter_names.push("self".to_string());
            function.parameter_types.push(run_type);
            function.parameter_names.push("run".to_string());
            let dispatch = function.add_block("dispatch");
            let entry = function.add_block("start");
            let gone = function.add_block("gone");
            (dispatch, entry, gone)
        };

        self.builder.set_block(Some(entry.clone()));
        self.generate_block(Some(body));
        if self.builder.live() {
            self.builder.emit_return(BytecodeOperand::default());
        }

        // A state no await wrote: nothing to go on with
        self.builder.set_block(Some(gone.clone()));
        self.builder.emit_return(BytecodeOperand::default());

        self.builder.set_block(Some(dispatch.clone()));
        let state = self.builder.emit_symbol(
            Op::FieldLoad,
            BytecodeType::Int,
            Some(Symbol::Field(info.state_field())),
            &[BytecodeOperand::parameter(0)],
        );
        let mut jump = BytecodeInstruction { op: Op::Switch, r#type: BytecodeType::Int, ..Default::default() };
        jump.operands.push(state);
        jump.operands.push(BytecodeOperand::for_block(&gone));
        jump.case_values.push(0);
        jump.case_targets.push(entry);
        for (i, resume) in self.resume_blocks.iter().enumerate() {
            jump.case_values.push(i as i64 + 1);
            jump.case_targets.push(resume.clone());
        }

        dispatch.borrow_mut().instructions.push(jump);

        self.async_ = None;
        step
    }

    /// An `await`: record where to go on from, hand the promise to the run, and return. The block
    /// after is where the body goes on, and what the await gives is what the run says it went on with
    /// (a rejection is thrown from there, inside whatever `try` the await was in).
    pub(crate) fn generate_await(&mut self, awaited: &BoundAwait) -> BytecodeOperand {
        let promise = self.generate_expression(Some(&awaited.promise()));
        let Some(info) = self.async_.clone() else {
            return BytecodeOperand::default();
        };

        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let state = self.builder.const_int(self.resume_blocks.len() as i64 + 1, BytecodeType::Int);
        self.builder.emit_void(
            Op::FieldStore,
            BytecodeType::Int,
            Some(Symbol::Field(info.state_field())),
            &[BytecodeOperand::parameter(0), state],
        );
        self.builder.emit_call(
            Op::Call,
            BytecodeType::Void,
            Some(Symbol::Method(info.suspend())),
            &[BytecodeOperand::parameter(1), promise],
        );
        self.builder.emit_return(BytecodeOperand::default());

        let resume = self.builder.new_block("resume");
        self.resume_blocks.push(resume.clone());
        self.builder.set_block(Some(resume));

        let any = self.types.any();
        let any_type = self.type_of(Some(&any));
        let value = self.builder.emit_call(
            Op::Call,
            any_type,
            Some(Symbol::Method(info.resumed())),
            &[BytecodeOperand::parameter(1)],
        );
        if awaited.r#type().is_void() {
            BytecodeOperand::default()
        } else {
            value
        }
    }

    /// An async function's `return`: the caller's promise settles with the value (an
    /// `any`, null for none), and the body is done.
    pub(crate) fn generate_async_return(&mut self, statement: &BoundReturn) -> bool {
        let Some(info) = self.async_.clone() else {
            return false;
        };

        let value = match statement.value() {
            None => {
                let any = self.types.any();
                let any_type = self.type_of(Some(&any));
                self.builder.emit(Op::ConstNull, any_type, &[])
            }
            Some(value) => self.generate_expression(Some(&value)),
        };

        // Every finally the return leaves runs before the promise settles
        self.leave_through(0);
        self.builder.emit_call(
            Op::Call,
            BytecodeType::Void,
            Some(Symbol::Method(info.finish())),
            &[BytecodeOperand::parameter(1), value],
        );
        self.builder.emit_return(BytecodeOperand::default());
        true
    }
}
