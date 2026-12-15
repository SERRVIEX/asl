use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::{BytecodeInstruction, BytecodeOperand, FunctionRef};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::Op;
use super::optimise::Optimise;
use crate::semantics::bound_tree::{BoundBlock, BoundYieldReturn, IteratorInfo};
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{MethodSymbol, Symbol, TypeSymbol};

/// An iterator method: its factory, cursor and cleanup functions.
impl<'a> BytecodeGenerator<'a> {
    /// Generates the functions a method with a `yield` becomes.
    ///
    /// * `method`: The method that yielded.
    /// * `body`: Its bound body.
    /// * `info`: The state machine the binder built.
    pub(crate) fn generate_iterator_method(&mut self, method: &MethodSymbol, body: &BoundBlock, info: &IteratorInfo) {
        // The machine at the arguments in reach, where the iterator is generic (see MachineAt)
        let (machine, constructed): (TypeSymbol, Option<ASLType>) = self.machine_at(&info.machine());
        let machine_type = BytecodeType::new(BytecodeTypeKind::Ptr, Some(machine.clone()));

        let factory = self.generate_iterator_factory(method, info, &machine, machine_type.clone());
        Optimise::run(&mut factory.borrow_mut());
        let next_symbol = self.machine_method(&info.next(), constructed.as_ref());
        let next = self.generate_iterator_next(body, info, &next_symbol, machine_type.clone());
        Optimise::run(&mut next.borrow_mut());

        let close_symbol = self.machine_method(&info.close(), constructed.as_ref());
        let close = self.begin_machine_function(&close_symbol, machine_type.clone());
        close.borrow_mut().return_type = BytecodeType::Void;
        let yes = self.builder.const_int(1, BytecodeType::Bool);
        self.builder.emit_void(
            Op::FieldStore,
            BytecodeType::Bool,
            Some(Symbol::Field(info.closing_field())),
            &[BytecodeOperand::parameter(0), yes],
        );
        let next_method = self.machine_method(&info.next(), constructed.as_ref());
        self.builder.emit_call(Op::Call, BytecodeType::Bool, Some(Symbol::Method(next_method)), &[BytecodeOperand::parameter(0)]);
        self.builder.emit_return(BytecodeOperand::default());
        Optimise::run(&mut close.borrow_mut());

        // Current hands back the field the last yield wrote.
        let current_symbol = self.machine_method(&info.current(), constructed.as_ref());
        let current = self.begin_machine_function(&current_symbol, machine_type.clone());
        let element_type = self.type_of(Some(&info.element_type()));
        current.borrow_mut().return_type = element_type.clone();
        let read = self.builder.emit_symbol(
            Op::FieldLoad,
            element_type,
            Some(Symbol::Field(info.current_field())),
            &[BytecodeOperand::parameter(0)],
        );
        self.builder.emit_return(read);
        Optimise::run(&mut current.borrow_mut());

        // GetIterator returns the machine itself: one object is both the sequence and the cursor over
        // it, so iterating what an iterator returned allocates nothing more.
        let get_iterator_symbol = self.machine_method(&info.get_iterator(), constructed.as_ref());
        let get_iterator = self.begin_machine_function(&get_iterator_symbol, machine_type.clone());
        get_iterator.borrow_mut().return_type = machine_type;
        self.builder.emit_return(BytecodeOperand::parameter(0));
        Optimise::run(&mut get_iterator.borrow_mut());
    }

    // C#'s `Begin(MethodSymbol, BytecodeType)`: a function of a machine, taking the machine
    pub(crate) fn begin_machine_function(&mut self, method: &MethodSymbol, machine_type: BytecodeType) -> FunctionRef {
        self.iterator = None;
        self.async_ = None;
        let function = self.module.add_function(Some(method.clone()), method.qualified_name());
        self.builder.begin(&function);
        {
            let mut function = function.borrow_mut();
            function.parameter_types.push(machine_type);
            function.parameter_names.push("self".to_string());
        }

        let entry = function.borrow_mut().add_block("bb0");
        self.builder.set_block(Some(entry));
        function
    }

    /// The method the caller sees, whose body no longer runs anything the source wrote.
    ///
    /// It makes the machine, copies the arguments in, and hands it back. Everything else moved to
    /// `Next`.
    fn generate_iterator_factory(
        &mut self,
        method: &MethodSymbol,
        info: &IteratorInfo,
        machine_symbol: &TypeSymbol,
        machine_type: BytecodeType,
    ) -> FunctionRef {
        self.locals.clear();
        self.parameter_slots.clear();
        self.captured_fields.clear();
        self.captured_self = None;
        self.iterator = None;

        let factory = self.module.add_function(Some(method.clone()), method.qualified_name());
        self.builder.begin(&factory);
        factory.borrow_mut().return_type = self.type_of(Some(&method.return_type()));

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
            let mut factory = factory.borrow_mut();
            factory.parameter_types.push(self_type.clone());
            factory.parameter_names.push("self".to_string());
        }

