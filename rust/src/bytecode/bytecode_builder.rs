use std::cell::RefMut;
use std::rc::Rc;

use super::bytecode_instruction::{BlockRef, BytecodeInstruction, BytecodeOperand, FunctionRef};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::layout::Layout;
use super::op::Op;
use super::place::{Place, PlaceKind};
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol};
use crate::source::Span;
use crate::syntax::node::Modifier;

/// What a type parameter turns into (`Func<ASLType, ASLType>` in the C#).
pub type Substitution = Rc<dyn Fn(&ASLType) -> ASLType>;

/// Emission: everything that appends to a function, and nothing that knows what a language
/// construct is.
///
/// Split from the generator because more than one thing needs the same primitives — appending
/// instructions, opening blocks, deciding between a call and an invoke — and none of that has
/// anything to do with what is being translated. Keeping it in one place is also what stops two
/// emitters from disagreeing about the entry-block rule for slots, or about which calls carry an
/// unwind edge.
#[derive(Default)]
pub struct BytecodeBuilder {
    unwind_targets: Vec<BlockRef>,

    substitute: Option<Substitution>,
    function: Option<FunctionRef>,
    block: Option<BlockRef>,
    block_counter: i32,
    slot_count: i32,
    span: Span,
}

impl BytecodeBuilder {
    /// The function being emitted into.
    pub fn function(&self) -> Option<&FunctionRef> {
        self.function.as_ref()
    }

    /// Sets the function being emitted into.
    pub fn set_function(&mut self, value: Option<FunctionRef>) {
        self.function = value;
    }

    /// The block being appended to.
    pub fn block(&self) -> Option<&BlockRef> {
        self.block.as_ref()
    }

    /// Sets the block being appended to.
    pub fn set_block(&mut self, value: Option<BlockRef>) {
        self.block = value;
    }

    /// How many blocks this run has named, as a uniquifier for generated names.
    pub fn block_count(&self) -> i32 {
        self.block_counter
    }

    /// How many frame slots the function needs.
    pub fn slot_count(&self) -> i32 {
        self.slot_count
    }

    /// Which slot the last [`emit_alloca`](Self::emit_alloca) created.
    ///
    /// Slots are numbered in the order the allocations run, and they all run in the entry block, so
    /// this is the index the frame will use.
    pub fn last_slot(&self) -> i32 {
        self.slot_count - 1
    }

    /// Whether anything more may be appended.
    ///
    /// A block that is already terminated swallows what follows: code after a `return` is
    /// unreachable, and appending to it produces an instruction the verifier is right to reject.
    pub fn live(&self) -> bool {
        self.block.as_ref().is_some_and(|block| !block.borrow().is_terminated())
    }

    /// Whether emission is inside a `try`.
    pub fn inside_try(&self) -> bool {
        !self.unwind_targets.is_empty()
    }

    /// The innermost enclosing handler, or `None`.
    pub fn current_unwind(&self) -> Option<BlockRef> {
        self.unwind_targets.last().cloned()
    }

    /// The source every instruction emitted from here on is attributed to.
    ///
    /// Set as the generator descends the bound tree, so a fault at run time can name the expression
    /// that raised it. Restored by the caller, which is what makes the innermost setter win.
    pub fn current_span(&self) -> Span {
        self.span
    }

    /// How many handlers are pushed.
    pub fn unwind_depth(&self) -> i32 {
        self.unwind_targets.len() as i32
    }

    /// Creates a builder with nothing to emit into yet.
    pub fn new() -> BytecodeBuilder {
        BytecodeBuilder::default()
    }

    /// How a language type becomes concrete: what a type parameter turns into, or `None` for
    /// identity.
    ///
    /// Inside a body generated for one instantiation, a `T` is an int or a string, and every
    /// load, store and copy has to be typed as what it really is. The generator knows the
    /// substitution; this is how the builder asks about it.
    pub fn use_substitution(&mut self, substitution: Option<Substitution>) {
        self.substitute = substitution;
    }

