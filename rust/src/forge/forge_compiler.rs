//! The C# names each handler it emits by the expression that took its address (`CallerArgumentExpression`); here
//! the [`h!`] macro pairs a handler with its text, and the listing and the passes over it read the same text.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;

use crate::bytecode::bytecode_instruction::{BlockRef, BytecodeInstruction, BytecodeOperand, FunctionRef, OperandKind};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::op::Op;
use crate::forge::forge_array_fields::ForgeArrayFields;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_bitwise::ForgeBitwise;
use crate::forge::forge_bulk::{BulkByteCopy, BulkIntCopy, BulkLongCopy, BulkSingleCopy, ForgeBulk};
use crate::forge::forge_carrying::ForgeCarrying;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_function::ForgeFunction;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_host_calls::ForgeHostCalls;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_instruction::{ForgeHandler, ForgeInstruction};
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_registers::ForgeRegisters;
use crate::forge::forge_pairs::ForgePairs;
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::{bridge, ForgeCallSite, ForgeCallee, ForgeStack};
use crate::forge::forge_string_ops::ForgeStringOps;
use crate::forge::forge_strings::ForgeStrings;
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::forge_ticking::ForgeTicking;
use crate::forge::forge_types::ForgeTypes;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::runtime::script_object::{FieldShape, Widths};
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::builtins::Intrinsic;
use crate::semantics::r#type::TypeKind;
use crate::semantics::symbol::{AggregateKind, FieldSymbol, MethodSymbol, TypeSymbol};
use crate::syntax::node::ParameterMode;

/// A handler and its name in a listing: what the C# `CallerArgumentExpression` gives `Emit`.
macro_rules! h {
    ($e:expr) => {
        ($e as ForgeHandler, concat!("&", stringify!($e)))
    };
}

/// Lowers a function's bytecode into Forge's instructions.
///
/// The bytecode is decoded once, here, instead of every time an instruction runs: each operand becomes
/// the frame word it lives in, each opcode the handler for exactly its operation and the width its
/// result is stored at, and each branch target a pointer. What is left for the run is a call per
/// instruction and the arithmetic.
///
/// So far it takes numbers, locals and branches: the integer and real arithmetic, comparisons,
/// conversions, constants, loads and stores to locals, branches and returns. A function using anything
/// else is not lowered (null, and the reason) and stays with the interpreter.
pub struct ForgeCompiler;

impl ForgeCompiler {
    /// Lowers a function, or says why it cannot be.
    ///
    /// * `function` - The function.
    /// * `reason` - Why not, when it is not lowered.
    ///
    /// Returns the lowered function, or None.
    pub fn compile(function: &FunctionRef, reason: &mut Option<String>) -> Option<ForgeFunction> {
        let module = ForgeModule::new(None);
        let Some(lowered) = module.compile(function, reason) else {
            module.dispose();
            return None;
        };

        lowered.set_owns_module(true);
        Some(lowered)
    }

    /// Lowers one function into its descriptor (ForgeModule.Prepare).
    pub(crate) fn lower(
        function: &FunctionRef,
        module: &ForgeModule,
        callee: *mut ForgeCallee,
        reason: &mut Option<String>,
        count: &mut i32,
        listing: &mut String,
    ) -> bool {
        Lowering::new(function, module, callee).run(reason, count, listing)
    }
}

// The handler a pending instruction runs, and its name
type Named = (ForgeHandler, &'static str);

struct StringJoin {
    pieces: Vec<BytecodeOperand>,
    integers: u32,
    remaining: u32,
}

impl StringJoin {
    // One bit per piece. Expanding a binary concat needs one more bit, while formatting an
    // integer in place costs none. A longer expression keeps a bounded join for its prefix.
    fn append(
        &mut self,
        arg: &BytecodeOperand,
        code: &[BytecodeInstruction],
        sources: &HashMap<i32, usize>,
        removed: &mut HashSet<usize>,
    ) {
        if arg.kind() == OperandKind::Register {
            if let Some(&at) = sources.get(&arg.index()) {
                let source = &code[at];
                if source.op == Op::StringOf {
                    removed.insert(at);
                    self.integers |= 1 << self.pieces.len();
                    self.pieces.push(source.args()[0].clone());
                    return;
                }
                if self.remaining > 0 {
                    self.remaining -= 1;
                    removed.insert(at);
                    for piece in source.args() {
                        self.append(piece, code, sources, removed);
                    }
                    return;
                }
            }
        }
        self.pieces.push(arg.clone());
    }
}

struct Lowering<'a> {
    // The primary constructor's parameters
    function: &'a FunctionRef,
    module: &'a ForgeModule,
    self_: *mut ForgeCallee,

    // What the function is, read once: its bytecode is not borrowed while lowering calls back into the module
    parameter_types: Vec<BytecodeType>,
    return_type: BytecodeType,
    symbol: Option<MethodSymbol>,
    blocks: Vec<BlockRef>,
    codes: Vec<Rc<[BytecodeInstruction]>>,

    code: Vec<Pending>,
    register_reads: HashMap<i32, i32>,

    // The bytecode type of each register (from the instruction that writes it) and local (its alloca)
    register_types: HashMap<i32, BytecodeType>,
    slot_types: HashMap<i32, BytecodeType>,

    // The instruction that writes each register, and the parameters that are addresses (ref, out,
    // a struct method's self): what an address is, as opposed to an object
    register_ops: HashMap<i32, Op>,
    address_parameters: HashSet<i32>,
    strings: HashMap<String, u64>,
    slot_reads: HashMap<i32, i32>,

    // Where each register and local is read: (block, instruction)
    read_sites: HashMap<(OperandKind, i32), HashSet<(BlockRef, i32)>>,
    // The blocks that jump to each block
    predecessors: HashMap<BlockRef, HashSet<BlockRef>>,
    next: Option<BlockRef>,
    current: Option<BlockRef>,
    block_start: HashMap<BlockRef, i32>,
    slot_of_register: HashMap<i32, i32>,

    // Locals that only ever hold their parameter: read straight from the parameter's word, no copy
    parameter_slots: HashMap<i32, i32>,

    // Struct locals kept in the frame rather than on the heap: by slot, where their block starts, how
    // many fields, their class, and whether anything takes their address (rather than only reading
    // and writing their fields)
    frame_structs: HashMap<i32, (i32, i32, TypeSymbol, bool)>,

    // Registers holding a call's struct result
    struct_results: HashSet<i32>,

    // The registers a struct's `new` (its zero value) is made in only to be copied into a struct kept in the
    // frame: nothing is made, the kept one's fields are zeroed. By register, the slot it is copied into
    zero_news: HashMap<i32, i32>,

    // Registers a kept struct was read into whole (its address), by register: its slot
    loaded_structs: HashMap<i32, i32>,
    constant_index: HashMap<u64, i32>,
    constants: Vec<u64>,
    slots_at: i32,
    slot_words: Vec<i32>,
    registers_at: i32,
    register_words: Vec<i32>,
    constants_at: i32,

    // How many constants there were when the instruction being lowered began: one its own operands
    // added and that it then carries itself (Carry) is taken back, so no frame copies it in
    constants_before: i32,
    failure: Option<String>,
}

impl<'a> Lowering<'a> {
    // Marks a result nobody reads, until the frame's size is known
    const DISCARD: i32 = -2;