        for parameter in method.parameters() {
            let parameter_type = self.type_of(Some(&parameter.r#type()));
            let mut factory = factory.borrow_mut();
            factory.parameter_types.push(parameter_type);
            factory.parameter_names.push(parameter.name().to_string());
        }

        let entry = factory.borrow_mut().add_block("bb0");
        self.builder.set_block(Some(entry));
        let machine =
            self.builder.emit_symbol(Op::New, machine_type, Some(Symbol::Type(machine_symbol.clone())), &[]);

        if let (Some(self_field), Some(self_type)) = (info.self_field(), &self_type) {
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

        self.builder.emit_return(machine);
        factory
    }

    /// `Next`: the original body, chopped at its yields.
    ///
    /// The dispatch block is the entry, so it is created first and filled in last — which resume
    /// points exist is not known until the body has been walked.
    fn generate_iterator_next(
        &mut self,
        body: &BoundBlock,
        info: &IteratorInfo,
        next_symbol: &MethodSymbol,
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
        self.iterator = Some(info.clone());

        // Every parameter and local of the original method now lives in a field, so the body reads
        // and writes them through the receiver without knowing anything changed.
        for slot in info.slots() {
            self.captured_fields.insert(slot.captured.clone(), slot.field.clone());
        }

        let next = self.module.add_function(Some(next_symbol.clone()), next_symbol.qualified_name());
        self.builder.begin(&next);
        let (dispatch, entry, done) = {
            let mut function = next.borrow_mut();
            function.return_type = BytecodeType::Bool;
            function.parameter_types.push(machine_type);
            function.parameter_names.push("self".to_string());
            let dispatch = function.add_block("dispatch");
            let entry = function.add_block("start");
            let done = function.add_block("done");
            (dispatch, entry, done)
        };
        self.iterator_done = Some(done.clone());

        self.builder.set_block(Some(entry.clone()));
        let start = next.borrow_mut().add_block("body");
        let closing = self.is_closing(info);
        self.builder.emit_branch_if(closing, &done, &start);
        self.builder.set_block(Some(start));
        self.mark_iterator_done(info);
        self.generate_block(Some(body));

        // Falling off the end of the body is the end of the sequence.
        self.builder.emit_branch(&done);

        // Finished, and marked so: a later call returns false again rather than starting over.
        self.builder.set_block(Some(done.clone()));
        self.mark_iterator_done(info);
        let no = self.builder.const_int(0, BytecodeType::Bool);
        self.builder.emit_return(no);

        self.builder.set_block(Some(dispatch.clone()));
        let state = self.builder.emit_symbol(
            Op::FieldLoad,
            BytecodeType::Int,
            Some(Symbol::Field(info.state_field())),
            &[BytecodeOperand::parameter(0)],
        );

        let mut jump = BytecodeInstruction { op: Op::Switch, r#type: BytecodeType::Int, ..Default::default() };
        jump.operands.push(state);
        jump.operands.push(BytecodeOperand::for_block(&done));
        jump.case_values.push(0);
        jump.case_targets.push(entry);

        for (i, resume) in self.resume_blocks.iter().enumerate() {
            jump.case_values.push(i as i64 + 1);
            jump.case_targets.push(resume.clone());
        }

        dispatch.borrow_mut().instructions.push(jump);

        self.iterator = None;
        self.iterator_done = None;
        next
    }

    /// A `yield return`: write the element, record where to come back to, and return.
    ///
    /// The block after this is a resume point, and the dispatch switch at the top branches to it —
    /// which is the whole of what a state machine is.
    pub(crate) fn generate_yield_return(&mut self, statement: &BoundYieldReturn) {
        let Some(info) = self.iterator.clone() else {
            return;
        };

        let value = self.generate_expression(Some(&statement.value()));

        let element_type = self.type_of(Some(&info.element_type()));
        self.builder.emit_void(
            Op::FieldStore,
            element_type,
            Some(Symbol::Field(info.current_field())),
            &[BytecodeOperand::parameter(0), value],
        );

        let state = self.builder.const_int(self.resume_blocks.len() as i64 + 1, BytecodeType::Int);
        self.builder.emit_void(
            Op::FieldStore,
            BytecodeType::Int,
            Some(Symbol::Field(info.state_field())),
            &[BytecodeOperand::parameter(0), state],
        );

        let yes = self.builder.const_int(1, BytecodeType::Bool);
        self.builder.emit_return(yes);

        let resume = self.builder.new_block("resume");
        self.resume_blocks.push(resume.clone());
        self.builder.set_block(Some(resume));
        self.mark_iterator_done(&info);
        let continuation = self.builder.new_block("yield.continue");
        let closing = self.builder.new_block("yield.close");
        let is_closing = self.is_closing(&info);
        self.builder.emit_branch_if(is_closing, &closing, &continuation);
        self.builder.set_block(Some(closing));
        let no = self.builder.const_int(0, BytecodeType::Bool);
        self.builder.emit_void(
            Op::FieldStore,
            BytecodeType::Bool,
            Some(Symbol::Field(info.closing_field())),
            &[BytecodeOperand::parameter(0), no],
        );
        self.leave_through(0);
        let done = self.iterator_done.clone().expect("inside an iterator's Next");
        self.builder.emit_branch(&done);
        self.builder.set_block(Some(continuation));
    }

    fn is_closing(&mut self, info: &IteratorInfo) -> BytecodeOperand {
        self.builder.emit_symbol(
            Op::FieldLoad,
            BytecodeType::Bool,
            Some(Symbol::Field(info.closing_field())),
            &[BytecodeOperand::parameter(0)],
        )
    }

    fn mark_iterator_done(&mut self, info: &IteratorInfo) {
        let finished = self.builder.const_int(-1, BytecodeType::Int);
        self.builder.emit_void(
            Op::FieldStore,
            BytecodeType::Int,
            Some(Symbol::Field(info.state_field())),
            &[BytecodeOperand::parameter(0), finished],
        );
    }

    /// A local of an iterator is already a field: it has to survive the return a yield performs.
    pub(crate) fn store_hoisted(&mut self, symbol: &Symbol, r#type: BytecodeType, value: BytecodeOperand) -> bool {
        let Some(field) = self.captured_fields.get(symbol).cloned() else {
            return false;
        };

        self.builder.emit_void(Op::FieldStore, r#type, Some(Symbol::Field(field)), &[BytecodeOperand::parameter(0), value]);
        true
    }
}