    /// The bytecode type of a language type, substitution applied.
    pub fn type_of(&self, r#type: Option<&ASLType>) -> BytecodeType {
        let concrete = self.concrete(r#type);
        BytecodeType::of(concrete.as_ref())
    }

    // A language type with the substitution applied, when there is one
    fn concrete(&self, r#type: Option<&ASLType>) -> Option<ASLType> {
        match (r#type, &self.substitute) {
            (Some(r#type), Some(substitute)) => Some(substitute(r#type)),
            (r#type, _) => r#type.cloned(),
        }
    }

    /// Starts on a function.
    ///
    /// Block numbering restarts, so names are per function and readable. The caller opens the first
    /// block, because only it knows whether the function already has one.
    pub fn begin(&mut self, function: &FunctionRef) {
        self.function = Some(function.clone());
        self.block = None;
        self.block_counter = 0;
        self.slot_count = 0;
        self.unwind_targets.clear();
    }

    /// Sets the span new instructions are attributed to; the span that was in force, to restore.
    pub fn set_span(&mut self, span: Span) -> Span {
        let previous = self.span;
        if span.length() != 0 || span.start != 0 {
            self.span = span;
        }

        previous
    }

    /// Opens a new block, called `prefix` before the number.
    pub fn new_block(&mut self, prefix: &str) -> BlockRef {
        let name = format!("{}{}", prefix, self.block_counter);
        self.block_counter += 1;
        self.function.as_ref().expect("a function to add the block to").borrow_mut().add_block(name)
    }

    /// Pushes a handler that instructions from here on unwind to: where an exception arrives.
    pub fn push_unwind(&mut self, landing: &BlockRef) {
        self.unwind_targets.push(landing.clone());
    }

    /// Pops the innermost handler.
    pub fn pop_unwind(&mut self) {
        self.unwind_targets.pop();
    }

    /// Takes off every handler past this depth, for code that runs outside them (a finally on its way
    /// out of the try it belongs to); [`restore_unwind`](Self::restore_unwind) puts them back.
    pub fn cut_unwind(&mut self, depth: i32) -> Vec<BlockRef> {
        self.unwind_targets.split_off(depth as usize)
    }

    /// Puts back what [`cut_unwind`](Self::cut_unwind) took off.
    pub fn restore_unwind(&mut self, cut: Vec<BlockRef>) {
        self.unwind_targets.extend(cut);
    }

    /// Takes the next register number of the function being emitted into.
    pub fn next_register(&self) -> i32 {
        self.function.as_ref().expect("a function to number registers in").borrow_mut().next_register()
    }

    /// Appends an instruction to the block being appended to, whatever it is.
    pub fn append(&self, instruction: BytecodeInstruction) {
        self.block.as_ref().expect("a block to append to").borrow_mut().instructions.push(instruction);
    }

    /// The last instruction of the block being appended to, to set something on it.
    pub fn last_instruction(&self) -> Option<RefMut<'_, BytecodeInstruction>> {
        let block = self.block.as_ref()?.borrow_mut();
        RefMut::filter_map(block, |block| block.instructions.last_mut()).ok()
    }

    /// Appends an instruction that produces a value: which operation, what it produces and its
    /// operands; the register it defined.
    pub fn emit(&self, op: Op, r#type: BytecodeType, operands: &[BytecodeOperand]) -> BytecodeOperand {
        self.emit_symbol(op, r#type, None, operands)
    }

    /// Appends an instruction that produces a value and names a symbol (the field, method or type);
    /// the register it defined.
    pub fn emit_symbol(
        &self,
        op: Op,
        r#type: BytecodeType,
        symbol: Option<Symbol>,
        operands: &[BytecodeOperand],
    ) -> BytecodeOperand {
        if !self.live() {
            return BytecodeOperand::default();
        }

        let instruction = BytecodeInstruction {
            op,
            r#type,
            symbol,
            span: self.span,
            unwind: self.current_unwind(),
            result: self.next_register(),
            operands: operands.to_vec(),
            ..Default::default()
        };

        let result = instruction.result;
        self.append(instruction);
        BytecodeOperand::register(result)
    }

    /// Appends an instruction that produces nothing: the type it operates on and the field, method
    /// or type it names; the instruction, so a caller can set a constant on it.
    pub fn emit_void(
        &self,
        op: Op,
        r#type: BytecodeType,
        symbol: Option<Symbol>,
        operands: &[BytecodeOperand],
    ) -> Option<RefMut<'_, BytecodeInstruction>> {
        if !self.live() {
            return None;
        }

        let instruction = BytecodeInstruction {
            op,
            r#type,
            symbol,
            span: self.span,
            unwind: self.current_unwind(),
            operands: operands.to_vec(),
            ..Default::default()
        };

        self.append(instruction);
        self.last_instruction()
    }

    /// Reserves a frame slot, always in the entry block: the register naming its address.
    ///
    /// A reservation inside a loop body would take a fresh slot every iteration — the frame would
    /// grow without bound, and every slot would keep whatever it last held alive. This is a
    /// correctness rule here rather than a style one, because the collector traces frame slots.
    ///
    /// At the **front** of the entry block, ahead of every instruction that is not itself a
    /// reservation. Locals are met as the body is walked, so one appended wherever the generator had
    /// got to could sit behind ordinary code; if anything in front of it throws, the block is left
    /// part way, that reservation never runs, and its slot is out of range for the rest of the
    /// function — reads give nothing, writes go nowhere. A reservation takes no operands, so the
    /// front is always safe.
    pub fn emit_alloca(&mut self, r#type: BytecodeType) -> BytecodeOperand {
        let Some(function) = self.function.clone() else {
            return BytecodeOperand::default();
        };

        let Some(entry) = function.borrow().blocks.first().cloned() else {
            return BytecodeOperand::default();
        };

        // A struct local occupies as many slots as its bytes need, and its address is the address of
        // the first. Consecutive, so the storage is contiguous the way the layout assumes — the frame
        // is sized once and never moves, so an address into it is stable for as long as the local is.
        let slots = Self::slots_for(&r#type);
        self.slot_count += slots;

        let instruction = BytecodeInstruction {
            op: Op::Alloca,
            r#type,
            span: self.span,

            // How many slots it needs, worked out HERE. A struct's slot count comes from its layout,
            // and asking for that layout is a walk of the type — which a function called two million
            // times would do two million times, for an answer fixed when it was compiled.
            int_constant: slots as i64,
            result: function.borrow_mut().next_register(),
            ..Default::default()
        };

        let result = instruction.result;
        let mut entry = entry.borrow_mut();
        let at = entry.instructions.iter().take_while(|i| i.op == Op::Alloca).count();
        entry.instructions.insert(at, instruction);
        BytecodeOperand::register(result)
    }

    /// How many eight-byte slots a value of this type occupies.
    pub fn slots_for(r#type: &BytecodeType) -> i32 {
        let Some(aggregate) = r#type.aggregate.as_ref().filter(|_| r#type.kind == BytecodeTypeKind::Struct) else {
            return 1;
        };

        let bytes = Layout::of(aggregate).size;
        if bytes == 0 {
            1
        } else {
            (bytes + 7) / 8
        }
    }

    /// Appends an unconditional branch to `target`.
    pub fn emit_branch(&self, target: &BlockRef) {
        if !self.live() {
            return;
        }

        self.append(BytecodeInstruction {
            op: Op::Br,
            span: self.span,
            operands: vec![BytecodeOperand::for_block(target)],
            ..Default::default()
        });
    }

    /// Appends a conditional branch: what decides, where to go when it holds, and where when it
    /// does not.
    pub fn emit_branch_if(&self, condition: BytecodeOperand, when_true: &BlockRef, when_false: &BlockRef) {
        if !self.live() {
            return;
        }

        self.append(BytecodeInstruction {
            op: Op::BrIf,
            span: self.span,
            operands: vec![condition, BytecodeOperand::for_block(when_true), BytecodeOperand::for_block(when_false)],
            ..Default::default()
        });
    }

    /// Appends a return of `value`, or of nothing.
    pub fn emit_return(&self, value: BytecodeOperand) {
        if !self.live() {
            return;
        }

        let mut instruction = BytecodeInstruction { op: Op::Ret, span: self.span, ..Default::default() };
        if !value.is_none() {
            instruction.operands.push(value);
        }

        self.append(instruction);
    }

    /// Appends an integer or floating-point constant; the register holding it.
    pub fn const_int(&self, value: i64, r#type: BytecodeType) -> BytecodeOperand {
        if !self.live() {
            return BytecodeOperand::default();
        }

        let instruction = BytecodeInstruction {
            op: if r#type.is_float() { Op::ConstFloat } else { Op::ConstInt },
            r#type,
            span: self.span,
            int_constant: value,
            float_constant: value as f64,
            result: self.next_register(),
            ..Default::default()
        };

        let result = instruction.result;
        self.append(instruction);
        BytecodeOperand::register(result)
    }

    /// Appends a call, as an invoke when there is somewhere to unwind to: which dispatch, what it
    /// returns, which method, and the receiver then the arguments; the register holding the result,
    /// or nothing.
    ///
    /// Outside a `try` a call is a call. Inside one it is an invoke, and the two edges it carries
    /// are what make the handler reachable in the graph — which is the point of doing this rather
    /// than keeping a table of protected byte ranges on the side. Keeping the decision in one place
    /// is what stops half the call sites from forgetting the edge.
    pub fn emit_call(
        &mut self,
        op: Op,
        r#type: BytecodeType,
        method: Option<Symbol>,
        operands: &[BytecodeOperand],
    ) -> BytecodeOperand {
        if !self.live() {
            return BytecodeOperand::default();
        }

        let Some(landing) = self.unwind_targets.last().cloned() else {
            if r#type.is_void() {
                self.emit_void(op, r#type, method, operands);
                return BytecodeOperand::default();
            }

            return self.emit_symbol(op, r#type, method, operands);
        };

        let continue_block = self.new_block("cont");
        let mut instruction = BytecodeInstruction {
            op: Op::Invoke,
            r#type: r#type.clone(),
            symbol: method,
            span: self.span,
            dispatches: matches!(op, Op::CallVirt | Op::CallIface),
            operands: operands.to_vec(),
            ..Default::default()
        };

        instruction.operands.push(BytecodeOperand::for_block(&continue_block));
        instruction.operands.push(BytecodeOperand::for_block(&landing));

        if !r#type.is_void() {
            instruction.result = self.next_register();
        }

        let result = instruction.result;
        self.append(instruction);
        self.block = Some(continue_block);

        if r#type.is_void() {
            BytecodeOperand::default()
        } else {
            BytecodeOperand::register(result)
        }
    }

    /// Which call opcode a method needs.
    ///
    /// An `override` IS virtual. Asking only about `virtual` calls every override in the
    /// language directly, on the static type of the receiver — three classes deep, a variable typed
    /// as the middle one holding the derived one runs the middle one's method. That is not an
    /// optimisation being too eager; it is polymorphism not happening.
    ///
    /// The one exception is a `final` type: nothing can derive from it, so a receiver of that
    /// static type is exactly that type and the target is already known. That is the only
    /// devirtualisation sound without knowing the whole program — and a whole-program assumption is
    /// one a language with loadable libraries does not get to make.
    pub fn dispatch_op_for(method: Option<&MethodSymbol>) -> Op {
        let Some(method) = method else {
            return Op::Call;
        };

        let owner = method.container().and_then(|c| c.as_type().cloned());

        // An interface member carries no `virtual` modifier because there is nothing else it could be.
        if owner.as_ref().is_some_and(|o| o.aggregate_kind() == AggregateKind::Interface) {
            return Op::CallIface;
        }

        let replaceable = Modifier::Virtual | Modifier::Abstract | Modifier::Override;
        if (method.modifiers() & replaceable) == Modifier::None {
            return Op::Call;
        }

        if owner.is_some_and(|o| (o.modifiers() & Modifier::Final) != Modifier::None) {
            Op::Call
        } else {
            Op::CallVirt
        }
    }

    /// The address of a location; the register holding it, or nothing when it has none.
    pub fn address_of(&self, place: &Place) -> BytecodeOperand {
        match place.kind() {
            // Already an address — a slot IS where the value lives.
            PlaceKind::Slot => place.base().clone(),
            PlaceKind::Field => {
                self.emit_symbol(Op::FieldAddr, BytecodeType::Pointer, field_symbol(place), &[place.base().clone()])
            }
            PlaceKind::Static => self.emit_symbol(Op::StaticAddr, BytecodeType::Pointer, field_symbol(place), &[]),
            PlaceKind::Element => {
                self.emit(Op::ArrayAddr, BytecodeType::Pointer, &[place.base().clone(), place.index().clone()])
            }

            // An indexer is a pair of calls, so there is no address to hand out. Taking a reference
            // through one is refused in the binder rather than silently passing a copy.
            _ => BytecodeOperand::default(),
        }
    }

    /// Reads from a location, holding the type it holds before substitution; the register holding
    /// the value.
    ///
    /// A struct reads like anything else: what comes out is the struct, not the place it sits in.
    /// Handing back the address instead — which is what a runtime that lays structs out as bytes
    /// wants — gives the next field access a pointer to a slot rather than something with fields,
    /// and it reads through nothing. Value semantics are preserved by the *store*, which
    /// copies; that is the one operation they need.
    pub fn load_from(&mut self, place: &Place, declared: Option<&ASLType>) -> BytecodeOperand {
        let r#type = self.concrete(declared);
        let loaded = BytecodeType::of(r#type.as_ref());
        match place.kind() {
            PlaceKind::Slot => self.emit(Op::Load, loaded, &[place.base().clone()]),
            PlaceKind::Field => self.emit_symbol(Op::FieldLoad, loaded, field_symbol(place), &[place.base().clone()]),
            PlaceKind::Static => self.emit_symbol(Op::StaticLoad, loaded, field_symbol(place), &[]),
            PlaceKind::Element => self.emit(Op::ArrayLoad, loaded, &[place.base().clone(), place.index().clone()]),
            PlaceKind::Indexer => {
                let mut operands = vec![place.base().clone(), place.index().clone()];
                operands.extend(place.more_indices().iter().cloned());
                self.emit_call(Self::dispatch_op_for(place.getter()), loaded, getter_symbol(place), &operands)
            }
            PlaceKind::Property => {
                if place.has_base() {
                    self.emit_call(
                        Self::dispatch_op_for(place.getter()),
                        loaded,
                        getter_symbol(place),
                        &[place.base().clone()],
                    )
                } else {
                    self.emit_call(Self::dispatch_op_for(place.getter()), loaded, getter_symbol(place), &[])
                }
            }
            _ => BytecodeOperand::default(),
        }
    }

    /// Writes `value` to a location, holding the type it holds before substitution.
    ///
    /// One implementation, because a store that forgets the write barrier on a field is not a bug
    /// that shows up in a test — it shows up as an object the collector frees while something still
    /// points at it.
    pub fn store_to(&mut self, place: &Place, value: BytecodeOperand, declared: Option<&ASLType>) {
        let r#type = self.concrete(declared);

        // Assigning a struct copies its bytes into the destination. That is the whole of value
        // semantics, and it is why nothing else needs a defensive clone.
        //
        // Except where there is no destination to copy into. A property and an indexer are a pair of
        // calls, not a place — `h.At = v` is `h.At(v)` — so the struct goes across as the argument
        // and the setter decides where it lands. Copying into the address of a property meant
        // copying into nothing, which is what it said.
        if let Some(struct_type) = Layout::struct_of(r#type.as_ref()) {
            if !matches!(place.kind(), PlaceKind::Property | PlaceKind::Indexer) {
                let address = self.address_of(place);
                let size = Layout::of(&struct_type).size;
                let copy = self.emit_void(
                    Op::StructStore,
                    BytecodeType::of(r#type.as_ref()),
                    Some(Symbol::Type(struct_type)),
                    &[address, value],
                );

                // How many bytes to copy, decided here. Asking the type at run time is a layout lookup
                // per assignment, and a struct assignment is the one thing value semantics does most.
                if let Some(mut copy) = copy {
                    copy.int_constant = size as i64;
                }

                return;
            }
        }

        let stored = BytecodeType::of(r#type.as_ref());
        match place.kind() {
            PlaceKind::Slot => {
                self.emit_void(Op::Store, stored, None, &[value, place.base().clone()]);
            }

            // A field and an array element have stores of their own rather than an address plus a
            // generic store, because the write barrier attaches to those two and to nothing else.
            PlaceKind::Field => {
                self.emit_void(Op::FieldStore, stored, field_symbol(place), &[place.base().clone(), value]);
            }

            PlaceKind::Static => {
                self.emit_void(Op::StaticStore, stored, field_symbol(place), &[value]);
            }

            PlaceKind::Element => {
                self.emit_void(Op::ArrayStore, stored, None, &[place.base().clone(), place.index().clone(), value]);
            }

            PlaceKind::Indexer => {
                // The SET operator, and it takes the index: `g[i] = v` is `g.operator[]=(i, v)`.
                // Passing the get operator with no index calls the wrong method with the wrong
                // arguments, and the assignment stores nothing at all.
                if place.setter().is_some() {
                    let mut operands = vec![place.base().clone(), place.index().clone()];
                    operands.extend(place.more_indices().iter().cloned());
                    operands.push(value);
                    self.emit_call(
                        Self::dispatch_op_for(place.setter()),
                        BytecodeType::Void,
                        setter_symbol(place),
                        &operands,
                    );
                }
            }

            PlaceKind::Property => {
                if place.setter().is_none() {
                    return;
                }

                if place.has_base() {
                    self.emit_call(
                        Self::dispatch_op_for(place.setter()),
                        BytecodeType::Void,
                        setter_symbol(place),
                        &[place.base().clone(), value],
                    );
                } else {
                    self.emit_call(Self::dispatch_op_for(place.setter()), BytecodeType::Void, setter_symbol(place), &[value]);
                }
            }

            _ => {}
        }
    }
}

// A place's field, as the symbol an instruction names
fn field_symbol(place: &Place) -> Option<Symbol> {
    place.field().map(|f| Symbol::Field(f.clone()))
}

fn getter_symbol(place: &Place) -> Option<Symbol> {
    place.getter().map(|m| Symbol::Method(m.clone()))
}

fn setter_symbol(place: &Place) -> Option<Symbol> {
    place.setter().map(|m| Symbol::Method(m.clone()))
}