    fn new(function: &'a FunctionRef, module: &'a ForgeModule, self_: *mut ForgeCallee) -> Lowering<'a> {
        let (parameter_types, return_type, symbol, blocks) = {
            let read = function.borrow();
            (read.parameter_types.clone(), read.return_type.clone(), read.symbol().cloned(), read.blocks.clone())
        };
        let codes = blocks.iter().map(Self::code_of).collect();
        Lowering {
            function,
            module,
            self_,
            parameter_types,
            return_type,
            symbol,
            blocks,
            codes,
            code: Vec::new(),
            register_reads: HashMap::new(),
            register_types: HashMap::new(),
            slot_types: HashMap::new(),
            register_ops: HashMap::new(),
            address_parameters: HashSet::new(),
            strings: HashMap::new(),
            slot_reads: HashMap::new(),
            read_sites: HashMap::new(),
            predecessors: HashMap::new(),
            next: None,
            current: None,
            block_start: HashMap::new(),
            slot_of_register: HashMap::new(),
            parameter_slots: HashMap::new(),
            frame_structs: HashMap::new(),
            struct_results: HashSet::new(),
            zero_news: HashMap::new(),
            loaded_structs: HashMap::new(),
            constant_index: HashMap::new(),
            constants: Vec::new(),
            slots_at: 0,
            slot_words: Vec::new(),
            registers_at: 0,
            register_words: Vec::new(),
            constants_at: 0,
            constants_before: 0,
            failure: None,
        }
    }

    fn run(&mut self, reason: &mut Option<String>, count: &mut i32, listing: &mut String) -> bool {
        *count = 0;
        *listing = String::new();
        for r#type in self.parameter_types.iter() {
            if !r#type.is_numeric() && !matches!(r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                *reason = Some(format!("a parameter of type {:?}", r#type.kind));
                return false;
            }
        }

        if let Some(method) = self.symbol.clone() {
            let container = bridge::container_type(method.container());
            let receiver = container.is_some() && !method.is_static();
            if receiver && container.as_ref().is_some_and(|c| c.aggregate_kind() == AggregateKind::Struct) {
                self.address_parameters.insert(0);
            }

            let parameters = method.parameters();
            for i in 0..parameters.len() {
                if parameters[i].mode() != ParameterMode::Value {
                    self.address_parameters.insert(if receiver { 1 } else { 0 } + i as i32);
                }
            }
        }

        if !self.return_type.is_numeric()
            && !matches!(self.return_type.kind, BytecodeTypeKind::Void | BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
        {
            *reason = Some(format!("returns {:?}", self.return_type.kind));
            return false;
        }

        // Locals: the allocas at the top of the entry block, numbered in order, as the interpreter
        // numbers them; their registers are addresses, used only by loads and stores.
        let mut slots = 0;
        if !self.blocks.is_empty() {
            for instruction in self.codes[0].iter() {
                if instruction.op != Op::Alloca {
                    break;
                }

                if instruction.has_result() {
                    self.slot_of_register.insert(instruction.result, slots);
                }

                slots += instruction.int_constant.max(1) as i32;
            }
        }

        let slot_limit = self.function.borrow().slot_limit();
        let registers = self.function.borrow().register_count() as usize;
        slots = slots.max(slot_limit);
        self.slots_at = ForgeStack::FIRST_PARAMETER + self.parameter_types.len() as i32;
        let (slots, has_concat) = self.allocate_slots(slots);
        let joins = if has_concat { self.prepare_string_joins(registers) } else { HashMap::new() };
        let blocks = self.find_frame_structs(self.slots_at + slots);
        self.registers_at = self.slots_at + slots + blocks;
        self.count_reads();
        let mut register_words = 0;
        self.register_words = ForgeRegisters::allocate_for(registers, &self.codes, &self.register_types, &mut register_words);
        self.constants_at = self.registers_at + register_words;
        self.find_parameter_slots();
        for b in 0..self.blocks.len() {
            let block = self.blocks[b].clone();
            self.block_start.insert(block.clone(), self.code.len() as i32);
            self.current = Some(block.clone());
            self.next = self.blocks.get(b + 1).cloned();
            let code = self.codes[b].clone();
            let mut entry_allocas = b == 0;
            let mut i = 0;
            while i < code.len() {
                let ip = &code[i];
                self.constants_before = self.constants.len() as i32;
                if ip.op != Op::Alloca {
                    let used = self.fuse(&code, i);
                    if used > 0 {
                        entry_allocas = false;
                        i += used as usize;
                        continue;
                    }
                }

                if ip.op == Op::Alloca {
                    if !entry_allocas {
                        *reason = Some("a local reserved after the start".to_string());
                        return false;
                    }

                    // A struct local starts as a new struct, as the interpreter's alloca makes one
                    if ip.r#type.kind == BytecodeTypeKind::Struct {
                        if let Some(&struct_slot) = self.slot_of_register.get(&ip.result) {
                            let Some(struct_type) = ip.r#type.aggregate.clone() else {
                                *reason = Some("a struct local of no type".to_string());
                                return false;
                            };

                            let struct_layout = RuntimeLayout::of(&struct_type);
                            if let Some(held) = self.frame_structs.get(&struct_slot).cloned() {
                                // Kept in the frame: no allocation, its fields frame words
                                let handler = if held.3 { h!(ForgeStructs::frame_struct) } else { h!(ForgeStructs::frame_struct_local) };
                                let d = self.module.type_id(&struct_type);
                                self.emit(handler, self.frame_slot(struct_slot), held.1, held.0, None, None, d);
                            } else {
                                let handler = if struct_layout.has_struct_fields() { h!(ForgeStructs::new_deep) } else { h!(ForgeOps::new_object) };
                                let d = self.module.type_id(&struct_type);
                                self.emit(handler, self.frame_slot(struct_slot), 0, 1 + struct_layout.shapes().len() as i32, None, None, d);
                            }
                        }
                    }

                    i += 1;
                    continue;
                }

                entry_allocas = false;
                let first = self.code.len();
                let join = if ip.op == Op::StringConcat { joins.get(&(b, i)).copied() } else { None };
                if !self.lower_instruction(ip, join) {
                    *reason = Some(self.failure.clone().unwrap_or_else(|| format!("{:?}", ip.op)));
                    return false;
                }

                // Inside a try: what this instruction faults with goes to the try's catch
                if let Some(landing) = ip.unwind.clone() {
                    if ip.op != Op::Invoke {
                        for k in first..self.code.len() {
                            let made = &mut self.code[k];
                            if made.taken.is_none() && made.not_taken.is_none() && made.cases.is_none() {
                                made.not_taken = Some(landing.clone());
                            }
                        }
                    }
                }

                i += 1;
            }

            // A block that runs off its end falls into the next one, which is the next in memory
            if (code.is_empty() || !Self::terminates(code[code.len() - 1].op)) && b + 1 == self.blocks.len() {
                self.emit(h!(ForgeOps::return_nothing), 0, 0, 0, None, None, 0);
            }
        }

        let discard = self.constants_at + self.constants.len() as i32;
        let frame_words = discard + 1;
        for p in self.code.iter_mut() {
            if p.instruction.a == Self::DISCARD {
                p.instruction.a = discard;
            }
        }

        // A jump to a test runs the test itself: one dispatch fewer at the bottom of every loop
        let jump = h!(ForgeOps::jump).1;
        let tick = h!(ForgeOps::tick).1;
        let mut has_ticks = false;
        for i in 0..self.code.len() {
            let p = &self.code[i];
            if p.name == tick {
                has_ticks = true;
            }
            if p.name == jump {
                if let Some(taken) = p.taken.as_ref() {
                    let start = self.block_start[taken] as usize;
                    if start < self.code.len() {
                        // Only an instruction that never falls through to the next one can be copied away
                        // from it: a two-way branch, a switch, an invoke (which goes on to its own block).
                        // One that only carries a catch (NotTaken) goes on to whatever follows it.
                        let target = self.code[start].clone();
                        if (target.taken.is_some() && target.not_taken.is_some()) || target.cases.is_some() {
                            self.code[i] = target;
                        }
                    }
                }
            }
        }

        if has_ticks {
            self.fuse_ticks();
        }

        let native = self.module.allocate((self.code.len().max(1) * std::mem::size_of::<ForgeInstruction>()) as i32) as *mut ForgeInstruction;
        for i in 0..self.code.len() {
            let mut instruction = self.code[i].instruction;
            unsafe {
                instruction.taken = match self.code[i].taken.as_ref() {
                    Some(taken) => native.add(self.block_start[taken] as usize),
                    None => std::ptr::null_mut(),
                };
                instruction.not_taken = match self.code[i].not_taken.as_ref() {
                    Some(not_taken) => native.add(self.block_start[not_taken] as usize),
                    None => std::ptr::null_mut(),
                };
                if let (Some(cases), Some(targets)) = (self.code[i].cases.clone(), self.code[i].case_targets.clone()) {
                    instruction.table = self.switch_table(native, &cases, &targets, instruction.not_taken);
                }

                if !self.code[i].site.is_null() {
                    (*self.code[i].site).caller_frame_words = frame_words;
                    instruction.table = self.code[i].site as *mut i64;
                }

                // Straight on to what follows, where the two are a pair
                if let Some(second) = self.code.get(i + 1).map(|p| p.instruction.handler) {
                    let third = self.code.get(i + 2).map(|p| p.instruction.handler);
                    let more = third.and_then(|third| ForgePairs::item_of(instruction.handler, second, third));
                    if let Some(pair) = more.or_else(|| ForgePairs::of(instruction.handler, second)) {
                        instruction.handler = pair;
                    }
                }

                *native.add(i) = instruction;
            }
        }

        // The listing only when something will read it (a tool, a test): kept for every function of
        // every script otherwise, it was most of what a running script held
        let mut text = String::new();
        if self.module.keep_listings() {
            for (i, p) in self.code.iter().enumerate() {
                let _ = write!(
                    text,
                    "{:03}  {}  a={} b={} c={}",
                    i,
                    p.name.replace("&ForgeOps::", ""),
                    p.instruction.a,
                    p.instruction.b,
                    p.instruction.c
                );
                if let Some(taken) = p.taken.as_ref() {
                    let _ = write!(text, "  -> {:03}", self.block_start[taken]);
                }

                if let Some(not_taken) = p.not_taken.as_ref() {
                    let _ = write!(text, " / {:03}", self.block_start[not_taken]);
                }

                text.push('\n');
            }
        }

        // The descriptor calls read: filled last, so a call into it while it was being lowered
        // (recursion) finds it complete by the time anything runs
        let constants = self.module.allocate((self.constants.len().max(1) * 8) as i32) as *mut u64;
        for i in 0..self.constants.len() {
            unsafe { *constants.add(i) = self.constants[i] };
        }

        // The words that hold references: the parameters, locals and registers typed as one
        // Word 1 (an exception thrown out) and the caught exception's word are references in every frame
        let mut references: BTreeSet<i32> = BTreeSet::new();
        references.insert(1);
        references.insert(ForgeStack::EXCEPTION_WORD as i32);
        for i in 0..self.parameter_types.len() {
            if matches!(self.parameter_types[i].kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
                && !self.address_parameters.contains(&(i as i32))
            {
                references.insert(ForgeStack::FIRST_PARAMETER + i as i32);
            }
        }

        for code in self.codes.iter() {
            for ip in code.iter() {
                if ip.op == Op::Alloca {
                    // (A parameter's own local is the parameter's word, already one)
                    if matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                        if let Some(&slot) = self.slot_of_register.get(&ip.result) {
                            if !self.parameter_slots.contains_key(&slot) {
                                references.insert(self.frame_slot(slot));
                            }
                        }
                    }
                } else if ip.has_result() && Self::result_type(ip).kind == BytecodeTypeKind::Ptr {
                    references.insert(if ip.result_is_slot { self.frame_slot(ip.result) } else { self.register_word(ip.result) });
                }
            }
        }

        // A struct kept in the frame: its reference fields are this frame's reference words, and so are the structs
        // inside it (each its own object on the heap, as an object's are followed)
        for kept in self.frame_structs.values() {
            let layout = RuntimeLayout::of(&kept.2);
            for k in 0..layout.references().len() {
                if layout.references()[k] || layout.struct_fields()[k].is_some() {
                    references.insert(kept.0 + 1 + k as i32);
                }
            }
        }

        let reference_words = self.module.allocate((references.len().max(1) * 4) as i32) as *mut i32;
        let mut at = 0;
        let mut cleared_from = references.len() as i32;
        for &word in references.iter() {
            if word >= self.slots_at && cleared_from == references.len() as i32 {
                cleared_from = at;
            }

            unsafe { *reference_words.add(at as usize) = word };
            at += 1;
        }

        unsafe {
            let callee = self.self_;
            (*callee).module = self.module.id();
            (*callee).owner = self.module.owner();
            (*callee).returns = match self.return_type.kind {
                BytecodeTypeKind::Void => ForgeCallee::RETURNS_NOTHING,
                BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct => ForgeCallee::RETURNS_REFERENCE,
                BytecodeTypeKind::F32 | BytecodeTypeKind::F64 => ForgeCallee::RETURNS_REAL,
                _ => ForgeCallee::RETURNS_NUMBER,
            };
            (*callee).reference_words = reference_words;
            (*callee).reference_count = references.len() as i32;
            (*callee).cleared_references_from = cleared_from;
            (*callee).code = native;
            (*callee).constants = constants;
            (*callee).constant_count = self.constants.len() as i32;
            (*callee).constants_at = self.constants_at;
            (*callee).frame_words = frame_words;
            (*callee).parameters = self.parameter_types.len() as i32;
            (*callee).locals_at = self.slots_at;
            (*callee).locals = slots;
        }

        if self.module.keep_listings() {
            text.push_str("references:");
            for word in references.iter() {
                let _ = write!(text, " {}", word);
            }

            text.push('\n');
        }

        *reason = None;
        *count = self.code.len() as i32;
        *listing = text;
        true
    }

    // A tick and its branch are emitted together. Compact within each block before
    // selecting pairs and patching pointers, preserving the order of all other handlers.
    fn fuse_ticks(&mut self) {
        let tick = h!(ForgeOps::tick).1;
        let (mut read, mut write) = (0, 0);
        for (b, block) in self.blocks.iter().enumerate() {
            let end = self.blocks.get(b + 1).map_or(self.code.len(), |next| self.block_start[next] as usize);
            if read != write {
                *self.block_start.get_mut(block).unwrap() = write as i32;
            }
            while read < end {
                if self.code[read].name == tick && read + 1 < end {
                    let branch = &mut self.code[read + 1];
                    if let Some(ticking) = ForgeTicking::of(branch.instruction.handler) {
                        if branch.site.is_null() && branch.cases.is_none() {
                            branch.instruction.handler = ticking;
                            branch.name.insert_str(0, "tick ");
                            read += 1;
                        }
                    }
                }
                if read != write {
                    self.code.swap(write, read);
                }
                write += 1;
                read += 1;
            }
        }
        self.code.truncate(write);
    }

    // The distance between sorted i64 keys can exceed i64::MAX. Only narrow
    // after proving the dense table fits. None selects the sparse representation.
    fn dense_switch_range(cases: &[i64]) -> Option<usize> {
        let distance = i128::from(cases[cases.len() - 1]) - i128::from(cases[0]);
        (distance < (cases.len() as i128 * 3).clamp(16, 4096)).then(|| distance as usize + 1)
    }

    // A switch's table, dense (a target per value from the lowest case) when the cases are close
    // together, else the cases sorted with their targets — as SwitchDense and SwitchSparse read them
    fn switch_table(&self, native: *mut ForgeInstruction, cases: &[i64], targets: &[BlockRef], otherwise: *mut ForgeInstruction) -> *mut i64 {
        let lowest = cases[0];
        unsafe {
            if let Some(range) = Self::dense_switch_range(cases) {
                let table = self.module.allocate(((2 + range) * 8) as i32) as *mut i64;
                *table = lowest;
                *table.add(1) = range as i64;
                for v in 0..range {
                    *table.add(2 + v) = otherwise as i64;
                }

                for k in 0..cases.len() {
                    *table.add(2 + (cases[k] - lowest) as usize) = native.add(self.block_start[&targets[k]] as usize) as i64;
                }

                table
            } else {
                let table = self.module.allocate(((1 + cases.len() * 2) * 8) as i32) as *mut i64;
                *table = cases.len() as i64;
                for k in 0..cases.len() {
                    *table.add(1 + k * 2) = cases[k];
                    *table.add(2 + k * 2) = native.add(self.block_start[&targets[k]] as usize) as i64;
                }

                table
            }
        }
    }

    fn code_of(block: &BlockRef) -> Rc<[BytecodeInstruction]> {
        let frozen = {
            let read = block.borrow();
            read.code().is_empty() && !read.instructions.is_empty()
        };
        if frozen {
            block.borrow_mut().freeze();
        }

        block.borrow().code().clone()
    }

    fn terminates(op: Op) -> bool {
        matches!(
            op,
            Op::Br
                | Op::Ret
                | Op::BrIf
                | Op::Switch
                | Op::Throw
                | Op::ThrowTo
                | Op::Resume
                | Op::Invoke
                | Op::BrLt
                | Op::BrLe
                | Op::BrGt
                | Op::BrGe
                | Op::BrEq
                | Op::BrNe
                | Op::BrLtReal
                | Op::BrLeReal
                | Op::BrGtReal
                | Op::BrGeReal
                | Op::BrEqReal
                | Op::BrNeReal
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, handler: Named, a: i32, b: i32, c: i32, taken: Option<BlockRef>, not_taken: Option<BlockRef>, d: i32) {
        self.emit_named(handler.0, handler.1.to_string(), a, b, c, taken, not_taken, d);
    }

    // Emit, the name given as text (the C#'s `name` argument)
    #[allow(clippy::too_many_arguments)]
    fn emit_named(&mut self, handler: ForgeHandler, name: String, a: i32, b: i32, c: i32, taken: Option<BlockRef>, not_taken: Option<BlockRef>, d: i32) {
        // A branch back to a block already lowered closes a loop: a tick of the script's time first,
        // so a loop that never ends is one the time limit and the host's cancel can stop
        if taken.as_ref().is_some_and(|t| self.block_start.contains_key(t)) || not_taken.as_ref().is_some_and(|t| self.block_start.contains_key(t)) {
            let tick = h!(ForgeOps::tick);
            self.code.push(Pending::new(tick.1.to_string(), ForgeInstruction::new(tick.0)));
        }

        let mut instruction = ForgeInstruction::new(handler);
        instruction.a = a;
        instruction.b = b;
        instruction.c = c;
        instruction.d = d;
        let mut made = Pending::new(name, instruction);
        made.taken = taken;
        made.not_taken = not_taken;
        self.code.push(made);
    }

    // The form of a handler that carries its second operand itself, when that operand is a constant:
    // the integer in D (one that fits), a real's bits in Table. The frame word the operand was given is
    // taken back when this instruction's own read added it, so no frame copies it in at each call
    fn carry(&mut self, handler: &mut ForgeHandler, args: &[BytecodeOperand], a0: i32, a1: i32, bits: &mut i64) -> bool {
        *bits = 0;
        if args.len() < 2 || a0 == a1 {
            return false;
        }

        let (Some(carrying), real) = ForgeCarrying::of(*handler) else {
            return false;
        };

        let operand = &args[1];
        if operand.kind() != (if real { OperandKind::ImmediateReal } else { OperandKind::Immediate })
            || (!real && (operand.constant() < i32::MIN as i64 || operand.constant() > i32::MAX as i64))
        {
            return false;
        }

        *bits = operand.constant();
        *handler = carrying;
        if self.constants.len() as i32 > self.constants_before && a1 == self.constants_at + self.constants.len() as i32 - 1 {
            let last = self.constants.pop().expect("a constant");
            self.constant_index.remove(&last);
        }

        true
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_carrying(&mut self, handler: ForgeHandler, a: i32, b: i32, bits: i64, taken: Option<BlockRef>, not_taken: Option<BlockRef>, name: &str) {
        let real = ForgeCarrying::is_real(handler);
        self.emit_named(handler, format!("{} carried", name), a, b, 0, taken, not_taken, if real { 0 } else { bits as i32 });
        if real {
            let last = self.code.len() - 1;
            self.code[last].instruction.table = bits as *mut i64;
        }
    }

    // An arithmetic or compare instruction's name in a listing: the bytecode's
    fn name_of(ip: &BytecodeInstruction) -> String {
        format!("{:?}", ip.op)
    }

    fn constant(&mut self, bits: u64) -> i32 {
        let index = match self.constant_index.get(&bits) {
            Some(&index) => index,
            None => {
                let index = self.constants.len() as i32;
                self.constants.push(bits);
                self.constant_index.insert(bits, index);
                index
            }
        };
        self.constants_at + index
    }

    // The frame word an operand is read from, or -1 when it is not one the core reads
    fn word(&mut self, operand: &BytecodeOperand) -> i32 {
        match operand.kind() {
            OperandKind::Register => self.register_word(operand.index()),
            OperandKind::Parameter => ForgeStack::FIRST_PARAMETER + operand.index(),
            OperandKind::Slot => self.slot_word(operand.index()),
            OperandKind::Immediate | OperandKind::ImmediateReal => self.constant(operand.constant() as u64),
            _ => -1,
        }
    }

    // Where an instruction's result goes, and the width it is stored at there
    fn destination(&self, ip: &BytecodeInstruction, width: &mut i32, is_float: &mut bool) -> i32 {
        *width = 8;
        *is_float = false;
        if !ip.has_result() {
            return Self::DISCARD;
        }

        if ip.result_is_slot {
            *width = if ip.result_slot_width == 0 { 8 } else { ip.result_slot_width };
            *is_float = ip.result_slot_is_float;
            return self.frame_slot(ip.result);
        }

        // A register holds an int as an int and a float as a float: 2147483647 + 1 is -2147483648
        // there too, and every float operation rounds to float; what is passed on as an
        // argument is already the value its parameter would hold. Only arithmetic and conversions
        // can make one that does not fit (a load, a constant, a call's result fits already), and
        // only theirs is typed by what they make: a comparison or a StringOf is typed by its operand
        if !Self::makes_its_type(ip.op) {
            return self.register_word(ip.result);
        }

        *width = match ip.r#type.kind {
            BytecodeTypeKind::I32 | BytecodeTypeKind::F32 => 4,
            BytecodeTypeKind::I8 => 1,
            _ => 8,
        };
        *is_float = ip.r#type.kind == BytecodeTypeKind::F32;
        self.register_word(ip.result)
    }

    fn register_word(&self, register: i32) -> i32 {
        self.registers_at + self.register_words[register as usize]
    }

    // Destination when the width does not matter (the C#'s `out _, out _`)
    fn destination_of(&self, ip: &BytecodeInstruction) -> i32 {
        let (mut width, mut is_float) = (0, false);
        self.destination(ip, &mut width, &mut is_float)
    }

    fn makes_its_type(op: Op) -> bool {
        matches!(
            op,
            Op::Add
                | Op::Sub
                | Op::Mul
                | Op::Div
                | Op::Rem
                | Op::Neg
                | Op::And
                | Op::Or
                | Op::Xor
                | Op::Shl
                | Op::Shr
                | Op::Ushr
                | Op::Not
                | Op::AddReal
                | Op::SubReal
                | Op::MulReal
                | Op::DivReal
                | Op::RemReal
                | Op::NegReal
                | Op::Conv
        )
    }

    fn fail(&mut self, why: impl Into<String>) -> bool {
        self.failure = Some(why.into());
        false
    }

    // The C#'s Lower(BytecodeInstruction)
    fn lower_instruction(&mut self, ip: &BytecodeInstruction, join: Option<u32>) -> bool {
        // A local's address used as a value (passed as ref or out): made into its register first
        for k in 0..ip.args().len() {
            let operand = &ip.args()[k];
            if operand.kind() == OperandKind::Register {
                if let Some(&addressed) = self.slot_of_register.get(&operand.index()) {
                    if !(ip.op == Op::Load && k == 0) && !(ip.op == Op::Store && k == 1) && !(ip.op == Op::StructStore && k == 0) {
                        self.emit(h!(ForgeStructs::address_of_slot), self.register_word(operand.index()), 0, self.frame_slot(addressed), None, None, 0);
                    }
                }
            }
        }

        let args: Vec<BytecodeOperand> = ip.args().to_vec();
        let a0 = if !args.is_empty() { self.word(&args[0]) } else { -1 };
        let a1 = if args.len() > 1 { self.word(&args[1]) } else { -1 };
        match ip.op {
            Op::ConstInt | Op::ConstBool => {
                let from = self.constant(ip.int_constant as u64);
                self.unary(ip, from, false, false)
            }
            Op::ConstFloat => {
                let from = self.constant(ip.float_constant.to_bits());
                self.unary(ip, from, true, false)
            }
            Op::Store => {
                if args.len() < 2 || a0 < 0 {
                    return self.fail("a store with nothing to store");
                }

                let slot = if args[1].kind() == OperandKind::Register { self.slot_of_register.get(&args[1].index()).copied() } else { None };
                let Some(slot) = slot else {
                    let address = self.word(&args[1]);
                    return self.store_through(ip, a0, address);
                };

                // A parameter's own local: it is the parameter's word already
                if self.parameter_slots.contains_key(&slot) {
                    return true;
                }

                // A reference kept in a local: the word as it is
                if matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                    self.emit(h!(ForgeOps::copy::<Whole>), self.frame_slot(slot), a0, 0, None, None, 0);
                    return true;
                }

                if !ip.r#type.is_numeric() {
                    return self.fail(format!("a store of {:?}", ip.r#type.kind));
                }

                let shape: FieldShape = Widths::shape_of(&ip.r#type);
                let width = shape.width;
                let is_float = shape.is_float;
                if ip.r#type.is_float() {
                    self.emit(Self::fit_copy_real(width, is_float), self.frame_slot(slot), a0, 0, None, None, 0);
                } else {
                    self.emit(Self::fit_copy(width), self.frame_slot(slot), a0, 0, None, None, 0);
                }

                true
            }
            Op::Load => {
                if args.is_empty() {
                    return self.fail("a load of nothing");
                }

                let slot = if args[0].kind() == OperandKind::Register { self.slot_of_register.get(&args[0].index()).copied() } else { None };
                let Some(slot) = slot else {
                    let address = self.word(&args[0]);
                    return self.load_through(ip, address);
                };

                let from = self.slot_word(slot);
                self.unary(ip, from, ip.r#type.is_float(), false)
            }
            Op::ConstNull => {
                let from = self.constant(0);
                self.unary(ip, from, false, false)
            }
            Op::ConstString => {
                let from = self.text(&ip.text_constant);
                self.unary(ip, from, false, false)
            }
            Op::DynamicGet => {
                if !self.strings_op(h!(ForgeDynamic::get), ip, a0, 0, 0) {
                    return false;
                }

                self.name_dynamic(ip);
                true
            }
            Op::DynamicSet => {
                if a0 < 0 || a1 < 0 {
                    return false;
                }

                self.emit(h!(ForgeDynamic::set), 0, a0, a1, None, None, 0);
                self.name_dynamic(ip);
                true
            }
            Op::DynamicBinary => self.strings_op(h!(ForgeDynamic::binary), ip, a0, a1, ip.int_constant as i32),
            Op::DynamicCall => {
                if !self.strings_op(h!(ForgeDynamicCalls::call), ip, a0, a1, 0) {
                    return false;
                }

                self.name_dynamic(ip);
                true
            }
            Op::DynamicInvoke => {
                if !self.strings_op(h!(ForgeDynamicCalls::invoke), ip, a0, a1, 0) {
                    return false;
                }

                self.name_dynamic(ip);
                true
            }
            Op::IteratorClose => {
                if a0 < 0 {
                    return false;
                }

                self.emit(h!(ForgeDynamicCalls::close_iterator), 0, a0, 0, None, None, 0);
                true
            }
            Op::DynamicIndexGet => self.strings_op(h!(ForgeDynamic::item), ip, a0, a1, 0),
            Op::ObjectSpread => self.strings_op(h!(ForgeDynamic::spread), ip, a0, 0, 0),
            Op::DynamicTruthy => self.strings_op(h!(ForgeDynamic::truthy), ip, a0, 0, 0),
            Op::DynamicIndexSet => {
                let a2 = if args.len() > 2 { self.word(&args[2]) } else { -1 };
                if a0 < 0 || a1 < 0 || a2 < 0 {
                    return false;
                }

                self.emit(h!(ForgeDynamic::set_item), 0, a0, a1, None, None, a2);
                true
            }
            Op::TypeHandle => {
                let handle = unsafe { ForgeHandles::r#for(self.module.id(), &ip.text_constant) };
                if handle.is_null() {
                    return self.fail("a type handle with no Type class");
                }

                let to = self.destination_of(ip);
                let from = self.constant(handle as u64);
                self.emit(h!(ForgeOps::copy::<Whole>), to, from, 0, None, None, 0);
                true
            }
            Op::Unreachable => {
                self.emit(h!(ForgeOps::unreachable), 0, 0, 0, None, None, 0);
                true
            }
            Op::StringConcat => match join {
                Some(integers) => self.concat_many(ip, integers),
                None => self.strings_op(h!(ForgeStringOps::concat), ip, a0, a1, 0),
            },
            Op::StrEq => self.strings_op(h!(ForgeStringOps::equal), ip, a0, a1, 0),
            Op::StrNe => self.strings_op(h!(ForgeStringOps::not_equal), ip, a0, a1, 0),
            Op::DelegateEq => self.strings_op(h!(ForgeOps::delegate_equal), ip, a0, a1, 0),
            Op::DelegateNe => self.strings_op(h!(ForgeOps::delegate_not_equal), ip, a0, a1, 0),
            Op::StringLen => self.strings_op(h!(ForgeStringOps::length), ip, a0, 0, 0),
            Op::StringIndex => self.strings_op(h!(ForgeStringOps::index), ip, a0, a1, 0),
            Op::StringToChars => self.strings_op(h!(ForgeStringOps::to_chars), ip, a0, 0, 0),
            Op::CharsToString => self.strings_op(h!(ForgeStringOps::from_chars), ip, a0, 0, 0),
            Op::StringOf => self.text_of_value(ip, a0),
            Op::ArrayNew => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 || is_float {
                    return false;
                }

                let info = ForgeArrays::info(ip.declared_type.as_ref().expect("an array's type")) as i32;

                // Every element of a struct array a struct of its own, as NewArray makes them
                if let Some(element_type) = bridge::type_symbol(ip.symbol.as_ref()) {
                    self.emit(h!(ForgeStructs::new_struct_array), to, a0, info, None, None, ForgeTypes::id(&element_type));
                    return true;
                }

                let make: Option<Named> = match ip.second_type.kind {
                    BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct => Some(h!(ForgeOps::new_array::<LongElement>)),
                    BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::new_array::<ByteElement>)),
                    BytecodeTypeKind::I32 => Some(h!(ForgeOps::new_array::<IntElement>)),
                    BytecodeTypeKind::I64 | BytecodeTypeKind::F64 => Some(h!(ForgeOps::new_array::<LongElement>)),
                    BytecodeTypeKind::F32 => Some(h!(ForgeOps::new_array::<SingleElement>)),
                    _ => None,
                };
                let Some(make) = make else {
                    return self.fail(format!("an array of {:?}", ip.second_type.kind));
                };

                // The element type and collector layout are fixed when this instruction is lowered.
                self.emit(make, to, a0, 0, None, None, info);
                true
            }
            Op::ArrayLoad => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 || a1 < 0 || (ip.result_is_slot && is_float != ip.r#type.is_float()) {
                    return false;
                }

                let load: Option<Named> = match ip.r#type.kind {
                    BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::load_element::<ByteElement, Whole>)),
                    BytecodeTypeKind::I32 => Some(if width == 1 {
                        h!(ForgeOps::load_element::<IntElement, ByteWide>)
                    } else {
                        h!(ForgeOps::load_element::<IntElement, Whole>)
                    }),
                    BytecodeTypeKind::I64 => Some(match width {
                        4 => h!(ForgeOps::load_element::<LongElement, Int32Wide>),
                        1 => h!(ForgeOps::load_element::<LongElement, ByteWide>),
                        _ => h!(ForgeOps::load_element::<LongElement, Whole>),
                    }),
                    BytecodeTypeKind::F64 => {
                        if width == 4 {
                            None
                        } else {
                            Some(h!(ForgeOps::load_element::<LongElement, Whole>))
                        }
                    }
                    BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct => Some(h!(ForgeOps::load_element::<LongElement, Whole>)),
                    BytecodeTypeKind::F32 => Some(h!(ForgeOps::load_element::<SingleElement, Whole>)),
                    _ => None,
                };
                let Some(load) = load else {
                    return self.fail(format!("a load of {:?}", ip.r#type.kind));
                };

                self.emit(load, to, a0, a1, None, None, 0);
                true
            }
            Op::ArrayStore => {
                let value = if args.len() > 2 { self.word(&args[2]) } else { -1 };
                if a0 < 0 || a1 < 0 || value < 0 {
                    return false;
                }

                let store: Option<Named> = match ip.r#type.kind {
                    BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::store_element::<ByteElement>)),
                    BytecodeTypeKind::I32 => Some(h!(ForgeOps::store_element::<IntElement>)),
                    BytecodeTypeKind::I64 | BytecodeTypeKind::F64 | BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct => {
                        Some(h!(ForgeOps::store_element::<LongElement>))
                    }
                    BytecodeTypeKind::F32 => Some(h!(ForgeOps::store_element::<SingleElement>)),
                    _ => None,
                };
                let Some(store) = store else {
                    return self.fail(format!("a store of {:?}", ip.r#type.kind));
                };

                self.emit(store, 0, a0, a1, None, None, value);
                true
            }
            Op::ArrayLen => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 || is_float {
                    return false;
                }

                let handler = match width {
                    4 => h!(ForgeOps::array_length::<Int32Wide>),
                    1 => h!(ForgeOps::array_length::<ByteWide>),
                    _ => h!(ForgeOps::array_length::<Whole>),
                };
                self.emit(handler, to, a0, 0, None, None, 0);
                true
            }
            Op::Add => self.int::<AddI>(ip, a0, a1, false),
            Op::Sub => self.int::<SubI>(ip, a0, a1, false),
            Op::Mul => self.int::<MulI>(ip, a0, a1, false),
            Op::And => self.int::<AndI>(ip, a0, a1, false),
            Op::Or => self.int::<OrI>(ip, a0, a1, false),
            Op::Xor => self.int::<XorI>(ip, a0, a1, false),
            Op::Shl => {
                if ip.r#type.kind == BytecodeTypeKind::I64 {
                    self.int::<ShlI>(ip, a0, a1, false)
                } else {
                    self.int::<Shl32>(ip, a0, a1, false)
                }
            }
            Op::Shr => {
                if ip.r#type.kind == BytecodeTypeKind::I64 {
                    self.int::<ShrI>(ip, a0, a1, false)
                } else {
                    self.int::<Shr32>(ip, a0, a1, false)
                }
            }
            Op::Ushr => {
                if ip.r#type.kind == BytecodeTypeKind::I64 {
                    self.int::<UshrI>(ip, a0, a1, false)
                } else {
                    self.int::<Ushr32>(ip, a0, a1, false)
                }
            }
            Op::Div => self.int::<DivI>(ip, a0, a1, true),
            Op::Rem => self.int::<RemI>(ip, a0, a1, true),
            Op::RemReal => self.real::<RemR>(ip, a0, a1),
            Op::Not => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 || is_float || !ip.r#type.is_integer() {
                    return false;
                }

                let flag = ip.r#type.kind == BytecodeTypeKind::I1;
                let handler = match width {
                    4 => {
                        if flag {
                            h!(ForgeOps::not_bool::<Int32Wide>)
                        } else {
                            h!(ForgeOps::complement::<Int32Wide>)
                        }
                    }
                    1 => {
                        if flag {
                            h!(ForgeOps::not_bool::<ByteWide>)
                        } else {
                            h!(ForgeOps::complement::<ByteWide>)
                        }
                    }
                    _ => {
                        if flag {
                            h!(ForgeOps::not_bool::<Whole>)
                        } else {
                            h!(ForgeOps::complement::<Whole>)
                        }
                    }
                };
                self.emit(handler, to, a0, 0, None, None, 0);
                true
            }
            Op::AddReal => self.real::<AddR>(ip, a0, a1),
            Op::SubReal => self.real::<SubR>(ip, a0, a1),
            Op::MulReal => self.real::<MulR>(ip, a0, a1),
            Op::DivReal => self.real::<DivR>(ip, a0, a1),
            Op::Neg => a0 >= 0 && self.unary(ip, a0, false, true),
            Op::NegReal => a0 >= 0 && self.unary(ip, a0, true, true),
            Op::CmpLt => self.compare_int::<LtI>(ip, a0, a1),
            Op::CmpLe => self.compare_int::<LeI>(ip, a0, a1),
            Op::CmpGt => self.compare_int::<GtI>(ip, a0, a1),
            Op::CmpGe => self.compare_int::<GeI>(ip, a0, a1),
            Op::CmpEq => self.compare_int::<EqI>(ip, a0, a1),
            Op::CmpNe => self.compare_int::<NeI>(ip, a0, a1),
            Op::CmpLtReal => self.compare_real::<LtR>(ip, a0, a1),
            Op::CmpLeReal => self.compare_real::<LeR>(ip, a0, a1),
            Op::CmpGtReal => self.compare_real::<GtR>(ip, a0, a1),
            Op::CmpGeReal => self.compare_real::<GeR>(ip, a0, a1),
            Op::CmpEqReal => self.compare_real::<EqR>(ip, a0, a1),
            Op::CmpNeReal => self.compare_real::<NeR>(ip, a0, a1),
            Op::Conv => self.conversion(ip, a0),
            Op::Br => {
                // To the block laid out next: nothing to do, it is the next instruction
                let target = args[0].block();
                if target != self.next {
                    self.emit(h!(ForgeOps::jump), 0, 0, 0, target, None, 0);
                }

                true
            }
            Op::BrIf => {
                if a0 < 0 {
                    return false;
                }

                self.emit(h!(ForgeOps::branch_if), a0, 0, 0, args[1].block(), args[2].block(), 0);
                true
            }
            Op::BrLt => self.branch(h!(ForgeOps::branch_int::<LtI>), &args, a0, a1),
            Op::BrLe => self.branch(h!(ForgeOps::branch_int::<LeI>), &args, a0, a1),
            Op::BrGt => self.branch(h!(ForgeOps::branch_int::<GtI>), &args, a0, a1),
            Op::BrGe => self.branch(h!(ForgeOps::branch_int::<GeI>), &args, a0, a1),
            Op::BrEq => self.branch(h!(ForgeOps::branch_int::<EqI>), &args, a0, a1),
            Op::BrNe => self.branch(h!(ForgeOps::branch_int::<NeI>), &args, a0, a1),
            Op::BrLtReal => self.branch(h!(ForgeOps::branch_real::<LtR>), &args, a0, a1),
            Op::BrLeReal => self.branch(h!(ForgeOps::branch_real::<LeR>), &args, a0, a1),
            Op::BrGtReal => self.branch(h!(ForgeOps::branch_real::<GtR>), &args, a0, a1),
            Op::BrGeReal => self.branch(h!(ForgeOps::branch_real::<GeR>), &args, a0, a1),
            Op::BrEqReal => self.branch(h!(ForgeOps::branch_real::<EqR>), &args, a0, a1),
            Op::BrNeReal => self.branch(h!(ForgeOps::branch_real::<NeR>), &args, a0, a1),

            // An invoke is a call inside a try, a virtual one too
            Op::Call | Op::Invoke => {
                if ip.dispatches {
                    self.lower_virtual_call(ip)
                } else {
                    self.lower_call(ip)
                }
            }
            Op::DelegateNew => {
                let target = bridge::method_symbol(ip.symbol.as_ref()).and_then(|method| self.module.resolve(&method));
                let Some(target) = target else {
                    return self.fail("a delegate to a method with no body here");
                };

                let mut why = None;
                let callee = self.module.prepare(&target, &mut why);
                if callee.is_null() {
                    return self.fail(format!("a delegate to {} ({})", target.borrow().name(), why.unwrap_or_default()));
                }

                let carries = !args.is_empty();
                if carries && a0 < 0 {
                    return false;
                }

                let r#type = match ip.declared_type.as_ref().and_then(|t| t.as_aggregate()) {
                    Some(aggregate) if aggregate.definition().aggregate_kind() == AggregateKind::Delegate => {
                        self.module.type_id(&aggregate.definition())
                    }
                    _ => 0,
                };
                let handler = if ip.int_constant != 0 { h!(ForgeOps::adapt_delegate) } else { h!(ForgeOps::new_delegate) };
                let to = self.destination_of(ip);
                self.emit(handler, to, if carries { a0 } else { 0 }, if carries { 1 } else { 0 }, None, None, r#type);
                let last = self.code.len() - 1;
                self.code[last].instruction.table = callee as *mut i64;
                true
            }
            Op::CallDelegate => {
                if !self.lower_site(ip, std::ptr::null_mut(), std::ptr::null_mut(), 0, &ip.r#type, "delegate") {
                    return false;
                }

                let real = ip.r#type.is_float() || (ip.result_is_slot && ip.result_slot_is_float);
                let single = ip.result_is_slot && ip.result_slot_is_float && ip.result_slot_width == 4;
                let width = if ip.result_is_slot { ip.result_slot_width } else { 8 };
                let handler: ForgeHandler = if real {
                    if single {
                        ForgeOps::call_delegate_real::<Single32>
                    } else {
                        ForgeOps::call_delegate_real::<Double64>
                    }
                } else {
                    match width {
                        4 => ForgeOps::call_delegate::<Int32Wide>,
                        1 => ForgeOps::call_delegate::<ByteWide>,
                        _ => ForgeOps::call_delegate::<Whole>,
                    }
                };
                let last = self.code.len() - 1;
                self.code[last].instruction.handler = handler;
                self.code[last].name = "call delegate".to_string();
                true
            }
            Op::LandingPad => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                self.emit(h!(ForgeOps::landing), to, 0, 0, None, None, 0);
                true
            }
            Op::Throw => {
                if args.is_empty() {
                    self.emit(h!(ForgeOps::rethrow), 0, 0, 0, None, None, 0);
                    return true;
                }

                if a0 < 0 {
                    return false;
                }

                self.emit(h!(ForgeOps::throw_out), 0, a0, 0, None, None, 0);
                true
            }
            Op::ThrowTo => {
                if a0 < 0 || args.len() < 2 || args[1].block().is_none() {
                    return self.fail("a throw with nowhere to go");
                }

                self.emit(h!(ForgeOps::throw_to), 0, a0, 0, args[1].block(), None, 0);
                true
            }
            Op::Resume => {
                self.emit(h!(ForgeOps::rethrow), 0, 0, 0, None, None, 0);
                true
            }
            Op::CallVirt | Op::CallIface => self.lower_virtual_call(ip),
            Op::New => {
                let r#type = bridge::type_symbol(ip.symbol.as_ref())
                    .filter(|t| matches!(t.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct));
                let Some(r#type) = r#type else {
                    return self.fail("a new that is not of a class or a struct");
                };

                // A zero struct only copied into a kept one: made there, by the copy
                if ip.has_result() && self.zero_news.contains_key(&ip.result) {
                    return true;
                }

                let layout = RuntimeLayout::of(&r#type);
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                // A class with struct fields makes their objects with it
                let handler = if layout.has_struct_fields() { h!(ForgeStructs::new_deep) } else { h!(ForgeOps::new_object) };
                let d = self.module.type_id(&r#type);
                self.emit(handler, to, 0, 1 + layout.shapes().len() as i32, None, None, d);
                true
            }
            Op::StructStore => {
                if args.len() < 2 || a1 < 0 {
                    return self.fail("a struct copy of nothing");
                }

                let target = &args[0];

                // Into a struct kept in the frame, field by field: from another one kept in the
                // frame, or from a by-value parameter (always a struct, never null)
                if let Some(into) = self.frame_struct_of(target) {
                    if let Some(source) = self.frame_struct_of(&args[1]) {
                        for k in 1..=into.1 {
                            self.emit(h!(ForgeOps::copy::<Whole>), into.0 + k, source.0 + k, 0, None, None, 0);
                        }

                        return true;
                    }

                    if args[1].kind() == OperandKind::Register && self.zero_news.contains_key(&args[1].index()) {
                        let zero = self.constant(0);
                        for k in 1..=into.1 {
                            self.emit(h!(ForgeOps::copy::<Whole>), into.0 + k, zero, 0, None, None, 0);
                        }

                        return true;
                    }

                    if self.is_struct_parameter(&args[1]) || self.is_struct_result(&args[1]) {
                        let fields = Self::fields_of(&into.2);
                        for k in 1..=into.1 {
                            self.emit(h!(ForgeOps::load_field::<Whole>), into.0 + k, a1, k, None, None, 0);
                            let name = fields.get((k - 1) as usize).and_then(|f| f.as_ref()).map(|f| f.name().to_string()).unwrap_or_else(|| "field".to_string());
                            let last = self.code.len() - 1;
                            self.code[last].instruction.table = ForgeExceptions::name(&name) as isize as *mut i64;
                        }

                        return true;
                    }
                }

                if target.kind() == OperandKind::Register {
                    if let Some(&local) = self.slot_of_register.get(&target.index()) {
                        self.emit(h!(ForgeStructs::store_at), 0, 0, self.frame_slot(local), None, None, a1);
                        return true;
                    }
                }

                if a0 < 0 {
                    return self.fail("a struct copy into nothing");
                }

                if self.is_address(target) {
                    self.emit(h!(ForgeStructs::store_at), 0, a0, -1, None, None, a1);
                } else {
                    self.emit(h!(ForgeStructs::store_into), 0, a0, 0, None, None, a1);
                }

                true
            }
            Op::FieldAddr => {
                let Some(word) = Self::field_word(ip).filter(|_| a0 >= 0) else {
                    return self.fail("a field the core cannot find");
                };

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                let field = bridge::field_symbol(ip.symbol.as_ref()).expect("a field");
                self.emit(h!(ForgeStructs::address_of_field), to, a0, word, None, None, ForgeExceptions::name(field.name()));
                true
            }
            Op::ArrayAddr => {
                // Only where an element is a whole word, as every address the core makes is
                if a0 < 0
                    || a1 < 0
                    || !matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct | BytecodeTypeKind::I64 | BytecodeTypeKind::F64)
                {
                    return self.fail(format!("the address of an element of {:?}", ip.r#type.kind));
                }

                let to = self.destination_of(ip);
                self.emit(h!(ForgeStructs::address_of_element), to, a0, a1, None, None, 0);
                true
            }
            Op::StaticAddr => {
                let mut shape = FieldShape::full();
                let word = match bridge::field_symbol(ip.symbol.as_ref()) {
                    Some(field) => self.module.static_word(&field, &mut shape),
                    None => std::ptr::null_mut(),
                };
                if word.is_null() {
                    return self.fail("a static the core cannot find");
                }

                let to = self.destination_of(ip);
                self.emit(h!(ForgeStructs::address_of_static), to, 0, 0, None, None, 0);
                let last = self.code.len() - 1;
                self.code[last].instruction.table = word as *mut i64;
                true
            }
            Op::IsInst | Op::AsInst | Op::Cast => {
                if ip.op == Op::Cast {
                    if let Some(array) = ip.declared_type.as_ref().and_then(|t| t.as_array()) {
                        let array_site = {
                            let mut casts = self.module.array_casts();
                            casts.push(array);
                            casts.len() as i32 - 1
                        };
                        let to = self.destination_of(ip);
                        self.emit(h!(ForgeCasts::cast_array), to, a0, 0, None, None, array_site);
                        return true;
                    }
                }

                if ip.symbol.is_none() && a0 >= 0 {
                    if let Some(primitive) = ip.declared_type.as_ref() {
                        let code = ForgeCasts::primitive_code(primitive);
                        if code > 0 {
                            let handler = if ip.op == Op::IsInst {
                                h!(ForgeCasts::is_primitive)
                            } else if ip.op == Op::Cast {
                                h!(ForgeCasts::cast_primitive)
                            } else {
                                h!(ForgeCasts::as_primitive)
                            };
                            let to = self.destination_of(ip);
                            self.emit(handler, to, a0, 0, None, None, code);
                            return true;
                        }
                    }
                }

                let Some(target) = bridge::type_symbol(ip.symbol.as_ref()).filter(|_| a0 >= 0) else {
                    return self.fail("a type test of no type");
                };

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                let mut site = 0;
                let table = unsafe { ForgeCasts::table(self.module, &target, &mut site) };
                let handler = match ip.op {
                    Op::IsInst => h!(ForgeCasts::is),
                    Op::AsInst => h!(ForgeCasts::r#as),
                    _ => h!(ForgeCasts::cast),
                };
                self.emit(handler, to, a0, 0, None, None, site);
                let last = self.code.len() - 1;
                self.code[last].instruction.table = table;
                true
            }
            Op::Box => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 || is_float {
                    return false;
                }

                // A struct: a copy of its own on the heap, an object of its class
                let symbol = bridge::type_symbol(ip.symbol.as_ref());
                if symbol.as_ref().is_some_and(|t| t.aggregate_kind() == AggregateKind::Struct) {
                    self.emit(h!(ForgeStructs::r#box), to, a0, 0, None, None, 0);
                    return true;
                }

                // A number's box says which kind of number it holds (ForgeCasts.Tag), so what reads it
                // back — a host, a description — knows 1.5 from its bits and true from 1
                let tag = if let Some(boxed) = symbol {
                    self.module.type_id(&boxed)
                } else if ip.declared_type.as_ref().map(|t| t.kind()) == Some(TypeKind::Char) {
                    ForgeCasts::CHAR_TAG
                } else if ip.second_type.kind != BytecodeTypeKind::Void {
                    ForgeCasts::tag(ip.second_type.kind)
                } else if !args.is_empty() {
                    ForgeCasts::tag(self.type_of(&args[0]).kind)
                } else {
                    0
                };
                self.emit(h!(ForgeCasts::r#box), to, a0, tag, None, None, 0);
                true
            }
            Op::Unbox => {
                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if a0 < 0 {
                    return false;
                }

                // A struct out of an `any`: the object its box made, checked to be of its class
                if let Some(struct_type) = bridge::type_symbol(ip.symbol.as_ref()).filter(|t| t.aggregate_kind() == AggregateKind::Struct) {
                    self.emit(h!(ForgeStructs::unbox), to, a0, ForgeTypes::id(&struct_type), None, None, 0);
                    return true;
                }

                let handler = if is_float {
                    h!(ForgeCasts::unbox::<Whole>)
                } else {
                    match width {
                        4 => h!(ForgeCasts::unbox::<Int32Wide>),
                        1 => h!(ForgeCasts::unbox::<ByteWide>),
                        _ => h!(ForgeCasts::unbox::<Whole>),
                    }
                };
                let d = if matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                    0
                } else if ip.declared_type.as_ref().map(|t| t.kind()) == Some(TypeKind::Char) {
                    ForgeCasts::CHAR_TAG
                } else {
                    ip.r#type.kind as i32
                };
                self.emit(handler, to, a0, ip.int_constant as i32, None, None, d);
                true
            }
            Op::StaticLoad => {
                let mut shape = FieldShape::full();
                let word = match bridge::field_symbol(ip.symbol.as_ref()) {
                    Some(field) => self.module.static_word(&field, &mut shape),
                    None => std::ptr::null_mut(),
                };
                if word.is_null() {
                    return self.fail("a static the core cannot find");
                }

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if shape.is_float || ip.r#type.is_float() {
                    if ip.result_is_slot && !is_float {
                        return false;
                    }

                    let handler = if width == 4 && is_float {
                        h!(ForgeOps::load_static_real::<Single32>)
                    } else {
                        h!(ForgeOps::load_static_real::<Double64>)
                    };
                    self.emit(handler, to, 0, 0, None, None, 0);
                } else {
                    if is_float {
                        return false;
                    }

                    let handler = match width {
                        4 => h!(ForgeOps::load_static::<Int32Wide>),
                        1 => h!(ForgeOps::load_static::<ByteWide>),
                        _ => h!(ForgeOps::load_static::<Whole>),
                    };
                    self.emit(handler, to, 0, 0, None, None, 0);
                }

                let last = self.code.len() - 1;
                self.code[last].instruction.table = word as *mut i64;
                true
            }
            Op::StaticStore => {
                let mut shape = FieldShape::full();
                let word = match bridge::field_symbol(ip.symbol.as_ref()) {
                    Some(field) => self.module.static_word(&field, &mut shape),
                    None => std::ptr::null_mut(),
                };
                if word.is_null() || a0 < 0 {
                    return self.fail("a static the core cannot find");
                }

                // Narrowed to the field's width, as StaticBlock.PutAt narrows
                let handler = match (shape.width, shape.is_float) {
                    (4, true) => h!(ForgeOps::store_static_real::<Single32>),
                    (4, false) => h!(ForgeOps::store_static::<Int32Wide>),
                    (1, _) => h!(ForgeOps::store_static::<ByteWide>),
                    _ => h!(ForgeOps::store_static::<Whole>),
                };
                self.emit(handler, 0, 0, 0, None, None, a0);
                let last = self.code.len() - 1;
                self.code[last].instruction.table = word as *mut i64;
                true
            }
            Op::FieldLoad => {
                let Some(word) = Self::field_word(ip).filter(|_| a0 >= 0) else {
                    return self.fail("a field the core cannot find");
                };

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);

                // A field of a struct kept in the frame is a frame word
                if let Some(kept) = self.frame_struct_of(&args[0]) {
                    if ip.r#type.is_float() {
                        if ip.result_is_slot && !is_float {
                            return false;
                        }

                        let handler = if width == 4 && is_float { h!(ForgeOps::copy_real::<Single32>) } else { h!(ForgeOps::copy_real::<Double64>) };
                        self.emit(handler, to, kept.0 + word, 0, None, None, 0);
                        return true;
                    }

                    if is_float {
                        return false;
                    }

                    self.emit(Self::fit_copy(width), to, kept.0 + word, 0, None, None, 0);
                    return true;
                }

                if ip.r#type.is_float() {
                    if ip.result_is_slot && !is_float {
                        return false;
                    }

                    let handler = if width == 4 && is_float {
                        h!(ForgeOps::load_field_real::<Single32>)
                    } else {
                        h!(ForgeOps::load_field_real::<Double64>)
                    };
                    self.emit(handler, to, a0, word, None, None, 0);
                } else {
                    if is_float {
                        return false;
                    }

                    let handler = match width {
                        4 => h!(ForgeOps::load_field::<Int32Wide>),
                        1 => h!(ForgeOps::load_field::<ByteWide>),
                        _ => h!(ForgeOps::load_field::<Whole>),
                    };
                    self.emit(handler, to, a0, word, None, None, 0);
                }

                self.name_field(ip);
                true
            }
            Op::FieldStore => {
                let Some(word) = Self::field_word(ip).filter(|_| a0 >= 0 && a1 >= 0) else {
                    return self.fail("a field the core cannot find");
                };

                // Narrowed to the field's type, as the interpreter's instance writes are
                let store: Option<Named> = match ip.r#type.kind {
                    BytecodeTypeKind::I32 => Some(h!(ForgeOps::store_field::<Int32Wide>)),
                    BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::store_field::<ByteWide>)),
                    BytecodeTypeKind::F32 => Some(h!(ForgeOps::store_field_real::<Single32>)),
                    BytecodeTypeKind::I64 | BytecodeTypeKind::F64 | BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct => {
                        Some(h!(ForgeOps::store_field::<Whole>))
                    }
                    _ => None,
                };
                let Some(store) = store else {
                    return self.fail(format!("a field of {:?}", ip.r#type.kind));
                };

                // Into a struct kept in the frame: the frame word, narrowed as the field is
                if let Some(kept) = self.frame_struct_of(&args[0]) {
                    let handler = match ip.r#type.kind {
                        BytecodeTypeKind::I32 => h!(ForgeOps::copy::<Int32Wide>),
                        BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => h!(ForgeOps::copy::<ByteWide>),
                        BytecodeTypeKind::F32 => h!(ForgeOps::copy_real::<Single32>),
                        _ => h!(ForgeOps::copy::<Whole>),
                    };
                    self.emit(handler, kept.0 + word, a1, 0, None, None, 0);
                    return true;
                }

                self.emit(store, 0, a0, word, None, None, a1);
                self.name_field(ip);
                true
            }
            Op::Switch => {
                let otherwise = if args.len() > 1 { args[1].block() } else { None };
                let Some(otherwise) = otherwise.filter(|_| a0 >= 0) else {
                    return self.fail("a switch with no default");
                };

                // The first target for each case, as the interpreter takes the first that matches
                let mut first: HashMap<i64, BlockRef> = HashMap::new();
                let mut k = 0;
                while k < ip.cases().len() && k < ip.targets().len() {
                    first.entry(ip.cases()[k]).or_insert_with(|| ip.targets()[k].clone());
                    k += 1;
                }

                if first.is_empty() {
                    self.emit(h!(ForgeOps::jump), 0, 0, 0, Some(otherwise), None, 0);
                    return true;
                }

                let mut cases: Vec<i64> = first.keys().copied().collect();
                cases.sort();
                let dense = Self::dense_switch_range(&cases).is_some();
                let handler = if dense { h!(ForgeOps::switch_dense) } else { h!(ForgeOps::switch_sparse) };
                self.emit(handler, 0, a0, 0, None, Some(otherwise), 0);
                let targets: Vec<BlockRef> = cases.iter().map(|c| first[c].clone()).collect();
                let last = self.code.len() - 1;
                self.code[last].cases = Some(cases);
                self.code[last].case_targets = Some(targets);
                true
            }
            Op::Ret => {
                if args.is_empty() {
                    self.emit(h!(ForgeOps::return_nothing), 0, 0, 0, None, None, 0);
                    return true;
                }

                if a0 < 0 {
                    return false;
                }

                // A struct kept in the frame goes back as a copy on the heap: the frame does not outlive this
                if self.frame_struct_of(&args[0]).is_some() {
                    self.emit(h!(ForgeStructs::materialize), a0, a0, 0, None, None, 0);
                }

                self.emit(h!(ForgeOps::r#return), a0, 0, 0, None, None, 0);
                true
            }
            _ => false,
        }
    }

    // How often each register and each local is read, so a fusion can tell a temporary nobody else
    // reads from a value that is still needed
    // Forwarding and inlining can leave numeric locals with no reads or writes. Keep their
    // portable slot numbers stable, but omit their storage in the lowered frame. Struct locals
    // retain initialization and reference locals retain their existing root/lifetime semantics.
    fn allocate_slots(&mut self, count: i32) -> (i32, bool) {
        let mut has_concat = false;
        let mut removable = vec![false; count as usize];
        let mut used = vec![false; count as usize];
        for code in self.codes.iter() {
            for ip in code.iter() {
                has_concat |= ip.op == Op::StringConcat;
                if ip.op == Op::Alloca && ip.r#type.is_numeric() && ip.int_constant <= 1 {
                    if let Some(&slot) = self.slot_of_register.get(&ip.result) {
                        removable[slot as usize] = true;
                    }
                }

                if ip.result_is_slot && ip.has_result() {
                    used[ip.result as usize] = true;
                }

                for operand in ip.args().iter() {
                    if operand.kind() == OperandKind::Slot {
                        used[operand.index() as usize] = true;
                    } else if operand.kind() == OperandKind::Register {
                        if let Some(&address) = self.slot_of_register.get(&operand.index()) {
                            used[address as usize] = true;
                        }
                    }
                }
            }
        }

        self.slot_words = vec![0; count as usize];
        let mut words = 0;
        for slot in 0..count as usize {
            self.slot_words[slot] = if removable[slot] && !used[slot] {
                -1
            } else {
                words += 1;
                words - 1
            };
        }

        (words, has_concat)
    }

    fn frame_slot(&self, slot: i32) -> i32 {
        self.slots_at + self.slot_words[slot as usize]
    }

    fn slot_word(&self, slot: i32) -> i32 {
        match self.parameter_slots.get(&slot) {
            Some(&word) => word,
            None => self.frame_slot(slot),
        }
    }

    // A double, long or int local stored once, from its parameter, and after that only read: never
    // written, never addressed (a `ref`, a struct's field) — so it can be the parameter's word. An
    // int arrives as an int already: every int result is kept to 32 bits, in a register too
    fn find_parameter_slots(&mut self) {
        let mut stores: HashMap<i32, i32> = HashMap::new();
        let mut from: HashMap<i32, i32> = HashMap::new();
        let mut spoiled: HashSet<i32> = HashSet::new();
        for b in 0..self.codes.len() {
            for ip in self.codes[b].iter() {
                if ip.op == Op::Alloca {
                    continue;
                }

                if ip.has_result() && ip.result_is_slot {
                    spoiled.insert(ip.result);
                }

                let args = ip.args();
                for k in 0..args.len() {
                    if args[k].kind() != OperandKind::Register {
                        continue;
                    }

                    let Some(&slot) = self.slot_of_register.get(&args[k].index()) else {
                        continue;
                    };

                    if ip.op == Op::Store && k == 1 && args.len() == 2 {
                        *stores.entry(slot).or_insert(0) += 1;

                        // A whole word the caller wrote: a number, or a reference (the parameter's word is
                        // one of the frame's reference words already, so the collector still sees it)
                        if b == 0
                            && args[0].kind() == OperandKind::Parameter
                            && (matches!(ip.r#type.kind, BytecodeTypeKind::F64 | BytecodeTypeKind::I64 | BytecodeTypeKind::I32)
                                || (ip.r#type.kind == BytecodeTypeKind::Ptr && !self.address_parameters.contains(&args[0].index())))
                        {
                            from.insert(slot, args[0].index());
                        }
                    } else if !(ip.op == Op::Load && k == 0) {
                        spoiled.insert(slot);
                    }
                }
            }
        }

        for (&slot, &parameter) in from.iter() {
            if stores[&slot] == 1 && !spoiled.contains(&slot) && !self.frame_structs.contains_key(&slot) {
                self.parameter_slots.insert(slot, ForgeStack::FIRST_PARAMETER + parameter);
            }
        }
    }

    fn count_reads(&mut self) {
        fn site(sites: &mut HashMap<(OperandKind, i32), HashSet<(BlockRef, i32)>>, kind: OperandKind, index: i32, block: &BlockRef, at: i32) {
            sites.entry((kind, index)).or_default().insert((block.clone(), at));
        }

        fn bump(counts: &mut HashMap<i32, i32>, key: i32) {
            *counts.entry(key).or_insert(0) += 1;
        }

        for b in 0..self.blocks.len() {
            let block = self.blocks[b].clone();
            let code = self.codes[b].clone();
            for at in 0..code.len() {
                let ip = &code[at];
                if ip.op == Op::Alloca {
                    if let Some(&reserved) = self.slot_of_register.get(&ip.result) {
                        self.slot_types.insert(reserved, ip.r#type.clone());
                    }
                } else if ip.has_result() && !ip.result_is_slot {
                    self.register_types.insert(ip.result, Self::result_type(ip));
                    self.register_ops.insert(ip.result, ip.op);
                }

                for target in ip.targets() {
                    self.predecessors.entry(target.clone()).or_default().insert(block.clone());
                }
                if let Some(unwind) = &ip.unwind {
                    self.predecessors.entry(unwind.clone()).or_default().insert(block.clone());
                }
                for k in 0..ip.args().len() {
                    let operand = &ip.args()[k];
                    if let Some(to) = operand.block() {
                        self.predecessors.entry(to).or_default().insert(block.clone());
                    }
                    if ip.op == Op::Store && k == 1 {
                        continue;
                    }

                    if operand.kind() == OperandKind::Slot {
                        bump(&mut self.slot_reads, operand.index());
                        site(&mut self.read_sites, OperandKind::Slot, operand.index(), &block, at as i32);
                    } else if operand.kind() == OperandKind::Register {
                        if let Some(&slot) = self.slot_of_register.get(&operand.index()) {
                            bump(&mut self.slot_reads, slot);
                            site(&mut self.read_sites, OperandKind::Slot, slot, &block, at as i32);
                        } else {
                            bump(&mut self.register_reads, operand.index());
                            site(&mut self.read_sites, OperandKind::Register, operand.index(), &block, at as i32);
                        }
                    }
                }
            }
        }
    }

    // What an instruction produces. Its type is that, except where the instruction carries its
    // operand's type instead (a value made text is typed as the value): those that make strings,
    // arrays and objects always make a reference, and those that compare make a flag
    fn result_type(ip: &BytecodeInstruction) -> BytecodeType {
        match ip.op {
            Op::ConstString
            | Op::ConstNull
            | Op::StringConcat
            | Op::StringOf
            | Op::StringToChars
            | Op::CharsToString
            | Op::New
            | Op::ArrayNew
            | Op::Box
            | Op::AsInst
            | Op::Cast
            | Op::DelegateNew
            | Op::DynamicGet
            | Op::DynamicIndexGet
            | Op::ObjectSpread
            | Op::TypeHandle
            | Op::DynamicCall
            | Op::DynamicInvoke => BytecodeType::Pointer,
            Op::IsInst => BytecodeType::Bool,
            Op::StrEq
            | Op::StrNe
            | Op::DelegateEq
            | Op::DelegateNe
            | Op::CmpEq
            | Op::CmpNe
            | Op::CmpLt
            | Op::CmpLe
            | Op::CmpGt
            | Op::CmpGe
            | Op::CmpEqReal
            | Op::CmpNeReal
            | Op::CmpLtReal
            | Op::CmpLeReal
            | Op::CmpGtReal
            | Op::CmpGeReal => BytecodeType::Bool,
            Op::StringLen | Op::StringIndex | Op::ArrayLen => BytecodeType::Long,

            // An address points into a frame, an object or a static block: never something to follow
            Op::FieldAddr | Op::StaticAddr | Op::ArrayAddr | Op::Alloca => BytecodeType::Long,
            _ if ip.r#type.kind == BytecodeTypeKind::Struct => BytecodeType::Pointer,
            _ => ip.r#type.clone(),
        }
    }

    // What an operand is: a number of some width, a real, or a reference
    fn type_of(&self, operand: &BytecodeOperand) -> BytecodeType {
        match operand.kind() {
            OperandKind::Parameter if self.address_parameters.contains(&operand.index()) => BytecodeType::Long,
            OperandKind::Parameter if (operand.index() as usize) < self.parameter_types.len() => {
                let kept = &self.parameter_types[operand.index() as usize];
                if kept.kind == BytecodeTypeKind::Struct {
                    BytecodeType::Pointer
                } else {
                    kept.clone()
                }
            }
            OperandKind::Register => self.register_types.get(&operand.index()).cloned().unwrap_or_default(),
            OperandKind::Slot => self.slot_types.get(&operand.index()).cloned().unwrap_or_default(),
            OperandKind::ImmediateReal => BytecodeType::Double,
            _ => BytecodeType::Long,
        }
    }

    // A string constant's word: the string made once for the module, never collected
    fn text(&mut self, text: &str) -> i32 {
        let made = match self.strings.get(text) {
            Some(&made) => made,
            None => {
                let made = unsafe { ForgeStrings::constant(self.module, text) } as u64;
                self.strings.insert(text.to_string(), made);
                made
            }
        };
        self.constant(made)
    }

    // The compare-and-branch handler for a compare
    fn branch_for(op: Op) -> Option<Named> {
        Some(match op {
            Op::CmpLt => h!(ForgeOps::branch_int::<LtI>),
            Op::CmpLe => h!(ForgeOps::branch_int::<LeI>),
            Op::CmpGt => h!(ForgeOps::branch_int::<GtI>),
            Op::CmpGe => h!(ForgeOps::branch_int::<GeI>),
            Op::CmpEq => h!(ForgeOps::branch_int::<EqI>),
            Op::CmpNe => h!(ForgeOps::branch_int::<NeI>),
            Op::CmpLtReal => h!(ForgeOps::branch_real::<LtR>),
            Op::CmpLeReal => h!(ForgeOps::branch_real::<LeR>),
            Op::CmpGtReal => h!(ForgeOps::branch_real::<GtR>),
            Op::CmpGeReal => h!(ForgeOps::branch_real::<GeR>),
            Op::CmpEqReal => h!(ForgeOps::branch_real::<EqR>),
            Op::CmpNeReal => h!(ForgeOps::branch_real::<NeR>),
            _ => return None,
        })
    }

    // Whether an operand reads what an instruction wrote
    fn reads(operand: &BytecodeOperand, writer: &BytecodeInstruction) -> bool {
        if writer.result_is_slot {
            operand.kind() == OperandKind::Slot && operand.index() == writer.result
        } else {
            operand.kind() == OperandKind::Register && operand.index() == writer.result
        }
    }

    fn reads_of(&self, writer: &BytecodeInstruction) -> i32 {
        if writer.result_is_slot {
            self.slot_reads.get(&writer.result).copied().unwrap_or(0)
        } else {
            self.register_reads.get(&writer.result).copied().unwrap_or(0)
        }
    }

    // A read bypassed on one edge may still run after real work on the other
    // edge. Only discard a register when its defining block owns every read.
    fn read_outside_block(&self, register: i32, owner: &BlockRef) -> bool {
        self.read_sites.get(&(OperandKind::Register, register))
            .is_some_and(|sites| sites.iter().any(|(block, _)| block != owner))
    }

    // A compare whose result only decides a branch, lowered as one compare-and-branch. Answers how
    // many bytecode instructions it took (0: none, lowered one at a time).
    //
    //   1. `c = cmp a, b; br.if c, T, F` with c read nowhere else.
    //   2. `local = cmp a, b; br B` where B starts `br.if local, T, F` and nothing else reads local:
    //      the right-hand side of a `&&`.
    //   3. `c = cmp a, b; store c -> local; br.if c, T, F` where F starts `br.if local, T2, F2`,
    //      T ends as in 2 into F's local, and nothing else reads either: the left-hand side of a
    //      `&&`. False skips straight to F2; true runs T, which decides for itself.
    fn fuse(&mut self, code: &[BytecodeInstruction], i: usize) -> i32 {
        if self.dynamic_unbox(code, i) || self.array_field(code, i) || self.bitwise_chain(code, i) || self.chain(code, i) || self.field_through(code, i) {
            return 2;
        }

        let ip = &code[i];
        let Some(branch) = Self::branch_for(ip.op) else {
            return 0;
        };

        if !ip.has_result() || ip.args().len() < 2 || i + 1 >= code.len() {
            return 0;
        }
        let this = self.current.clone().expect("a block being lowered");
        if !ip.result_is_slot && self.read_outside_block(ip.result, &this) {
            return 0;
        }

        let a0 = self.word(&ip.args()[0]);
        let a1 = self.word(&ip.args()[1]);
        if a0 < 0 || a1 < 0 {
            return 0;
        }

        // What the compare decides: its result, and a bool local it is copied into first
        let result = if ip.result_is_slot { (OperandKind::Slot, ip.result) } else { (OperandKind::Register, ip.result) };
        if ip.result_is_slot && ip.result_slot_width != 1 {
            return 0;
        }

        let mut consumed: HashSet<(BlockRef, i32)> = HashSet::new();
        let mut skipped: HashSet<(OperandKind, i32)> = HashSet::new();
        skipped.insert(result);
        let mut at = i + 1;
        let mut copied_to: Option<i32> = None;
        let copy = &code[at];
        if copy.op == Op::Store
            && copy.r#type.kind == BytecodeTypeKind::I1
            && Self::reads(&copy.args()[0], ip)
            && copy.args()[1].kind() == OperandKind::Register
            && at + 1 < code.len()
        {
            if let Some(&local) = self.slot_of_register.get(&copy.args()[1].index()) {
                copied_to = Some(local);
                skipped.insert((OperandKind::Slot, local));
                consumed.insert((this.clone(), at as i32));
                at += 1;
            }
        }

        let last = &code[at];
        let (when_true, when_false) = if last.op == Op::BrIf && Self::reads(&last.args()[0], ip) {
            consumed.insert((this.clone(), at as i32));
            (last.args()[1].block(), last.args()[2].block())
        } else if last.op == Op::Br && ip.result_is_slot {
            (last.args()[0].block(), last.args()[0].block())
        } else {
            return 0;
        };

        let when_true = self.thread(when_true, Self::known(result, copied_to, true), &mut consumed, &mut skipped);
        let when_false = self.thread(when_false, Self::known(result, copied_to, false), &mut consumed, &mut skipped);
        let (Some(when_true), Some(when_false)) = (when_true, when_false) else {
            return 0;
        };

        // Every read of every value left unwritten has to have been one of those followed
        for value in skipped.iter() {
            if let Some(sites) = self.read_sites.get(value) {
                if !sites.is_subset(&consumed) {
                    return 0;
                }
            }
        }

        // And a block followed through is still run when it is come to another way: a loop's header
        // when the loop goes round again. Coming to it from a block that does not write the locals
        // left unwritten, it would read what they held before, which was never written.
        let mut passed: HashSet<BlockRef> = consumed.iter().map(|(block, _)| block.clone()).collect();
        passed.remove(&this);
        for block in passed.iter() {
            let Some(sources) = self.predecessors.get(block) else { continue };
            for from in sources.iter() {
                if *from == this || passed.contains(from) {
                    continue;
                }
                for &(kind, index) in skipped.iter() {
                    if kind == OperandKind::Slot && !self.writes_slot(from, index) {
                        return 0;
                    }
                }
            }
        }

        let mut handler = branch.0;
        let mut carried = 0;
        let args = ip.args().to_vec();
        if self.carry(&mut handler, &args, a0, a1, &mut carried) {
            self.emit_carrying(handler, 0, a0, carried, Some(when_true), Some(when_false), &format!("test {:?}", ip.op));
        } else {
            self.emit_named(handler, format!("test {:?}", ip.op), 0, a0, a1, Some(when_true), Some(when_false), 0);
        }

        (at - i + 1) as i32
    }

    // Whether a block writes a local: a store through its address, or an instruction writing it straight
    fn writes_slot(&self, block: &BlockRef, slot: i32) -> bool {
        Self::code_of(block).iter().any(|ip| {
            (ip.has_result() && ip.result_is_slot && ip.result == slot)
                || (ip.op == Op::Store
                    && ip.args().len() == 2
                    && ip.args()[1].kind() == OperandKind::Register
                    && self.slot_of_register.get(&ip.args()[1].index()) == Some(&slot))
        })
    }

    fn known(result: (OperandKind, i32), copied_to: Option<i32>, value: bool) -> HashMap<(OperandKind, i32), bool> {
        let mut known = HashMap::new();
        known.insert(result, value);
        if let Some(local) = copied_to {
            known.insert((OperandKind::Slot, local), value);
        }

        known
    }

    // Where a branch on a known bool really ends up: through blocks that only pass that bool along
    // (load it, copy it into another bool local, branch on it, or jump), to the first block that
    // does something else. Null when the walk stops in the middle of a block.
    fn thread(
        &self,
        start: Option<BlockRef>,
        mut known: HashMap<(OperandKind, i32), bool>,
        consumed: &mut HashSet<(BlockRef, i32)>,
        skipped: &mut HashSet<(OperandKind, i32)>,
    ) -> Option<BlockRef> {
        let mut block = start;
        let mut steps = 0;
        while let Some(current) = block.clone() {
            if steps >= 32 {
                break;
            }

            steps += 1;
            let code = Self::code_of(&current);
            let mut reads: Vec<(BlockRef, i32)> = Vec::new();
            let mut writes: Vec<(OperandKind, i32)> = Vec::new();
            let mut learned = known.clone();
            let mut next: Option<BlockRef> = None;
            let mut passed = false;
            let mut k = 0;
            while k < code.len() && !passed {
                let ip = &code[k];
                if ip.op == Op::Load
                    && ip.r#type.kind == BytecodeTypeKind::I1
                    && ip.has_result()
                    && !ip.result_is_slot
                    && ip.args()[0].kind() == OperandKind::Register
                {
                    if let Some(&from) = self.slot_of_register.get(&ip.args()[0].index()) {
                        if let Some(&loaded) = learned.get(&(OperandKind::Slot, from)) {
                            if self.read_outside_block(ip.result, &current) {
                                return None;
                            }
                            learned.insert((OperandKind::Register, ip.result), loaded);
                            writes.push((OperandKind::Register, ip.result));
                            reads.push((current.clone(), k as i32));
                            k += 1;
                            continue;
                        }
                    }
                }

                if ip.op == Op::Store && ip.r#type.kind == BytecodeTypeKind::I1 && ip.args()[1].kind() == OperandKind::Register {
                    if let (Some(stored), Some(&to)) = (self.value_of(&ip.args()[0], &learned), self.slot_of_register.get(&ip.args()[1].index())) {
                        learned.insert((OperandKind::Slot, to), stored);
                        writes.push((OperandKind::Slot, to));
                        reads.push((current.clone(), k as i32));
                        k += 1;
                        continue;
                    }
                }

                if ip.op == Op::BrIf {
                    if let Some(decided) = self.value_of(&ip.args()[0], &learned) {
                        reads.push((current.clone(), k as i32));
                        next = if decided { ip.args()[1].block() } else { ip.args()[2].block() };
                        passed = true;
                        k += 1;
                        continue;
                    }
                }

                if ip.op == Op::Br {
                    next = ip.args()[0].block();
                    passed = true;
                    k += 1;
                    continue;
                }

                break;
            }

            if !passed {
                // Lands here: only at its start, with nothing of it skipped
                return if reads.is_empty() && writes.is_empty() { Some(current) } else { None };
            }

            consumed.extend(reads);
            skipped.extend(writes);
            known = learned;
            block = next;
        }

        None
    }

    fn value_of(&self, operand: &BytecodeOperand, known: &HashMap<(OperandKind, i32), bool>) -> Option<bool> {
        match operand.kind() {
            OperandKind::Register if !self.slot_of_register.contains_key(&operand.index()) => {
                known.get(&(OperandKind::Register, operand.index())).copied()
            }
            OperandKind::Slot => known.get(&(OperandKind::Slot, operand.index())).copied(),
            _ => None,
        }
    }

    // `a = &obj.field; load a` (or `store v, a`), a read nowhere else: the field read (or written) as
    // a field. A closure reads what it captured this way, and a compound assignment writes this way.
    fn field_through(&mut self, code: &[BytecodeInstruction], i: usize) -> bool {
        let address = &code[i];
        if address.op != Op::FieldAddr || i + 1 >= code.len() || !address.has_result() || address.result_is_slot || self.reads_of(address) != 1 {
            return false;
        }

        let Some(word) = Self::field_word(address) else {
            return false;
        };

        if address.args().is_empty() || self.frame_struct_of(&address.args()[0]).is_some() {
            return false;
        }

        let Some(field) = bridge::field_symbol(address.symbol.as_ref()) else {
            return false;
        };

        let target = self.word(&address.args()[0]);
        let used = &code[i + 1];
        if target < 0 || used.unwind != address.unwind || self.used_elsewhere(address, used) {
            return false;
        }

        if used.op == Op::Load && used.args().len() == 1 && Self::reads(&used.args()[0], address) {
            let (mut width, mut is_float) = (0, false);
            let to = self.destination(used, &mut width, &mut is_float);
            if used.r#type.is_float() {
                if used.result_is_slot && !is_float {
                    return false;
                }

                let handler = if width == 4 && is_float {
                    h!(ForgeOps::load_field_real::<Single32>)
                } else {
                    h!(ForgeOps::load_field_real::<Double64>)
                };
                self.emit(handler, to, target, word, None, None, 0);
            } else {
                if is_float || used.r#type.kind == BytecodeTypeKind::Struct {
                    return false;
                }

                let handler = match width {
                    4 => h!(ForgeOps::load_field::<Int32Wide>),
                    1 => h!(ForgeOps::load_field::<ByteWide>),
                    _ => h!(ForgeOps::load_field::<Whole>),
                };
                self.emit(handler, to, target, word, None, None, 0);
            }
        } else if used.op == Op::Store && used.args().len() == 2 && Self::reads(&used.args()[1], address) {
            let value = self.word(&used.args()[0]);
            if value < 0 {
                return false;
            }

            let store: Option<Named> = match used.r#type.kind {
                BytecodeTypeKind::I32 => Some(h!(ForgeOps::store_field::<Int32Wide>)),
                BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::store_field::<ByteWide>)),
                BytecodeTypeKind::F32 => Some(h!(ForgeOps::store_field_real::<Single32>)),
                BytecodeTypeKind::I64 | BytecodeTypeKind::F64 | BytecodeTypeKind::Ptr => Some(h!(ForgeOps::store_field::<Whole>)),
                _ => None,
            };
            let Some(store) = store else {
                return false;
            };

            self.emit(store, 0, target, word, None, None, value);
        } else {
            return false;
        }

        // The same fault the address would have raised, and to the same catch
        let last = self.code.len() - 1;
        self.code[last].instruction.table = ForgeExceptions::name(field.name()) as isize as *mut i64;
        if let Some(landing) = address.unwind.clone() {
            self.code[last].not_taken = Some(landing);
        }

        true
    }

    // Whether anything but this one instruction names a register: read counts leave out a store's
    // address, and an address a later store writes through must still be made
    fn used_elsewhere(&self, writer: &BytecodeInstruction, only: &BytecodeInstruction) -> bool {
        for code in self.codes.iter() {
            for ip in code.iter() {
                if std::ptr::eq(ip, only) || std::ptr::eq(ip, writer) {
                    continue;
                }

                for operand in ip.args().iter() {
                    if Self::reads(operand, writer) {
                        return true;
                    }
                }
            }
        }

        false
    }

    // Keep the original pair for dynamic fallbacks; a declared primitive field skips its box
    // and the unbox at runtime. The receiver/name cache and all other dynamic behavior stay shared.
    fn dynamic_unbox(&mut self, code: &[BytecodeInstruction], i: usize) -> bool {
        let get = &code[i];
        if get.op != Op::DynamicGet
            || i + 1 >= code.len()
            || !get.has_result()
            || get.result_is_slot
            || get.args().len() != 1
            || !get.site_target.as_ref().is_some_and(|t| t.downcast_ref::<String>().is_some())
            || self.reads_of(get) != 1
        {
            return false;
        }

        let unbox = &code[i + 1];
        if unbox.op != Op::Unbox
            || !unbox.has_result()
            || !unbox.r#type.is_numeric()
            || unbox.args().len() != 1
            || !Self::reads(&unbox.args()[0], get)
            || unbox.unwind != get.unwind
            || self.used_elsewhere(get, unbox)
        {
            return false;
        }

        let target = self.word(&get.args()[0]);
        if target < 0 {
            return false;
        }

        let (mut boxed_width, mut boxed_float) = (0, false);
        let boxed = self.destination(get, &mut boxed_width, &mut boxed_float);
        if boxed_float {
            return false;
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(unbox, &mut width, &mut is_float);
        let read: ForgeHandler = if is_float {
            ForgeDynamic::get_unboxed::<Whole>
        } else {
            match width {
                4 => ForgeDynamic::get_unboxed::<Int32Wide>,
                1 => ForgeDynamic::get_unboxed::<ByteWide>,
                _ => ForgeDynamic::get_unboxed::<Whole>,
            }
        };
        self.emit_named(read, format!("dynamic field unboxed {}", unbox.r#type), boxed, target, 0, None, None, 0);
        self.name_dynamic(get);
        let first = self.code.len() - 1;
        self.code[first].not_taken = get.unwind.clone();
        let handler = if is_float {
            h!(ForgeCasts::unbox::<Whole>)
        } else {
            match width {
                4 => h!(ForgeCasts::unbox::<Int32Wide>),
                1 => h!(ForgeCasts::unbox::<ByteWide>),
                _ => h!(ForgeCasts::unbox::<Whole>),
            }
        };
        let d = if unbox.declared_type.as_ref().map(|t| t.kind()) == Some(TypeKind::Char) {
            ForgeCasts::CHAR_TAG
        } else {
            unbox.r#type.kind as i32
        };
        self.emit(handler, to, boxed, unbox.int_constant as i32, None, None, d);
        let second = self.code.len() - 1;
        self.code[second].not_taken = unbox.unwind.clone();
        true
    }

    // `element = array[index]; value = element.field`: keep the object pointer inside one
    // handler. Both original checks still run, in order, and report through the same catch edge.
    fn array_field(&mut self, code: &[BytecodeInstruction], i: usize) -> bool {
        let element = &code[i];
        if element.op != Op::ArrayLoad
            || i + 1 >= code.len()
            || !element.has_result()
            || element.result_is_slot
            || !matches!(element.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
            || element.args().len() != 2
            || self.reads_of(element) != 1
        {
            return false;
        }

        let field = &code[i + 1];
        if field.op != Op::FieldLoad
            || !field.has_result()
            || !field.r#type.is_numeric()
            || field.args().len() != 1
            || !Self::reads(&field.args()[0], element)
            || field.unwind != element.unwind
        {
            return false;
        }

        let Some(word) = Self::field_word(field) else {
            return false;
        };
        let Some(symbol) = bridge::field_symbol(field.symbol.as_ref()) else {
            return false;
        };
        if self.used_elsewhere(element, field) {
            return false;
        }

        let array = self.word(&element.args()[0]);
        let index = self.word(&element.args()[1]);
        if array < 0 || index < 0 {
            return false;
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(field, &mut width, &mut is_float);
        let handler: ForgeHandler = if field.r#type.is_float() {
            if field.result_is_slot && !is_float {
                return false;
            }

            if width == 4 && is_float {
                ForgeArrayFields::load_real::<Single32>
            } else {
                ForgeArrayFields::load_real::<Double64>
            }
        } else {
            if is_float {
                return false;
            }

            match width {
                4 => ForgeArrayFields::load::<Int32Wide>,
                1 => ForgeArrayFields::load::<ByteWide>,
                _ => ForgeArrayFields::load::<Whole>,
            }
        };
        self.emit_named(handler, format!("array field {}", field.r#type), to, array, index, None, None, word);
        let made = self.code.len() - 1;
        self.code[made].instruction.table = ForgeExceptions::name(symbol.name()) as isize as *mut i64;
        self.code[made].not_taken = element.unwind.clone();
        true
    }

    // The measured mask-search and sorting loops repeatedly execute these pairs. Keep the set
    // bounded instead of multiplying every binary operation into every possible superinstruction.
    fn bitwise_chain(&mut self, code: &[BytecodeInstruction], i: usize) -> bool {
        let first = &code[i];
        if i + 1 >= code.len()
            || !first.has_result()
            || first.result_is_slot
            || self.reads_of(first) != 1
            || !matches!(first.r#type.kind, BytecodeTypeKind::I32 | BytecodeTypeKind::I64)
        {
            return false;
        }

        let second = &code[i + 1];
        if second.r#type != first.r#type || second.args().len() != 2 || first.unwind != second.unwind {
            return false;
        }

        let left = Self::reads(&second.args()[0], first);
        let right = !left && Self::reads(&second.args()[1], first);
        if !left && !right {
            return false;
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(second, &mut width, &mut is_float);
        if is_float || width != first.r#type.width() {
            return false;
        }

        let other = self.word(&second.args()[if left { 1 } else { 0 }]);
        if other < 0 || first.args().is_empty() {
            return false;
        }

        let b = self.word(&first.args()[0]);
        if b < 0 {
            return false;
        }

        let name = format!("bitwise {:?}->{:?}", first.op, second.op);
        if matches!(first.op, Op::Neg | Op::Not) && second.op == Op::And && first.args().len() == 1 {
            let handler: ForgeHandler = match (first.op, width) {
                (Op::Neg, 4) => ForgeBitwise::and_neg::<Int32Wide>,
                (Op::Neg, _) => ForgeBitwise::and_neg::<Whole>,
                (Op::Not, 4) => ForgeBitwise::and_not::<Int32Wide>,
                _ => ForgeBitwise::and_not::<Whole>,
            };
            self.emit_named(handler, name, to, b, other, None, None, 0);
            return true;
        }

        if first.args().len() != 2 {
            return false;
        }

        let c = self.word(&first.args()[1]);
        if c < 0 {
            return false;
        }

        let wide = width == 4;
        let handler = match (first.op, second.op) {
            (Op::Or, Op::Or) => Self::int_chain2::<OrI, OrI>(left, width),
            (Op::Or, Op::Shl) if wide => Self::int_chain2::<OrI, Shl32>(left, width),
            (Op::Or, Op::Shl) => Self::int_chain2::<OrI, ShlI>(left, width),
            (Op::Or, Op::Shr) if wide => Self::int_chain2::<OrI, Shr32>(left, width),
            (Op::Or, Op::Shr) => Self::int_chain2::<OrI, ShrI>(left, width),
            (Op::Or, Op::Ushr) if wide => Self::int_chain2::<OrI, Ushr32>(left, width),
            (Op::Or, Op::Ushr) => Self::int_chain2::<OrI, UshrI>(left, width),
            (Op::Shr, Op::Xor) if wide => Self::int_chain2::<Shr32, XorI>(left, width),
            (Op::Shr, Op::Xor) => Self::int_chain2::<ShrI, XorI>(left, width),
            (Op::Ushr, Op::Xor) if wide => Self::int_chain2::<Ushr32, XorI>(left, width),
            (Op::Ushr, Op::Xor) => Self::int_chain2::<UshrI, XorI>(left, width),
            _ => return false,
        };
        self.emit_named(handler, name, to, b, c, None, None, other);
        true
    }

    // `t = a op1 b; x = t op2 c` (or `c op2 t`), t a register read nowhere else: one instruction
    fn chain(&mut self, code: &[BytecodeInstruction], i: usize) -> bool {
        let first = &code[i];
        if i + 1 >= code.len() || !first.has_result() || first.result_is_slot || first.args().len() < 2 || self.reads_of(first) != 1 {
            return false;
        }

        let second = &code[i + 1];
        let real = Self::is_real_op(first.op);
        if real != Self::is_real_op(second.op) || (!real && (!Self::is_int_op(first.op) || !Self::is_int_op(second.op))) || second.args().len() < 2 {
            return false;
        }

        let left = Self::reads(&second.args()[0], first);
        let right = !left && Self::reads(&second.args()[1], first);
        let b = self.word(&first.args()[0]);
        let c = self.word(&first.args()[1]);
        let other = self.word(&second.args()[if left { 1 } else { 0 }]);
        if (!left && !right) || b < 0 || c < 0 || other < 0 {
            return false;
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(second, &mut width, &mut is_float);
        let handler = if real {
            if second.result_is_slot && !is_float {
                return false;
            }

            Self::real_chain(first.op, second.op, left, width == 4)
        } else {
            if is_float {
                return false;
            }

            Self::int_chain(first.op, second.op, left, width)
        };
        let Some(handler) = handler else {
            return false;
        };

        self.emit_named(handler, format!("chain {:?}->{:?}", first.op, second.op), to, b, c, None, None, other);
        true
    }

    fn is_real_op(op: Op) -> bool {
        matches!(op, Op::AddReal | Op::SubReal | Op::MulReal | Op::DivReal | Op::RemReal)
    }

    fn is_int_op(op: Op) -> bool {
        matches!(op, Op::Add | Op::Sub | Op::Mul)
    }

    fn real_chain(first: Op, second: Op, left: bool, single: bool) -> Option<ForgeHandler> {
        match first {
            Op::AddReal => Self::real_chain1::<AddR>(second, left, single),
            Op::SubReal => Self::real_chain1::<SubR>(second, left, single),
            Op::MulReal => Self::real_chain1::<MulR>(second, left, single),
            Op::DivReal => Self::real_chain1::<DivR>(second, left, single),
            Op::RemReal => Self::real_chain1::<RemR>(second, left, single),
            _ => None,
        }
    }

    // The C#'s RealChain<TFirst>
    fn real_chain1<TFirst: IRealOp + 'static>(second: Op, left: bool, single: bool) -> Option<ForgeHandler> {
        match second {
            Op::AddReal => Some(Self::real_chain2::<TFirst, AddR>(left, single)),
            Op::SubReal => Some(Self::real_chain2::<TFirst, SubR>(left, single)),
            Op::MulReal => Some(Self::real_chain2::<TFirst, MulR>(left, single)),
            Op::DivReal => Some(Self::real_chain2::<TFirst, DivR>(left, single)),
            Op::RemReal => Some(Self::real_chain2::<TFirst, RemR>(left, single)),
            _ => None,
        }
    }

    // The C#'s RealChain<TFirst, TSecond>
    fn real_chain2<TFirst: IRealOp + 'static, TSecond: IRealOp + 'static>(left: bool, single: bool) -> ForgeHandler {
        match (left, single) {
            (true, false) => ForgeOps::real_left::<TFirst, TSecond, Double64>,
            (true, true) => ForgeOps::real_left::<TFirst, TSecond, Single32>,
            (false, false) => ForgeOps::real_right::<TFirst, TSecond, Double64>,
            (false, true) => ForgeOps::real_right::<TFirst, TSecond, Single32>,
        }
    }

    fn int_chain(first: Op, second: Op, left: bool, width: i32) -> Option<ForgeHandler> {
        match first {
            Op::Add => Self::int_chain1::<AddI>(second, left, width),
            Op::Sub => Self::int_chain1::<SubI>(second, left, width),
            Op::Mul => Self::int_chain1::<MulI>(second, left, width),
            _ => None,
        }
    }

    // The C#'s IntChain<TFirst>
    fn int_chain1<TFirst: IIntOp + 'static>(second: Op, left: bool, width: i32) -> Option<ForgeHandler> {
        match second {
            Op::Add => Some(Self::int_chain2::<TFirst, AddI>(left, width)),
            Op::Sub => Some(Self::int_chain2::<TFirst, SubI>(left, width)),
            Op::Mul => Some(Self::int_chain2::<TFirst, MulI>(left, width)),
            _ => None,
        }
    }

    // The C#'s IntChain<TFirst, TSecond>
    fn int_chain2<TFirst: IIntOp + 'static, TSecond: IIntOp + 'static>(left: bool, width: i32) -> ForgeHandler {
        match (left, width) {
            (true, 4) => ForgeOps::int_left::<TFirst, TSecond, Int32Wide>,
            (true, 1) => ForgeOps::int_left::<TFirst, TSecond, ByteWide>,
            (true, _) => ForgeOps::int_left::<TFirst, TSecond, Whole>,
            (false, 4) => ForgeOps::int_right::<TFirst, TSecond, Int32Wide>,
            (false, 1) => ForgeOps::int_right::<TFirst, TSecond, ByteWide>,
            (false, _) => ForgeOps::int_right::<TFirst, TSecond, Whole>,
        }
    }

    // Fold single-use string expressions before counting reads and allocating register words.
    // The private copy reads each operand at the final join. Two arithmetic results that previously
    // shared a scratch word may now both be live there. Integer masks come only from this pass.
    fn prepare_string_joins(&mut self, registers: usize) -> HashMap<(usize, usize), u32> {
        let mut reads = vec![0u8; registers];
        for ip in self.codes.iter().flat_map(|code| code.iter()) {
            for arg in ip.args() {
                if arg.kind() == OperandKind::Register {
                    let n = &mut reads[arg.index() as usize];
                    *n = n.saturating_add(1);
                }
            }
        }

        let mut masks = HashMap::new();
        let mut sources = HashMap::new();
        for (block, code) in self.codes.iter_mut().enumerate() {
            let mut plans = HashMap::new();
            let mut removed = HashSet::new();
            let mut start = 0;
            for (i, ip) in code.iter().enumerate() {
                if i + 1 < code.len() && Self::can_delay_through(ip) {
                    if matches!(ip.op, Op::StringConcat | Op::StringOf) && reads[ip.result as usize] == 1 {
                        sources.insert(ip.result, i);
                    }
                    continue;
                }

                // Work backwards from each final result. It can write a local, even one of its inputs.
                if !sources.is_empty() {
                    for at in (start + 1..=i).rev() {
                        let result = &code[at];
                        if result.op != Op::StringConcat || result.unwind.is_some() || removed.contains(&at) || result.args().len() != 2 {
                            continue;
                        }
                        if !result.args().iter().any(|arg| arg.kind() == OperandKind::Register && sources.contains_key(&arg.index())) {
                            continue;
                        }
                        let mut plan = StringJoin { pieces: Vec::new(), integers: 0, remaining: u32::BITS - 2 };
                        for arg in result.args() {
                            plan.append(arg, code, &sources, &mut removed);
                        }
                        plans.insert(at, plan);
                    }
                    sources.clear();
                }
                start = i + 1;
            }

            if plans.is_empty() {
                continue;
            }
            let mut kept = Vec::with_capacity(code.len() - removed.len());
            for (at, ip) in code.iter().enumerate() {
                if removed.contains(&at) {
                    continue;
                }
                let mut lowered = ip.clone();
                if let Some(plan) = plans.remove(&at) {
                    masks.insert((block, kept.len()), plan.integers);
                    lowered.args = plan.pieces.into();
                }
                kept.push(lowered);
            }
            *code = kept.into();
        }
        masks
    }

    // Moving a slot read past writes, calls or a possible fault could change its value.
    // Enum and character formatting also uses integer storage, so check the declared type.
    fn can_delay_through(ip: &BytecodeInstruction) -> bool {
        if !ip.has_result() || ip.result_is_slot || ip.unwind.is_some() {
            return false;
        }
        match ip.op {
            Op::ConstString | Op::ConstNull | Op::ConstBool | Op::ConstInt | Op::ConstFloat
            | Op::Add | Op::Sub | Op::Mul | Op::Neg | Op::And | Op::Or | Op::Xor | Op::Not | Op::Shl | Op::Shr | Op::Ushr => true,
            Op::Div | Op::Rem => ip.args().get(1).is_some_and(|arg| arg.kind() == OperandKind::Immediate && arg.constant() > 0),
            Op::StringConcat => ip.args().len() == 2,
            Op::StringOf => ip.args().len() == 1 && matches!(
                (ip.r#type.kind, ip.declared_type.as_ref().map(|t| t.kind())),
                (BytecodeTypeKind::I8, Some(TypeKind::Byte))
                    | (BytecodeTypeKind::I32, Some(TypeKind::Int))
                    | (BytecodeTypeKind::I64, Some(TypeKind::Long))
            ),
            _ => false,
        }
    }

    // Strings are frame words. A complemented word tells the handler to format a signed integer.
    fn concat_many(&mut self, ip: &BytecodeInstruction, integers: u32) -> bool {
        let count = ip.args().len() as i32;
        let table = self.module.allocate(count * 4) as *mut i32;
        for (i, arg) in ip.args().iter().enumerate() {
            let word = self.word(arg);
            if word < 0 {
                return false;
            }
            unsafe { *table.add(i) = if integers & (1 << i) != 0 { !word } else { word } };
        }
        if !self.strings_op(h!(ForgeStringOps::concat_many), ip, count, 0, 0) {
            return false;
        }
        self.code.last_mut().unwrap().instruction.table = table.cast();
        true
    }

    // A string instruction: its result a word, its operands words (B, C, D)
    fn strings_op(&mut self, handler: Named, ip: &BytecodeInstruction, b: i32, c: i32, d: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if b < 0 || c < 0 || d < 0 || is_float {
            return false;
        }

        self.emit(handler, to, b, c, None, None, d);
        true
    }

    // A value as text (StringOf), by what it is: an enum's member name, true or false, a char, a
    // real as the language prints one, a number, or a string as itself ("null" for none)
    fn text_of_value(&mut self, ip: &BytecodeInstruction, from: i32) -> bool {
        if from < 0 {
            return false;
        }

        let enumeration = ip.declared_type.as_ref().and_then(|t| t.as_aggregate()).map(|a| a.definition());
        if let Some(enumeration) = enumeration.filter(|e| e.aggregate_kind() == AggregateKind::Enum) {
            let members = bridge::enum_members(&enumeration);
            let table = self.module.allocate(((1 + members.len() * 2) * 8) as i32) as *mut i64;
            unsafe {
                *table = members.len() as i64;
                for i in 0..members.len() {
                    *table.add(1 + i * 2) = members[i].value();
                    *table.add(2 + i * 2) = ForgeStrings::constant(self.module, members[i].name()) as i64;
                }
            }

            if !self.strings_op(h!(ForgeStringOps::of_enum), ip, from, 0, 0) {
                return false;
            }

            let last = self.code.len() - 1;
            self.code[last].instruction.table = table;
            return true;
        }

        let declared = ip.declared_type.as_ref().map(|t| t.kind());
        match ip.r#type.kind {
            BytecodeTypeKind::I1 => {
                let yes = self.text("true");
                let no = self.text("false");
                self.strings_op(h!(ForgeStringOps::of_bool), ip, from, yes, no)
            }
            BytecodeTypeKind::F32 => self.strings_op(h!(ForgeStringOps::of_single), ip, from, 0, 0),
            BytecodeTypeKind::F64 => self.strings_op(h!(ForgeStringOps::of_real), ip, from, 0, 0),
            BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::I64 => {
                if declared == Some(TypeKind::Char) {
                    self.strings_op(h!(ForgeStringOps::of_char), ip, from, 0, 0)
                } else {
                    self.strings_op(h!(ForgeStringOps::of_long), ip, from, 0, 0)
                }
            }
            BytecodeTypeKind::Ptr if declared == Some(TypeKind::String) => {
                let none = self.text("null");
                self.strings_op(h!(ForgeStringOps::of_string), ip, from, none, 0)
            }
            _ => self.text_of_reference(ip, from),
        }
    }

    // An object's text: its class's own ToString when it has one (called, and the next instruction
    // skipped), else what the interpreter's Describe writes
    fn text_of_reference(&mut self, ip: &BytecodeInstruction, from: i32) -> bool {
        let mut count = 0;
        let own = self.module.to_string_table(&mut count);
        if !self.lower_site(ip, std::ptr::null_mut(), own, count, &BytecodeType::Pointer, "toString") {
            return false;
        }

        let last = self.code.len() - 1;
        self.code[last].instruction.handler = ForgeOps::text_override;
        self.code[last].name = "own ToString".to_string();
        self.strings_op(h!(ForgeJSONObjects::describe), ip, from, 0, 0)
    }

    // A method the runtime implements: the string ones, and Equals, GetHashCode and ToString
    fn lower_intrinsic(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol) -> bool {
        // An invoke's edges are not arguments: it goes on to its continue block after
        let all = ip.args();
        let args: Vec<BytecodeOperand> = if ip.op == Op::Invoke { all[..all.len() - 2].to_vec() } else { all.to_vec() };
        if ip.op == Op::Invoke {
            let before = self.code.len();
            if !self.lower_intrinsic_with(ip, method, &args) {
                return false;
            }

            let catch = all[all.len() - 1].block();
            for k in before..self.code.len() {
                if self.code[k].not_taken.is_none() {
                    self.code[k].not_taken = catch.clone();
                }
            }

            self.emit(h!(ForgeOps::jump), 0, 0, 0, all[all.len() - 2].block(), None, 0);
            return true;
        }

        self.lower_intrinsic_with(ip, method, &args)
    }

    // The C#'s LowerIntrinsic(ip, method, args)
    fn lower_intrinsic_with(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol, args: &[BytecodeOperand]) -> bool {
        let b = if !args.is_empty() { self.word(&args[0]) } else { 0 };
        let mut c = if args.len() > 1 { self.word(&args[1]) } else { 0 };
        let mut d = if args.len() > 2 { self.word(&args[2]) } else { 0 };

        // Math's externs, by name and signature: its overloads share names
        if method.intrinsic() == Intrinsic::None && self.lower_math(ip, method, args) {
            return true;
        }

        let mut host = None;
        if method.intrinsic() == Intrinsic::None && ForgeLibrary::find(method, &mut host) {
            // The library's own work, run natively; a real lands only in a real local, a double only in
            // one of its width (a float word holds the double it widens to)
            let host = host.expect("the library's handler");
            let returns = method.return_type().kind();
            let real = matches!(returns, TypeKind::Double | TypeKind::Float);
            let single = returns == TypeKind::Float;
            let (mut width, mut is_float) = (0, false);
            let to = self.destination(ip, &mut width, &mut is_float);
            if b < 0 || c < 0 || d < 0 || (ip.result_is_slot && (is_float != real || (real && !single && width != 8))) {
                return self.fail(format!("a call to {} the core cannot read", method.qualified_name()));
            }

            self.emit_named(host, "host".to_string(), to, b, c, None, None, d);
            if !real && !is_float && width < 8 && ip.result_is_slot {
                self.emit(Self::fit_copy(width), to, to, 0, None, None, 0);
            }

            return true;
        }

        let reference = !args.is_empty() && self.type_of(&args[0]).kind == BytecodeTypeKind::Ptr;
        if method.intrinsic() == Intrinsic::None {
            return self.lower_host_call(ip, method, args);
        }

        let handler: Option<Named> = match method.intrinsic() {
            Intrinsic::ToUpper => Some(h!(ForgeStringOps::to_upper)),
            Intrinsic::ToLower => Some(h!(ForgeStringOps::to_lower)),
            Intrinsic::Trim => Some(h!(ForgeStringOps::trim)),
            Intrinsic::Substring => Some(h!(ForgeStringOps::substring)),
            Intrinsic::IndexOf => Some(h!(ForgeStringOps::index_of)),
            Intrinsic::Contains => Some(h!(ForgeStringOps::contains)),
            Intrinsic::StartsWith => Some(h!(ForgeStringOps::starts_with)),
            Intrinsic::EndsWith => Some(h!(ForgeStringOps::ends_with)),
            Intrinsic::Replace => Some(h!(ForgeStringOps::replace)),
            Intrinsic::Join => Some(h!(ForgeStringOps::join)),
            Intrinsic::Split => Some(h!(ForgeStringOps::split)),
            Intrinsic::CharAt => Some(h!(ForgeStringOps::char_at)),
            Intrinsic::JSONParse => Some(h!(ForgeJSONObjects::parse)),
            Intrinsic::JSONStringify => Some(h!(ForgeJSONObjects::stringify)),
            Intrinsic::ObjectKeys => Some(h!(ForgeDynamic::keys)),
            Intrinsic::GetType => Some(h!(ForgeHandles::of_object)),
            Intrinsic::Equals => {
                if reference {
                    Some(h!(ForgeStringOps::reference_equals))
                } else if args.len() > 1 && self.type_of(&args[1]).kind == BytecodeTypeKind::Ptr {
                    Some(h!(ForgeStringOps::number_equals_box))
                } else {
                    Some(h!(ForgeStringOps::number_equals))
                }
            }
            Intrinsic::GetHashCode => {
                if reference {
                    Some(h!(ForgeStringOps::reference_hash))
                } else {
                    Some(h!(ForgeStringOps::number_hash))
                }
            }
            Intrinsic::CompareTo => {
                if reference {
                    Some(h!(ForgeStringOps::reference_compare))
                } else {
                    Some(h!(ForgeStringOps::number_compare))
                }
            }

            // The interpreter's Describe of a bare number is its bits as an integer, whatever it holds
            Intrinsic::ToString => {
                if reference {
                    Some(h!(ForgeStringOps::to_string_of_reference))
                } else {
                    Some(h!(ForgeStringOps::of_long))
                }
            }
            _ => None,
        };
        let Some(handler) = handler else {
            return self.fail(format!("the intrinsic {:?}", method.intrinsic()));
        };

        if method.intrinsic() == Intrinsic::ToString && reference {
            d = self.text("null");
        }

        if method.intrinsic() == Intrinsic::Substring && args.len() == 2 {
            d = self.constant(i32::MAX as u64);
        }

        // JSON.stringify(value): no keys, no space
        if method.intrinsic() == Intrinsic::JSONStringify && args.len() == 1 {
            c = self.constant(0);
            d = self.constant(0);
        }

        self.strings_op(handler, ip, b, c, d)
    }

    // A call to a function a host binds, found when it runs: the arguments' words and what they hold
    fn lower_host_call(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol, args: &[BytecodeOperand]) -> bool {
        let mut words = vec![0i32; args.len()];
        let mut kinds = vec![0i32; args.len()];
        for k in 0..args.len() {
            words[k] = self.word(&args[k]);
            let kind = self.type_of(&args[k]).kind;
            if words[k] < 0 || kind == BytecodeTypeKind::F32 {
                return self.fail(format!("a call to {} with an argument the core cannot read", method.qualified_name()));
            }

            kinds[k] = if matches!(kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
                ForgeHostCalls::KIND_REFERENCE
            } else {
                ForgeHostCalls::KIND_NUMBER
            };
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        let result = if !ip.has_result() || ip.r#type.kind == BytecodeTypeKind::Void {
            ForgeHostCalls::KIND_NOTHING
        } else if matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
            ForgeHostCalls::KIND_REFERENCE
        } else if ip.r#type.kind == BytecodeTypeKind::F64 {
            ForgeHostCalls::KIND_REAL
        } else {
            ForgeHostCalls::KIND_NUMBER
        };
        if ip.has_result() && (ip.r#type.kind == BytecodeTypeKind::F32 || (is_float && width != 8)) {
            return self.fail(format!("a call to {} giving back a narrow real", method.qualified_name()));
        }

        let declared = ip.declared_type.clone().unwrap_or_else(|| method.return_type());
        let site = ForgeHostCalls::site(self.module.id(), &method.qualified_name(), words, kinds, result, declared);
        self.emit(h!(ForgeHostCalls::call), to, 0, 0, None, None, site);
        if result == ForgeHostCalls::KIND_NUMBER && ip.result_is_slot && width < 8 {
            self.emit(Self::fit_copy(width), to, to, 0, None, None, 0);
        }

        true
    }

    // Whether an operand is an address (somewhere a value lives) rather than a value: a ref or out
    // parameter, a struct method's self, or what field.addr and static.addr make
    fn is_address(&self, operand: &BytecodeOperand) -> bool {
        match operand.kind() {
            OperandKind::Parameter => self.address_parameters.contains(&operand.index()),
            OperandKind::Register => {
                self.slot_of_register.contains_key(&operand.index())
                    || matches!(self.register_ops.get(&operand.index()), Some(Op::FieldAddr | Op::StaticAddr | Op::ArrayAddr))
            }
            _ => false,
        }
    }

    // A store through an address, at the width of what is stored (the slot rules)
    fn store_through(&mut self, ip: &BytecodeInstruction, value: i32, address: i32) -> bool {
        if address < 0 {
            return self.fail("a store through an address the core cannot read");
        }

        let shape = if matches!(ip.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
            FieldShape::full()
        } else {
            Widths::shape_of(&ip.r#type)
        };
        let handler = match (shape.width, shape.is_float) {
            (4, true) => h!(ForgeStructs::store_at_word_real::<Single32>),
            (4, false) => h!(ForgeStructs::store_at_word::<Int32Wide>),
            (1, _) => h!(ForgeStructs::store_at_word::<ByteWide>),
            _ => h!(ForgeStructs::store_at_word::<Whole>),
        };
        self.emit(handler, 0, address, 0, None, None, value);
        true
    }

    // A load through an address, at the width of where it lands
    fn load_through(&mut self, ip: &BytecodeInstruction, address: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if address < 0 {
            return self.fail("a load through an address the core cannot read");
        }

        if ip.r#type.is_float() {
            if ip.result_is_slot && !is_float {
                return false;
            }

            let handler = if width == 4 && is_float {
                h!(ForgeStructs::load_at_real::<Single32>)
            } else {
                h!(ForgeStructs::load_at_real::<Double64>)
            };
            self.emit(handler, to, address, 0, None, None, 0);
        } else {
            if is_float {
                return false;
            }

            let handler = match width {
                4 => h!(ForgeStructs::load_at::<Int32Wide>),
                1 => h!(ForgeStructs::load_at::<ByteWide>),
                _ => h!(ForgeStructs::load_at::<Whole>),
            };
            self.emit(handler, to, address, 0, None, None, 0);
        }

        true
    }

    // A field instruction's Table: the field's name, for "was read through a null"

    // Which struct locals can live in the frame, and where: a struct of plain fields (no struct inside)
    // whose every use is reading or writing a field, copying it whole, passing it to a call (which
    // copies it, or reads it in place for a struct's own method) or returning it (which copies it to
    // the heap). Anything else — boxing it, taking a field's address, keeping it as a value — leaves it
    // on the heap. The blocks go after the slots; the words they take.
    fn find_frame_structs(&mut self, first: i32) -> i32 {
        if self.blocks.is_empty() {
            return 0;
        }

        // The registers calls leave a struct in (a register is written once)
        for code in self.codes.iter() {
            for ip in code.iter() {
                if matches!(ip.op, Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke)
                    && ip.has_result()
                    && !ip.result_is_slot
                    && ip.r#type.kind == BytecodeTypeKind::Struct
                    && !self.slot_of_register.contains_key(&ip.result)
                {
                    self.struct_results.insert(ip.result);
                }
            }
        }

        // A struct's `new` with no constructor after it: a register read once, by the copy into a local
        let mut news: HashMap<i32, TypeSymbol> = HashMap::new();
        let mut reads: HashMap<i32, i32> = HashMap::new();
        let mut copied_into: HashMap<i32, i32> = HashMap::new();
        for code in self.codes.iter() {
            for ip in code.iter() {
                if ip.op == Op::New && ip.has_result() && !ip.result_is_slot && !self.slot_of_register.contains_key(&ip.result) {
                    if let Some(made) = bridge::type_symbol(ip.symbol.as_ref()).filter(|t| t.aggregate_kind() == AggregateKind::Struct) {
                        news.insert(ip.result, made);
                    }
                }

                let args = ip.args();
                for k in 0..args.len() {
                    if args[k].kind() != OperandKind::Register {
                        continue;
                    }

                    *reads.entry(args[k].index()).or_insert(0) += 1;
                    if ip.op == Op::StructStore && k == 1 && args.len() == 2 {
                        if let Some(into) = self.slot_of(&args[0]) {
                            copied_into.insert(args[k].index(), into);
                        }
                    }
                }
            }
        }

        let mut zero_news: HashMap<i32, i32> = HashMap::new();
        for register in news.keys() {
            if reads.get(register).copied().unwrap_or(0) == 1 {
                if let Some(&into) = copied_into.get(register) {
                    zero_news.insert(*register, into);
                }
            }
        }

        let mut candidates: HashMap<i32, TypeSymbol> = HashMap::new();
        for ip in self.codes[0].iter() {
            if ip.op != Op::Alloca {
                break;
            }

            if ip.r#type.kind == BytecodeTypeKind::Struct {
                if let (Some(r#type), Some(&slot)) = (ip.r#type.aggregate.as_ref(), self.slot_of_register.get(&ip.result)) {
                    if !RuntimeLayout::of(r#type).has_struct_fields() {
                        candidates.insert(slot, r#type.clone());
                    }
                }
            }
        }

        if candidates.is_empty() {
            return 0;
        }

        let mut addressed: HashSet<i32> = HashSet::new();
        let mut refused: HashSet<i32> = HashSet::new();
        let mut loaded: HashMap<i32, i32> = HashMap::new();
        for code in self.codes.iter() {
            for ip in code.iter() {
                if ip.op == Op::Alloca {
                    continue;
                }

                let args = ip.args();
                for k in 0..args.len() {
                    let Some(slot) = self.slot_of(&args[k]).filter(|s| candidates.contains_key(s)) else {
                        continue;
                    };

                    match ip.op {
                        Op::FieldLoad | Op::FieldStore if k == 0 => {}

                        // Read whole into a register: the struct's address (it is kept where it can be pointed
                        // at), the register then used only below
                        Op::Load if k == 0 && ip.has_result() && !ip.result_is_slot && !self.slot_of_register.contains_key(&ip.result) => {
                            loaded.insert(ip.result, slot);
                            addressed.insert(slot);
                        }
                        Op::StructStore => {
                            // Field by field when the other side is kept too, or (into a kept one)
                            // a parameter or a call's result; through the struct's address otherwise
                            let other = &args[1 - k];
                            let inline = if k == 0 {
                                self.slot_of(other).is_some_and(|source| candidates.contains_key(&source))
                                    || self.is_struct_parameter(other)
                                    || self.is_struct_result(other)
                                    || (other.kind() == OperandKind::Register && zero_news.contains_key(&other.index()))
                            } else {
                                self.slot_of(other).is_some_and(|into| candidates.contains_key(&into))
                            };
                            if !inline {
                                addressed.insert(slot);
                            }
                        }
                        Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke => {
                            addressed.insert(slot);
                        }

                        // Returned: copied to the heap from where it is (Materialize reads its fields
                        // in place; compiled code hands them back as values)
                        Op::Ret => {}
                        _ => {
                            refused.insert(slot);
                        }
                    }
                }
            }
        }

        // A struct's address read into a register must not outlive the frame: the register is used as the local
        // is (its fields read and written, copied from or into, passed to a call, returned as a copy). Kept
        // anywhere or boxed, the struct goes back to the heap
        if !loaded.is_empty() {
            for code in self.codes.iter() {
                for ip in code.iter() {
                    let args = ip.args();
                    for k in 0..args.len() {
                        if args[k].kind() != OperandKind::Register {
                            continue;
                        }

                        let Some(&slot) = loaded.get(&args[k].index()) else { continue };
                        let in_place = match ip.op {
                            Op::FieldLoad | Op::FieldStore => k == 0,
                            Op::StructStore => args.len() == 2,
                            Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke | Op::Ret => true,
                            _ => false,
                        };
                        if !in_place {
                            refused.insert(slot);
                        }
                    }
                }
            }
        }

        // A copy between two kept structs is field by field only while both stay kept: one that is
        // refused makes the copy go through the other's address
        let mut changed = true;
        while changed {
            changed = false;
            for code in self.codes.iter() {
                for ip in code.iter() {
                    let args = ip.args();
                    if ip.op != Op::StructStore || args.len() < 2 {
                        continue;
                    }

                    let (Some(into), Some(from)) = (self.slot_of(&args[0]), self.slot_of(&args[1])) else {
                        continue;
                    };

                    let into_kept = candidates.contains_key(&into) && !refused.contains(&into);
                    let from_kept = candidates.contains_key(&from) && !refused.contains(&from);
                    if into_kept && !from_kept && addressed.insert(into) {
                        changed = true;
                    }

                    if from_kept && !into_kept && addressed.insert(from) {
                        changed = true;
                    }
                }
            }
        }

        let mut words = 0;
        let mut ordered: Vec<(i32, TypeSymbol)> = candidates.into_iter().collect();
        ordered.sort_by_key(|c| c.0);
        for (slot, r#type) in ordered {
            if refused.contains(&slot) {
                continue;
            }

            let fields = RuntimeLayout::of(&r#type).shapes().len() as i32;
            self.frame_structs.insert(slot, (first + words, fields, r#type, addressed.contains(&slot)));
            words += 1 + fields;
        }

        // A register read from a kept struct is that struct from here on (its word holds the block's address)
        for (register, slot) in loaded {
            if self.frame_structs.contains_key(&slot) {
                self.loaded_structs.insert(register, slot);
            }
        }

        // Only into a struct that stays in the frame, and one of the type made (else the copy reads a real object)
        for (register, into) in zero_news {
            if self.frame_structs.get(&into).is_some_and(|kept| kept.2 == news[&register]) {
                self.zero_news.insert(register, into);
            }
        }

        words
    }

    // The struct kept in the frame an operand names, if it names one
    fn frame_struct_of(&self, operand: &BytecodeOperand) -> Option<(i32, i32, TypeSymbol, bool)> {
        self.slot_of(operand).and_then(|slot| self.frame_structs.get(&slot).cloned())
    }

    // The slot an operand names: the slot itself, or the register its alloca made
    fn slot_of(&self, operand: &BytecodeOperand) -> Option<i32> {
        match operand.kind() {
            OperandKind::Slot => Some(operand.index()),
            OperandKind::Register => self
                .slot_of_register
                .get(&operand.index())
                .or_else(|| self.loaded_structs.get(&operand.index()))
                .copied(),
            _ => None,
        }
    }

    // A register a call's struct result is in: an object the callee made, always there to be read
    fn is_struct_result(&self, operand: &BytecodeOperand) -> bool {
        operand.kind() == OperandKind::Register && self.struct_results.contains(&operand.index())
    }

    // A by-value struct parameter: the caller's struct, always there to be read
    fn is_struct_parameter(&self, operand: &BytecodeOperand) -> bool {
        operand.kind() == OperandKind::Parameter
            && !self.address_parameters.contains(&operand.index())
            && (operand.index() as usize) < self.parameter_types.len()
            && self.parameter_types[operand.index() as usize].kind == BytecodeTypeKind::Struct
    }

    fn fields_of(r#type: &TypeSymbol) -> Vec<Option<FieldSymbol>> {
        let layout = RuntimeLayout::of(r#type);
        let mut fields: Vec<Option<FieldSymbol>> = vec![None; layout.shapes().len()];
        for (field, &index) in layout.indices().iter() {
            if (index as usize) < fields.len() {
                fields[index as usize] = Some(field.clone());
            }
        }

        fields
    }

    // The member an `any` is asked for, by its name's id
    fn name_dynamic(&mut self, ip: &BytecodeInstruction) {
        let name = ip.site_target.as_ref().and_then(|t| t.downcast_ref::<String>()).cloned().expect("a member's name");
        let last = self.code.len() - 1;
        self.code[last].instruction.table = ForgeExceptions::name(&name) as isize as *mut i64;
    }

    fn name_field(&mut self, ip: &BytecodeInstruction) {
        let field = bridge::field_symbol(ip.symbol.as_ref()).expect("a field");
        let last = self.code.len() - 1;
        self.code[last].instruction.table = ForgeExceptions::name(field.name()) as isize as *mut i64;
    }

    // The word of an object a field is at: after the type id, at RuntimeLayout's index, which is the
    // same in every class deriving from the one that declared it (a base's fields come first)
    fn field_word(ip: &BytecodeInstruction) -> Option<i32> {
        let field = bridge::field_symbol(ip.symbol.as_ref()).filter(|f| !f.is_static())?;
        let owner = bridge::container_type(field.container())?;
        let index = RuntimeLayout::index_of(Some(&owner), &field);
        if index < 0 {
            None
        } else {
            Some(1 + index)
        }
    }

    // A virtual or interface call: the callee found through the receiver's type id in a table of
    // every class's override (ForgeModule.DispatchTable)
    fn lower_virtual_call(&mut self, ip: &BytecodeInstruction) -> bool {
        let method = bridge::method_symbol(ip.symbol.as_ref());
        let Some(method) = method.filter(|_| !ip.args().is_empty()) else {
            return self.fail("a virtual call with no method");
        };

        // A method the runtime implements: an override if the object's class has one, else its own
        if method.intrinsic() != Intrinsic::None {
            if self.type_of(&ip.args()[0]).kind != BytecodeTypeKind::Ptr {
                return self.lower_intrinsic(ip, &method);
            }

            let mut known = 0;
            let overrides = self.module.dispatch_table(&method, &mut known);
            if !self.lower_site(ip, std::ptr::null_mut(), overrides, known, &BytecodeType::Long, method.name()) {
                return false;
            }

            let last = self.code.len() - 1;
            self.code[last].instruction.handler = ForgeOps::call_override::<Whole>;
            self.code[last].name = format!("override {}", method.name());
            return self.lower_intrinsic(ip, &method);
        }

        let mut count = 0;
        let targets = self.module.dispatch_table(&method, &mut count);
        let returns = ip.r#type.clone();
        self.lower_site(ip, std::ptr::null_mut(), targets, count, &returns, method.name())
    }

    // A direct call to a function of the module: the callee lowered too (or being lowered: a
    // recursive call), the arguments copied into its frame, which starts where this one ends
    fn lower_call(&mut self, ip: &BytecodeInstruction) -> bool {
        let Some(method) = bridge::method_symbol(ip.symbol.as_ref()) else {
            return self.fail("a call with no method");
        };

        let Some(target) = self.module.resolve(&method) else {
            // An intrinsic, a standard host function run natively, or one a host binds (or nothing
            // does: the interpreter's fault when called), all lowered where the call is
            return self.lower_intrinsic(ip, &method);
        };

        // The library's small double math (Clamp, Min, Max, Abs, Sin, Sqrt...) as one native
        // instruction rather than a frame: what a game's per-frame expressions are made of
        if ip.op == Op::Call && (self.lower_bulk(ip, &method, &target) || self.lower_math(ip, &method, ip.args())) {
            return true;
        }

        let mut why = None;
        let callee = self.module.prepare(&target, &mut why);
        let (name, returns) = {
            let read = target.borrow();
            (read.name().to_string(), read.return_type.clone())
        };
        if callee.is_null() {
            return self.fail(format!("a call to {} ({})", name, why.unwrap_or_default()));
        }

        self.lower_site(ip, callee, std::ptr::null_mut(), 0, &returns, &name)
    }

    fn lower_bulk(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol, target: &FunctionRef) -> bool {
        let definition = method.instantiated_from().unwrap_or_else(|| method.clone());
        let Some(file) = definition.file() else {
            return false;
        };
        if !StandardLibrary::owns(&file) {
            return false;
        }

        if definition.qualified_name() != "System.Arrays.fill" {
            return self.lower_bulk_copy(ip, method, &definition);
        }

        let element = {
            let read = target.borrow();
            if ip.args().len() != 2 || read.parameter_types.len() != 2 || !read.parameter_types[1].is_numeric() {
                return false;
            }

            // Generic MethodSymbols retain T in their signature; the monomorphised bytecode
            // function carries the actual element representation (also when loaded from ASLX).
            read.parameter_types[1].clone()
        };
        let source = self.word(&ip.args()[0]);
        let value = self.word(&ip.args()[1]);
        if source < 0 || value < 0 {
            return false;
        }

        let handler: ForgeHandler = match element.width() {
            1 => ForgeBulk::fill::<u8>,
            4 => ForgeBulk::fill::<u32>,
            _ => ForgeBulk::fill::<u64>,
        };
        let to = self.destination_of(ip);
        let d = if element.kind == BytecodeTypeKind::F32 { 1 } else { 0 };
        self.emit_named(handler, format!("fill {}", element), to, source, value, None, None, d);
        true
    }

    fn lower_bulk_copy(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol, definition: &MethodSymbol) -> bool {
        let qualified = definition.qualified_name();
        let slice = qualified == "System.Arrays.slice";
        if (!slice && qualified != "System.Arrays.concat")
            || ip.args().len() != if slice { 3 } else { 2 }
            || definition.type_parameters().len() != 1
            || method.type_arguments().len() != 1
        {
            return false;
        }

        let generic = definition
            .return_type()
            .as_array()
            .and_then(|array| array.element().as_type_parameter())
            .is_some_and(|parameter| parameter.symbol() == definition.type_parameters()[0]);
        if !generic {
            return false;
        }

        if slice {
            let parameters = method.parameters();
            if parameters.len() != 3 || parameters[1].r#type().kind() != TypeKind::Int || parameters[2].r#type().kind() != TypeKind::Any {
                return false;
            }
        }

        // TypeArguments survive lowering and ASLX loading even after the callee's bytecode has
        // been released. The generic signature itself still contains T.
        let declared = method.type_arguments()[0].clone();
        let element = BytecodeType::of(Some(&declared));
        if !element.is_numeric() {
            return false;
        }

        let source = self.word(&ip.args()[0]);
        let other = self.word(&ip.args()[1]);
        let end = if slice { self.word(&ip.args()[2]) } else { 0 };
        if source < 0 || other < 0 || end < 0 {
            return false;
        }

        let handler: ForgeHandler = match (slice, element.kind) {
            (true, BytecodeTypeKind::I1 | BytecodeTypeKind::I8) => ForgeBulk::slice::<BulkByteCopy>,
            (false, BytecodeTypeKind::I1 | BytecodeTypeKind::I8) => ForgeBulk::concat::<BulkByteCopy>,
            (true, BytecodeTypeKind::I32) => ForgeBulk::slice::<BulkIntCopy>,
            (false, BytecodeTypeKind::I32) => ForgeBulk::concat::<BulkIntCopy>,
            (true, BytecodeTypeKind::F32) => ForgeBulk::slice::<BulkSingleCopy>,
            (false, BytecodeTypeKind::F32) => ForgeBulk::concat::<BulkSingleCopy>,
            (true, _) => ForgeBulk::slice::<BulkLongCopy>,
            _ => ForgeBulk::concat::<BulkLongCopy>,
        };
        let to = self.destination_of(ip);
        self.emit_named(handler, format!("{}{}", if slice { "slice " } else { "concat " }, element), to, source, other, None, None, end);
        let made = self.code.len() - 1;
        self.code[made].instruction.table = ForgeArrays::info(&declared) as usize as *mut i64;
        true
    }

    fn lower_math(&mut self, ip: &BytecodeInstruction, method: &MethodSymbol, args: &[BytecodeOperand]) -> bool {
        let mut letters = String::new();
        let mut returns = '\0';
        let mut handler = None;
        let mut table: *mut i64 = std::ptr::null_mut();
        if !ForgeLibrary::math_signature(method, &mut letters, &mut returns)
            || letters.chars().count() != args.len()
            || !ForgeLibrary::find_math(&method.qualified_name(), &letters, returns, &mut handler, &mut table)
        {
            return false;
        }

        for arg in args.iter() {
            if self.word(arg) < 0 {
                return false;
            }
        }

        // A real lands only in a real local, an integer only in an integer one of its width
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        let real = matches!(returns, 'd' | 'f');
        if ip.result_is_slot
            && (is_float != real || (returns == 'd' && width != 8) || (returns == 'i' && width != 4) || (returns == 'l' && width != 8))
        {
            return false;
        }

        let handler = handler.expect("a math handler");
        let b = self.word(&args[0]);
        let c = if args.len() > 1 { self.word(&args[1]) } else { 0 };
        self.emit_named(handler, "handler".to_string(), to, b, c, None, None, 0);
        let d = if args.len() > 2 { self.word(&args[2]) } else { 0 };
        let last = self.code.len() - 1;
        self.code[last].instruction.table = table;
        self.code[last].instruction.d = d;

        // A yes or no lands as 0 or 1 in a narrower local
        if returns == 'b' && ip.result_is_slot && width < 8 {
            self.emit(Self::fit_copy(width), to, to, 0, None, None, 0);
        }

        true
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_site(
        &mut self,
        ip: &BytecodeInstruction,
        callee: *mut ForgeCallee,
        targets: *mut *mut ForgeCallee,
        target_count: i32,
        returns: &BytecodeType,
        name: &str,
    ) -> bool {
        // An invoke's last two operands are its edges: where it goes on, and where a throw lands
        let invoke = ip.op == Op::Invoke;
        let args = ip.args();
        let count = if invoke { args.len() - 2 } else { args.len() };
        let site = self.module.allocate((std::mem::size_of::<ForgeCallSite>() + count * std::mem::size_of::<i32>()) as i32) as *mut ForgeCallSite;
        let arguments = unsafe {
            (*site).callee = callee;
            (*site).targets = targets;
            (*site).target_count = target_count;
            (*site).argument_count = count as i32;
            (*site).name = ForgeExceptions::name(name);
            ForgeCallSite::arguments(site)
        };
        for k in 0..count {
            let word = self.word(&args[k]);
            if word < 0 {
                return self.fail("an argument the core cannot read");
            }

            unsafe { *arguments.add(k) = word };
        }

        // A real by where it lands as much as by what the callee says: a call through a generic
        // interface is typed T, and a T that is a double lands in a double local
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        
        let handler: ForgeHandler = if returns.is_float() || (ip.result_is_slot && is_float) {
            if ip.result_is_slot && !is_float {
                return false;
            }

            match (width == 4 && is_float, count) {
                (true, 0) => ForgeOps::call_real::<Single32, NoArguments>,
                (true, 1) => ForgeOps::call_real::<Single32, OneArgument>,
                (true, 2) => ForgeOps::call_real::<Single32, TwoArguments>,
                (true, 3) => ForgeOps::call_real::<Single32, ThreeArguments>,
                (true, _) => ForgeOps::call_real::<Single32, SiteArguments>,
                (false, 0) => ForgeOps::call_real::<Double64, NoArguments>,
                (false, 1) => ForgeOps::call_real::<Double64, OneArgument>,
                (false, 2) => ForgeOps::call_real::<Double64, TwoArguments>,
                (false, 3) => ForgeOps::call_real::<Double64, ThreeArguments>,
                (false, _) => ForgeOps::call_real::<Double64, SiteArguments>,
            }
        } else {
            if is_float {
                return false;
            }

            match (width, count) {
                (4, 0) => ForgeOps::call::<Int32Wide, NoArguments>,
                (4, 1) => ForgeOps::call::<Int32Wide, OneArgument>,
                (4, 2) => ForgeOps::call::<Int32Wide, TwoArguments>,
                (4, 3) => ForgeOps::call::<Int32Wide, ThreeArguments>,
                (4, _) => ForgeOps::call::<Int32Wide, SiteArguments>,
                (1, 0) => ForgeOps::call::<ByteWide, NoArguments>,
                (1, 1) => ForgeOps::call::<ByteWide, OneArgument>,
                (1, 2) => ForgeOps::call::<ByteWide, TwoArguments>,
                (1, 3) => ForgeOps::call::<ByteWide, ThreeArguments>,
                (1, _) => ForgeOps::call::<ByteWide, SiteArguments>,
                (_, 0) => ForgeOps::call::<Whole, NoArguments>,
                (_, 1) => ForgeOps::call::<Whole, OneArgument>,
                (_, 2) => ForgeOps::call::<Whole, TwoArguments>,
                (_, 3) => ForgeOps::call::<Whole, ThreeArguments>,
                (_, _) => ForgeOps::call::<Whole, SiteArguments>,
            }
        };

        // Up to three arguments ride on the instruction itself (IArguments)
        let (b, c, d) = unsafe {
            (
                if count > 0 { *arguments } else { 0 },
                if count > 1 { *arguments.add(1) } else { 0 },
                if count > 2 { *arguments.add(2) } else { 0 },
            )
        };
        self.emit_named(handler, format!("call {}", name), to, b, c, None, None, d);
        let last = self.code.len() - 1;
        self.code[last].site = site;
        if invoke {
            self.code[last].taken = args[args.len() - 2].block();
            self.code[last].not_taken = args[args.len() - 1].block();
        }

        true
    }

    fn branch(&mut self, handler: Named, args: &[BytecodeOperand], a0: i32, a1: i32) -> bool {
        let (mut handler, name) = handler;
        if a0 < 0 || a1 < 0 || args.len() < 4 {
            return false;
        }

        let mut carried = 0;
        if self.carry(&mut handler, args, a0, a1, &mut carried) {
            self.emit_carrying(handler, 0, a0, carried, args[2].block(), args[3].block(), name);
            return true;
        }

        self.emit_named(handler, name.to_string(), 0, a0, a1, args[2].block(), args[3].block(), 0);
        true
    }

    fn int<TOp: IIntOp + 'static>(&mut self, ip: &BytecodeInstruction, a0: i32, a1: i32, checked_divisor: bool) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if a0 < 0 || a1 < 0 || is_float {
            return false;
        }

        if checked_divisor {
            let handler = match width {
                4 => h!(ForgeOps::int_checked::<TOp, Int32Wide>),
                1 => h!(ForgeOps::int_checked::<TOp, ByteWide>),
                _ => h!(ForgeOps::int_checked::<TOp, Whole>),
            };
            self.emit(handler, to, a0, a1, None, None, 0);
            return true;
        }

        let mut handler: ForgeHandler = match width {
            4 => ForgeOps::int::<TOp, Int32Wide>,
            1 => ForgeOps::int::<TOp, ByteWide>,
            _ => ForgeOps::int::<TOp, Whole>,
        };
        let mut carried = 0;
        if self.carry(&mut handler, ip.args(), a0, a1, &mut carried) {
            self.emit_carrying(handler, to, a0, carried, None, None, &Self::name_of(ip));
            return true;
        }

        self.emit_named(handler, Self::name_of(ip), to, a0, a1, None, None, 0);
        true
    }

    fn real<TOp: IRealOp + 'static>(&mut self, ip: &BytecodeInstruction, a0: i32, a1: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if a0 < 0 || a1 < 0 || (ip.result_is_slot && !is_float) {
            return false;
        }

        let mut handler: ForgeHandler = if width == 4 { ForgeOps::real::<TOp, Single32> } else { ForgeOps::real::<TOp, Double64> };
        let mut carried = 0;
        if self.carry(&mut handler, ip.args(), a0, a1, &mut carried) {
            self.emit_carrying(handler, to, a0, carried, None, None, &Self::name_of(ip));
            return true;
        }

        self.emit_named(handler, Self::name_of(ip), to, a0, a1, None, None, 0);
        true
    }

    fn compare_int<TTest: IIntTest + 'static>(&mut self, ip: &BytecodeInstruction, a0: i32, a1: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if a0 < 0 || a1 < 0 || is_float {
            return false;
        }

        let mut handler: ForgeHandler = match width {
            4 => ForgeOps::compare_int::<TTest, Int32Wide>,
            1 => ForgeOps::compare_int::<TTest, ByteWide>,
            _ => ForgeOps::compare_int::<TTest, Whole>,
        };
        let mut carried = 0;
        if self.carry(&mut handler, ip.args(), a0, a1, &mut carried) {
            self.emit_carrying(handler, to, a0, carried, None, None, &Self::name_of(ip));
            return true;
        }

        self.emit_named(handler, Self::name_of(ip), to, a0, a1, None, None, 0);
        true
    }

    fn compare_real<TTest: IRealTest + 'static>(&mut self, ip: &BytecodeInstruction, a0: i32, a1: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if a0 < 0 || a1 < 0 || is_float {
            return false;
        }

        let mut handler: ForgeHandler = match width {
            4 => ForgeOps::compare_real::<TTest, Int32Wide>,
            1 => ForgeOps::compare_real::<TTest, ByteWide>,
            _ => ForgeOps::compare_real::<TTest, Whole>,
        };
        let mut carried = 0;
        if self.carry(&mut handler, ip.args(), a0, a1, &mut carried) {
            self.emit_carrying(handler, to, a0, carried, None, None, &Self::name_of(ip));
            return true;
        }

        self.emit_named(handler, Self::name_of(ip), to, a0, a1, None, None, 0);
        true
    }

    // A copy or a negation, its handler chosen by where its result lands
    fn unary(&mut self, ip: &BytecodeInstruction, from: i32, real: bool, negate: bool) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if from < 0 {
            return false;
        }

        if real {
            if ip.result_is_slot && !is_float {
                return false;
            }

            let handler = if negate { Self::fit_negate_real(width, is_float) } else { Self::fit_copy_real(width, is_float) };
            self.emit(handler, to, from, 0, None, None, 0);
        } else {
            if is_float {
                return false;
            }

            let handler = if negate { Self::fit_negate(width) } else { Self::fit_copy(width) };
            self.emit(handler, to, from, 0, None, None, 0);
        }

        true
    }

    fn conversion(&mut self, ip: &BytecodeInstruction, from: i32) -> bool {
        let source = ip.second_type.clone();
        let target = ip.r#type.clone();
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if from < 0 || !source.is_numeric() || !target.is_numeric() {
            return false;
        }

        if target.is_float() {
            if ip.result_is_slot && !is_float {
                return false;
            }

            let single = target.kind == BytecodeTypeKind::F32 || width == 4;
            if source.is_float() {
                let handler = if single { h!(ForgeOps::copy_real::<Single32>) } else { h!(ForgeOps::copy_real::<Double64>) };
                self.emit(handler, to, from, 0, None, None, 0);
            } else if target.kind == BytecodeTypeKind::F32 {
                self.emit(h!(ForgeOps::int_to_single::<Single32>), to, from, 0, None, None, 0);
            } else {
                let handler = if single { h!(ForgeOps::int_to_real::<Single32>) } else { h!(ForgeOps::int_to_real::<Double64>) };
                self.emit(handler, to, from, 0, None, None, 0);
            }

            return true;
        }

        if is_float {
            return false;
        }

        // The narrower of the conversion's width and the destination's
        let narrow = match target.kind {
            BytecodeTypeKind::I8 => 1,
            BytecodeTypeKind::I32 => 4,
            _ => 8,
        };
        let fit = narrow.min(width);
        if source.is_float() {
            let handler = if ip.declared_type.as_ref().map(|t| t.kind()) == Some(TypeKind::Char) {
                h!(ForgeOps::real_to_int::<CharWide>)
            } else {
                match fit {
                    4 => h!(ForgeOps::real_to_int::<Int32Wide>),
                    1 => h!(ForgeOps::real_to_int::<ByteWide>),
                    _ => h!(ForgeOps::real_to_int::<Whole>),
                }
            };
            self.emit(handler, to, from, 0, None, None, 0);
        } else if target.kind == BytecodeTypeKind::I1 {
            self.emit(h!(ForgeOps::to_bool::<Whole>), to, from, 0, None, None, 0);
        } else {
            self.emit(Self::fit_copy(fit), to, from, 0, None, None, 0);
        }

        true
    }

    fn fit_copy(width: i32) -> Named {
        match width {
            4 => h!(ForgeOps::copy::<Int32Wide>),
            1 => h!(ForgeOps::copy::<ByteWide>),
            _ => h!(ForgeOps::copy::<Whole>),
        }
    }

    fn fit_copy_real(width: i32, is_float: bool) -> Named {
        if width == 4 && is_float {
            h!(ForgeOps::copy_real::<Single32>)
        } else {
            h!(ForgeOps::copy_real::<Double64>)
        }
    }

    fn fit_negate(width: i32) -> Named {
        match width {
            4 => h!(ForgeOps::negate::<Int32Wide>),
            1 => h!(ForgeOps::negate::<ByteWide>),
            _ => h!(ForgeOps::negate::<Whole>),
        }
    }

    fn fit_negate_real(width: i32, is_float: bool) -> Named {
        if width == 4 && is_float {
            h!(ForgeOps::negate_real::<Single32>)
        } else {
            h!(ForgeOps::negate_real::<Double64>)
        }
    }
}

// A lowered instruction before its targets are pointers
#[derive(Clone)]
struct Pending {
    name: String,
    instruction: ForgeInstruction,
    taken: Option<BlockRef>,
    not_taken: Option<BlockRef>,
    cases: Option<Vec<i64>>,
    case_targets: Option<Vec<BlockRef>>,
    site: *mut ForgeCallSite,
}

impl Pending {
    fn new(name: String, instruction: ForgeInstruction) -> Pending {
        Pending { name, instruction, taken: None, not_taken: None, cases: None, case_targets: None, site: std::ptr::null_mut() }
    }
}
