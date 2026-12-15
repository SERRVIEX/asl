use super::bytecode_builder::BytecodeBuilder;
use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_generator_finally::{FinallyAction, FinallyFrame};
use super::bytecode_instruction::BytecodeOperand;
use super::bytecode_type::BytecodeType;
use super::op::Op;
use super::place::Place;
use crate::semantics::bound_tree::BoundForeach;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{LocalSymbol, MethodSymbol, Symbol};

/// Lowering `foreach`, which the bytecode has no notion of.
impl<'a> BytecodeGenerator<'a> {
    /// A type with `GetIterator()` iterates by calling it; an array does not.
    ///
    /// An array iterates by index, because a bounds check and an increment are cheaper than two calls
    /// per element — and this is the loop that game code spends its time in.
    pub(crate) fn generate_foreach(&mut self, statement: &BoundForeach) {
        let collection = self.generate_expression(Some(&statement.collection()));

        if statement.get_iterator().is_some() {
            self.generate_foreach_over_iterator(statement, collection);
            return;
        }

        if statement.collection().r#type().as_array().is_some() {
            self.generate_foreach_over_array(statement, collection);
        }
    }

    fn generate_foreach_over_iterator(&mut self, statement: &BoundForeach, collection: BytecodeOperand) {
        let statement_iterator_type = statement.iterator_type();
        let iterator_type = self.type_of(statement_iterator_type.as_ref());

        // Instantiated, like any other call. Going through the generic runs a body in which the
        // element type is still a parameter, and the cursor it builds holds the wrong shape.
        let collection_type = self.concrete(&statement.collection().r#type());
        let get_iterator: Option<MethodSymbol> =
            self.instantiated(statement.get_iterator().as_ref(), Some(&collection_type), &[]);
        let iterating_type = self.concrete(statement_iterator_type.as_ref().expect("an iterator type"));
        let next: Option<MethodSymbol> = self.instantiated(statement.next().as_ref(), Some(&iterating_type), &[]);
        let current: Option<MethodSymbol> = self.instantiated(statement.current().as_ref(), Some(&iterating_type), &[]);

        let iterator = self.builder.emit_call(
            BytecodeBuilder::dispatch_op_for(get_iterator.as_ref()),
            iterator_type.clone(),
            get_iterator.map(Symbol::Method),
            &[collection],
        );

        // In an async function the iterator is a field of the machine: an await in the body returns
        let kept: Option<LocalSymbol> = self.kept(statement.kept_cursor().as_ref());
        let mut iterator_slot = BytecodeOperand::default();
        if kept.is_none()
            || !self.store_hoisted(&Symbol::Local(kept.clone().expect("checked")), iterator_type.clone(), iterator.clone())
        {
            iterator_slot = self.builder.emit_alloca(iterator_type.clone());
            self.builder.emit_void(Op::Store, iterator_type.clone(), None, &[iterator, iterator_slot.clone()]);
        }

        let condition_block = self.builder.new_block("each.cond");
        let body_block = self.builder.new_block("each.body");
        let end_block = self.builder.new_block("each.end");
        let breaking = self.builder.new_block("each.break");

        let outer_unwind = self.builder.current_unwind();
        let landing = self.builder.new_block("each.unwind");

        self.builder.emit_branch(&condition_block);

        self.builder.set_block(Some(condition_block.clone()));
        let cursor = self.read_iterator(kept.as_ref(), &iterator_type, &iterator_slot);
        let advanced = self.builder.emit_call(
            BytecodeBuilder::dispatch_op_for(next.as_ref()),
            BytecodeType::Bool,
            next.map(Symbol::Method),
            &[cursor],
        );
        self.builder.emit_branch_if(advanced, &body_block, &end_block);

        self.builder.set_block(Some(body_block));
        // The element as this iterator gives it: an interface's `Current` is not instantiated (the
        // receiver decides which body runs), so its `T` is read through the iterator's own arguments.
        // Left as `T`, an Iterator<int>'s int would be taken for a reference.
        let mut element_type: Option<ASLType> = statement.current().map(|c| c.return_type());
        if let Some(declared) = &element_type {
            if let Some(iterating) = iterating_type.as_aggregate().filter(|a| !a.type_arguments().is_empty()) {
                element_type = Some(self.types.substitute(declared, iterating.type_arguments()));
            }
        }

        let reading = self.read_iterator(kept.as_ref(), &iterator_type, &iterator_slot);
        let element_bytecode_type = self.type_of(element_type.as_ref());
        let element = self.builder.emit_call(
            BytecodeBuilder::dispatch_op_for(current.as_ref()),
            element_bytecode_type,
            current.map(Symbol::Method),
            &[reading],
        );

        let close = FinallyAction::CloseIterator {
            kept: kept.clone(),
            iterator_type: iterator_type.clone(),
            iterator_slot: iterator_slot.clone(),
        };
        self.finallies.push(FinallyFrame::new(
            close,
            self.break_targets.len(),
            self.continue_targets.len(),
            self.builder.unwind_depth(),
        ));
        self.builder.push_unwind(&landing);
        self.bind_loop_variables(statement, element);
        self.generate_loop_body(&statement.body(), &breaking, &condition_block);
        self.builder.emit_branch(&condition_block);
        self.builder.pop_unwind();
        self.finallies.pop();

        self.builder.set_block(Some(breaking));
        self.close_iterator(kept.as_ref(), &iterator_type, &iterator_slot);
        self.builder.emit_branch(&end_block);

        self.builder.set_block(Some(landing));
        let exception = self.builder.emit(Op::LandingPad, BytecodeType::Pointer, &[]);
        // IteratorClose preserves a body's throw even if the iterator's return also throws.
        let close_failed = self.builder.new_block("each.close.failed");
        let rethrow = self.builder.new_block("each.rethrow");
        self.builder.push_unwind(&close_failed);
        self.close_iterator(kept.as_ref(), &iterator_type, &iterator_slot);
        self.builder.pop_unwind();
        self.builder.emit_branch(&rethrow);
        self.builder.set_block(Some(close_failed));
        self.builder.emit(Op::LandingPad, BytecodeType::Pointer, &[]);
        self.builder.emit_branch(&rethrow);
        self.builder.set_block(Some(rethrow));
        self.emit_unwind_onward(exception, outer_unwind.as_ref());
        self.builder.set_block(Some(end_block));
    }

    // The iterator a `foreach` is on: the field it is kept in, or a load of its slot
    fn read_iterator(
        &mut self,
        kept: Option<&LocalSymbol>,
        iterator_type: &BytecodeType,
        iterator_slot: &BytecodeOperand,
    ) -> BytecodeOperand {
        match kept {
            Some(kept) => self.hoisted_field(&Symbol::Local(kept.clone()), iterator_type.clone(), false),
            None => self.builder.emit(Op::Load, iterator_type.clone(), std::slice::from_ref(iterator_slot)),
        }
    }

    // GenerateForeachOverIterator's local `Close`: returns from the iterator, running its cleanup
    pub(crate) fn close_iterator(
        &mut self,
        kept: Option<&LocalSymbol>,
        iterator_type: &BytecodeType,
        iterator_slot: &BytecodeOperand,
    ) {
        let value = self.read_iterator(kept, iterator_type, iterator_slot);
        self.builder.emit_void(Op::IteratorClose, BytecodeType::Void, None, &[value]);
    }

    fn generate_foreach_over_array(&mut self, statement: &BoundForeach, collection: BytecodeOperand) {
        let index_type = BytecodeType::Int;
        let collection_type = statement.collection().r#type();
        let array_type = self.type_of(Some(&collection_type));

        // In an async function the array and the index are fields of the machine: an await in the
        // body returns, and a frame's registers do not come back
        let kept_array: Option<LocalSymbol> = self.kept(statement.kept_collection().as_ref());
        let kept_index: Option<LocalSymbol> = self.kept(statement.kept_cursor().as_ref());
        let kept = kept_array.is_some() && kept_index.is_some();
        let mut index = BytecodeOperand::default();
        if kept {
            self.store_hoisted(&Symbol::Local(kept_array.clone().expect("kept")), array_type.clone(), collection.clone());
            let zero = self.builder.const_int(0, index_type.clone());
            self.store_hoisted(&Symbol::Local(kept_index.clone().expect("kept")), index_type.clone(), zero);
        } else {
            index = self.builder.emit_alloca(index_type.clone());
            let zero = self.builder.const_int(0, index_type.clone());
            self.builder.emit_void(Op::Store, index_type.clone(), None, &[zero, index.clone()]);
        }

        let condition_block = self.builder.new_block("each.cond");
        let body_block = self.builder.new_block("each.body");
        let step_block = self.builder.new_block("each.step");
        let end_block = self.builder.new_block("each.end");

        self.builder.emit_branch(&condition_block);

        self.builder.set_block(Some(condition_block.clone()));
        let current = self.array_index(kept, kept_index.as_ref(), &index_type, &index);
        let array = self.array_of(kept, kept_array.as_ref(), &array_type, &collection);
        let length = self.builder.emit(Op::ArrayLen, index_type.clone(), &[array]);
        let test = self.builder.emit(Op::CmpLt, index_type.clone(), &[current, length]);
        self.builder.emit_branch_if(test, &body_block, &end_block);

        self.builder.set_block(Some(body_block));
        let element_type = self.type_of(collection_type.as_array().map(|a| a.element()).as_ref());
        let position = self.array_index(kept, kept_index.as_ref(), &index_type, &index);
        let array = self.array_of(kept, kept_array.as_ref(), &array_type, &collection);
        let element = self.builder.emit(Op::ArrayLoad, element_type, &[array, position]);

        self.bind_loop_variables(statement, element);
        self.generate_loop_body(&statement.body(), &end_block, &step_block);
        self.builder.emit_branch(&step_block);

        self.builder.set_block(Some(step_block));
        let previous = self.array_index(kept, kept_index.as_ref(), &index_type, &index);
        let one = self.builder.const_int(1, index_type.clone());
        let next = self.builder.emit(Op::Add, index_type.clone(), &[previous, one]);
        if kept {
            self.store_hoisted(&Symbol::Local(kept_index.clone().expect("kept")), index_type.clone(), next);
        } else {
            self.builder.emit_void(Op::Store, index_type.clone(), None, &[next, index.clone()]);
        }
        self.builder.emit_branch(&condition_block);

        self.builder.set_block(Some(end_block));
    }

    // GenerateForeachOverArray's local `Index`
    fn array_index(
        &mut self,
        kept: bool,
        kept_index: Option<&LocalSymbol>,
        index_type: &BytecodeType,
        index: &BytecodeOperand,
    ) -> BytecodeOperand {
        if kept {
            self.hoisted_field(&Symbol::Local(kept_index.cloned().expect("kept")), index_type.clone(), false)
        } else {
            self.builder.emit(Op::Load, index_type.clone(), std::slice::from_ref(index))
        }
    }

    // GenerateForeachOverArray's local `Array`
    fn array_of(
        &mut self,
        kept: bool,
        kept_array: Option<&LocalSymbol>,
        array_type: &BytecodeType,
        collection: &BytecodeOperand,
    ) -> BytecodeOperand {
        if kept {
            self.hoisted_field(&Symbol::Local(kept_array.cloned().expect("kept")), array_type.clone(), false)
        } else {
            collection.clone()
        }
    }

    // A kept local that really is a field here (it is, in the async function it was made for)
    fn kept(&self, local: Option<&LocalSymbol>) -> Option<LocalSymbol> {
        local.filter(|l| self.captured_fields.contains_key(&Symbol::Local((*l).clone()))).cloned()
    }

    /// Writes one element into the loop's variables.
    ///
    /// A destructuring loop reads the element's fields into several; an ordinary one writes it whole.
    /// The field reads go through a [`Place`], so a field declared in terms of a type
    /// parameter is read exactly the way an ordinary member access reads it — rather than a second
    /// spelling of it that forgot something.
    fn bind_loop_variables(&mut self, statement: &BoundForeach, element: BytecodeOperand) {
        let destructured = statement.destructured_fields();
        let locals = statement.locals();
        if !destructured.is_empty() {
            for i in 0..locals.len() {
                let Some(Some(field)) = destructured.get(i) else {
                    continue;
                };

                let declared = locals[i].r#type();
                let value = self.builder.load_from(&Place::of_field(element.clone(), field.clone()), Some(&declared));
                let local_type = self.type_of(Some(&declared));
                self.store_loop_local(&locals[i], local_type, value);
            }

            return;
        }

        if let Some(first) = locals.first() {
            let local_type = self.type_of(Some(&first.r#type()));
            self.store_loop_local(first, local_type, element);
        }
    }

    /// The loop variable: already a field inside an iterator, a fresh slot otherwise.
    fn store_loop_local(&mut self, local: &LocalSymbol, r#type: BytecodeType, value: BytecodeOperand) {
        if self.store_hoisted(&Symbol::Local(local.clone()), r#type.clone(), value.clone()) {
            return;
        }

        let slot = self.builder.emit_alloca(r#type.clone());
        self.locals.insert(local.clone(), slot.clone());
        self.builder.emit_void(Op::Store, r#type, None, &[value, slot]);
    }
}
