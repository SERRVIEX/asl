//! The C# names each handler it emits by the expression that took its address (`CallerArgumentExpression`); here
//! the [`h!`] macro pairs a handler with its text, and the listing and the passes over it read the same text.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;

use crate::bytecode::bytecode_instruction::{BlockRef, BytecodeInstruction, BytecodeOperand, FunctionRef, OperandKind};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::op::Op;
use crate::forge::forge_cells::{ForgeCell, ForgeCells};
use crate::forge::forge_array_fields::ForgeArrayFields;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_bitwise::ForgeBitwise;
use crate::forge::forge_bulk::{BulkByteCopy, BulkIntCopy, BulkLongCopy, BulkSingleCopy, ForgeBulk};
use crate::forge::forge_carrying::ForgeCarrying;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_compiled::ForgeCompiled;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_function::ForgeFunction;
use crate::forge::forge_handlers::ForgeHandlers;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_host_calls::ForgeHostCalls;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_instruction::{ForgeHandler, ForgeInstruction};
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_registers::{ForgeRegisterWords, ForgeRegisters};
use crate::forge::forge_pairs::ForgePairs;
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::{bridge, ForgeCallSite, ForgeCallee, ForgeStack};
use crate::forge::forge_string_ops::ForgeStringOps;
use crate::forge::forge_strings::ForgeStrings;
use crate::forge::forge_struct_storage::ForgeStructStorage;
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

    // Structs kept in the frame rather than on the heap: a local (by its slot) or one just made (by its register,
    // complemented)
    frame_structs: HashMap<i32, FrameStruct>,

    // Registers that are a kept struct or one inside it (read into the register whole); and those that are an address in
    // one: of a word, or of a struct (its class), where that is again its pointer
    parts: HashMap<i32, Part>,
    part_addresses: HashMap<i32, PartAddress>,

    // Registers that are a word of a kept struct, read or worked out where it is: nothing is copied out of it or into it
    in_place: HashMap<i32, i32>,

    // Registers that are a struct in an object's own words: the word that holds the object, how far into it, and the field
    // of the object that was asked for (what a null object is told by). The fields are read and written from the object;
    // only one used as a struct (whole) is worked out
    insides: HashMap<i32, (i32, i32, FieldSymbol)>,
    whole: HashSet<i32>,

    // Every struct local that may be kept, by slot, with its class
    local_structs: HashMap<i32, TypeSymbol>,

    // The struct each register holds (or is the address of, for a static declared a type parameter: open_statics)
    register_structs: HashMap<i32, TypeSymbol>,
    open_statics: HashSet<i32>,

    // A word for the address of where a struct goes, when one instruction is both; -1 when none is
    scratch: i32,

    // The instruction being lowered: its block's code, and where it is in it
    lowering: Rc<[BytecodeInstruction]>,
    at: usize,
    constant_index: HashMap<u64, i32>,
    constants: Vec<u64>,
    slots_at: i32,
    slot_words: Vec<i32>,
    registers_at: i32,
    registers: ForgeRegisterWords,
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
            parts: HashMap::new(),
            part_addresses: HashMap::new(),
            in_place: HashMap::new(),
            insides: HashMap::new(),
            whole: HashSet::new(),
            local_structs: HashMap::new(),
            register_structs: HashMap::new(),
            open_statics: HashSet::new(),
            scratch: -1,
            lowering: Rc::from([]),
            at: 0,
            constant_index: HashMap::new(),
            constants: Vec::new(),
            slots_at: 0,
            slot_words: Vec::new(),
            registers_at: 0,
            registers: ForgeRegisterWords::default(),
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
        self.count_reads();
        let blocks = self.find_frame_structs(self.slots_at + slots);
        self.registers_at = self.slots_at + slots + blocks;
        self.registers = ForgeRegisters::allocate_for(registers, &self.codes, &self.register_types);
        self.constants_at = self.registers_at + self.registers.count;
        if self.codes.iter().any(|code| code.iter().any(Self::stores_struct)) {
            self.scratch = self.constants_at;
            self.constants_at += 1;
        }

        self.find_parameter_slots();
        if !self.frame_structs.is_empty() {
            self.find_in_place();
        }

        for b in 0..self.blocks.len() {
            let block = self.blocks[b].clone();
            self.block_start.insert(block.clone(), self.code.len() as i32);
            self.current = Some(block.clone());
            self.next = self.blocks.get(b + 1).cloned();
            let code = self.codes[b].clone();
            self.lowering = code.clone();
            let mut entry_allocas = b == 0;
            let mut i = 0;
            while i < code.len() {
                let ip = &code[i];
                self.constants_before = self.constants.len() as i32;
                self.at = i;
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

                            let to = self.frame_slot(struct_slot);
                            if !self.keep_struct(struct_slot, to, &code, i) {
                                self.new_struct(&struct_type, to);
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

        // A function that may run compiled keeps its handlers behind its instructions (ForgeCompiled::attach)
        let room = ForgeCompiled::any();
        let each = std::mem::size_of::<ForgeInstruction>() + if room { std::mem::size_of::<ForgeHandler>() } else { 0 };
        let native = self.module.allocate((self.code.len().max(1) * each) as i32) as *mut ForgeInstruction;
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
        // Word 1 (an exception thrown out) and the caught exception's word are references in every frame. An address is
        // one too: it may be all that holds the object it is in (Sweeper::mark_held)
        let mut references: BTreeSet<i32> = BTreeSet::new();
        references.insert(1);
        references.insert(ForgeStack::EXCEPTION_WORD as i32);
        for i in 0..self.parameter_types.len() {
            if self.address_parameters.contains(&(i as i32))
                || matches!(self.parameter_types[i].kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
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
                } else if ip.has_result()
                    && (Self::result_type(ip).kind == BytecodeTypeKind::Ptr || matches!(ip.op, Op::FieldAddr | Op::StaticAddr | Op::ArrayAddr))
                {
                    references.insert(if ip.result_is_slot { self.frame_slot(ip.result) } else { self.register_word(ip.result) });
                }
            }
        }

        if self.scratch >= 0 {
            references.insert(self.scratch);
        }

        // A struct kept in the frame: its references, and those of the structs inside it, are this frame's reference words
        for kept in self.frame_structs.values() {
            let storage = ForgeStructStorage::of(&kept.r#type);
            let inside = if kept.addressed { &storage.references } else { &storage.frame_references };
            references.extend(inside.iter().map(|&offset| kept.base + offset));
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
            (*callee).returns_struct = Self::plain_of(&self.return_type).map_or(0, |given| self.module.type_id(&given));
            (*callee).reference_words = reference_words;
            (*callee).reference_count = references.len() as i32;
            (*callee).cleared_references_from = cleared_from;
            (*callee).code = native;
            (*callee).constants = constants;
            (*callee).constant_count = self.constants.len() as i32;
            (*callee).constants_at = self.constants_at;
            (*callee).floats_at = self.registers_at + self.registers.floats_at;
            (*callee).floats = self.registers.floats;
            (*callee).frame_words = frame_words;
            (*callee).parameters = self.parameter_types.len() as i32;
            (*callee).locals_at = self.slots_at;
            (*callee).locals = slots;
            if !ForgeCompiled::attach(self.module, callee, self.code.len(), room) {
                self.pair(native);
            }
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

    // Each instruction goes straight on to what follows it, where the two (or three) are a pair
    unsafe fn pair(&self, native: *mut ForgeInstruction) {
        for (i, plain) in self.code.iter().enumerate() {
            let Some(second) = self.code.get(i + 1).map(|p| p.instruction.handler) else { break };
            let first = plain.instruction.handler;
            let third = self.code.get(i + 2).map(|p| p.instruction.handler);
            let more = third.and_then(|third| ForgePairs::item_of(first, second, third));
            if let Some(pair) = more.or_else(|| ForgePairs::of(first, second)) {
                (*native.add(i)).handler = pair;
            }
        }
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

        *bits = if real { Self::real_bits(f64::from_bits(operand.constant() as u64)) as i64 } else { operand.constant() };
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
            self.code[last].instruction.set_real(bits as u64);
        }
    }

    // An arithmetic or compare instruction's name in a listing: the bytecode's
    fn name_of(ip: &BytecodeInstruction) -> String {
        format!("{:?}", ip.op)
    }

    // A real's bits, not-a-number always written one way: processors make it with either sign, and a function compiled
    // ahead of time on one (ForgeCompiled) is found on another by its constants
    fn real_bits(real: f64) -> u64 {
        if real.is_nan() {
            0x7FF8_0000_0000_0000
        } else {
            real.to_bits()
        }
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
            OperandKind::Immediate => self.constant(operand.constant() as u64),
            OperandKind::ImmediateReal => self.constant(Self::real_bits(f64::from_bits(operand.constant() as u64))),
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
        match self.in_place.get(&register) {
            Some(&word) => word,
            None => self.registers_at + self.registers.words[register as usize],
        }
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
                        // (A plain struct's address is where it is: what the local holds)
                        let (to, from) = (self.register_word(operand.index()), self.frame_slot(addressed));
                        if self.slot_types.get(&addressed).is_some_and(|held| Self::plain_of(held).is_some()) {
                            self.emit(h!(ForgeOps::copy::<Whole>), to, from, 0, None, None, 0);
                        } else {
                            self.emit(h!(ForgeStructs::address_of_slot), to, 0, from, None, None, 0);
                        }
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
                let from = self.constant(Self::real_bits(ip.float_constant));
                self.unary(ip, from, true, false)
            }
            Op::Store => {
                if args.len() < 2 || a0 < 0 {
                    return self.fail("a store with nothing to store");
                }

                if let Some(field) = self.kept_word(&args[1]) {
                    self.emit(Self::narrowed_copy(&ip.r#type), field, a0, 0, None, None, 0);
                    return true;
                }

                let slot = if args[1].kind() == OperandKind::Register { self.slot_of_register.get(&args[1].index()).copied() } else { None };
                let Some(slot) = slot else {
                    if ip.r#type.kind == BytecodeTypeKind::Struct {
                        return self.store_struct(&args[1], &args[0], ip.r#type.aggregate.as_ref());
                    }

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

                // A kept struct, or one inside it: the register is it from here on
                if self.kept_part(ip).is_some() {
                    return true;
                }

                // A field of a kept struct, through its address
                if let Some(field) = self.kept_word(&args[0]) {
                    return self.copy_word(ip, field);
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

                let set = if ip.int_constant != 0 { h!(ForgeDynamic::set_back) } else { h!(ForgeDynamic::set) };
                self.emit(set, 0, a0, a1, None, None, 0);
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

                let set = if ip.int_constant != 0 { h!(ForgeDynamic::set_item_back) } else { h!(ForgeDynamic::set_item) };
                self.emit(set, 0, a0, a1, None, None, a2);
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

                if let Some(held) = Self::plain_of(&ip.r#type) {
                    self.emit(h!(ForgeStructs::element_struct), to, a0, a1, None, None, Self::bytes_of(&held));
                    return true;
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

                if ip.r#type.kind == BytecodeTypeKind::Struct {
                    match Self::plain_of(&ip.r#type) {
                        Some(held) => self.emit(h!(ForgeStructs::element_struct), self.scratch, a0, a1, None, None, Self::bytes_of(&held)),
                        None => self.emit(h!(ForgeStructs::address_of_element), self.scratch, a0, a1, None, None, 0),
                    }

                    return self.put_struct(self.scratch, &args[2], ip.r#type.aggregate.as_ref(), false);
                }

                let store: Option<Named> = match ip.r#type.kind {
                    BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => Some(h!(ForgeOps::store_element::<ByteElement>)),
                    BytecodeTypeKind::I32 => Some(h!(ForgeOps::store_element::<IntElement>)),
                    BytecodeTypeKind::I64 | BytecodeTypeKind::F64 | BytecodeTypeKind::Ptr => Some(h!(ForgeOps::store_element::<LongElement>)),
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

                if ip.has_result() && !ip.result_is_slot {
                    let code = self.lowering.clone();
                    if self.keep_struct(!ip.result, self.register_word(ip.result), &code, self.at) {
                        return true;
                    }
                }

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                self.new_struct(&r#type, to);
                true
            }
            Op::StructStore => {
                if args.len() < 2 || a1 < 0 {
                    return self.fail("a struct copy of nothing");
                }

                let Some(r#type) = bridge::type_symbol(ip.symbol.as_ref()).filter(|t| t.aggregate_kind() == AggregateKind::Struct) else {
                    return self.fail("a struct copy of no struct");
                };

                self.store_struct(&args[0], &args[1], Some(&r#type))
            }
            Op::FieldAddr => {
                let Some(word) = Self::field_word(ip).filter(|_| a0 >= 0) else {
                    return self.fail("a field the core cannot find");
                };

                if ip.has_result() && !ip.result_is_slot && self.kept_address(ip.result).is_some() {
                    return true;
                }

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                if is_float {
                    return false;
                }

                let asked = bridge::field_symbol(ip.symbol.as_ref()).expect("a field");
                if let Some(offset) = Self::inside_of(ip) {
                    self.emit(h!(ForgeStructs::embedded), to, a0, offset, None, None, 0);
                    self.name_field(&asked);
                    return true;
                }

                // A field declared a type parameter may hold a plain struct, whose address is its pointer, the word itself:
                // known here when a struct is put there next, else looked up when it runs
                let name = ForgeExceptions::name(asked.name());
                if asked.r#type().as_type_parameter().is_some() {
                    match self.stored_next(ip) {
                        Some(stored) if RuntimeLayout::is_plain(&stored) => {
                            self.emit(h!(ForgeOps::load_field::<Whole>), to, a0, word, None, None, 0);
                            self.name_field(&asked);
                            return true;
                        }
                        Some(_) => {}
                        None => {
                            self.emit(h!(ForgeStructs::address_of_open_field), to, a0, word, None, None, name);
                            return true;
                        }
                    }
                }

                let place = Self::place_of(ip);
                let at = ForgeCells::offset_of(place);
                if ForgeCells::cell_of(place) == ForgeCell::Word {
                    self.emit(h!(ForgeStructs::address_of_field), to, a0, at / 8, None, None, name);
                } else {
                    self.emit(h!(ForgeStructs::address_of_cell), to, a0, at, None, None, name);
                }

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
                if let Some(stored) = self.stored_next(ip).filter(RuntimeLayout::is_plain) {
                    self.emit(h!(ForgeStructs::element_struct), to, a0, a1, None, None, Self::bytes_of(&stored));
                    return true;
                }

                self.emit(h!(ForgeStructs::address_of_element), to, a0, a1, None, None, 0);
                true
            }
            Op::StaticAddr => {
                let mut shape = FieldShape::full();
                let field = bridge::field_symbol(ip.symbol.as_ref());
                let word = field.as_ref().map_or(std::ptr::null_mut(), |field| self.module.static_word(field, &mut shape));
                if word.is_null() {
                    return self.fail("a static the core cannot find");
                }

                let to = self.destination_of(ip);
                self.address_of_static(to, &field.expect("a static"), word);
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
                    let class = symbol.filter(RuntimeLayout::is_plain).map_or(0, |held| self.module.type_id(&held));
                    self.emit(h!(ForgeStructs::r#box), to, a0, class, None, None, 0);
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
                let field = bridge::field_symbol(ip.symbol.as_ref());
                let word = field.as_ref().map_or(std::ptr::null_mut(), |field| self.module.static_word(field, &mut shape));
                if word.is_null() {
                    return self.fail("a static the core cannot find");
                }

                let (mut width, mut is_float) = (0, false);
                let to = self.destination(ip, &mut width, &mut is_float);
                let field = field.expect("a static");
                if RuntimeLayout::plain_struct(Some(&field.r#type())).is_some() {
                    self.address_of_static(to, &field, word);
                    return true;
                }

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
                let field = bridge::field_symbol(ip.symbol.as_ref());
                let word = field.as_ref().map_or(std::ptr::null_mut(), |field| self.module.static_word(field, &mut shape));
                if word.is_null() || a0 < 0 {
                    return self.fail("a static the core cannot find");
                }

                if ip.r#type.kind == BytecodeTypeKind::Struct {
                    let field = field.expect("a static");
                    self.address_of_static(self.scratch, &field, word);
                    return self.put_struct(self.scratch, &args[0], ip.r#type.aggregate.as_ref(), Self::is_open(&field));
                }

                // Narrowed to the field's width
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

                // Read where it is
                let kept = self.frame_struct_of(&args[0]);
                if ip.has_result() && !ip.result_is_slot && self.in_place.contains_key(&ip.result) && kept.is_some() {
                    return true;
                }

                // A struct inside a kept one: the register is it from here on
                if self.kept_part(ip).is_some() {
                    return true;
                }

                // A struct in an object's own words is at a known place in it. The object may be null, and that is found where
                // this is: here, or by the first read through it when that comes right after
                let (holder, from, asked) = self.holder(&args[0], a0);
                let asked = asked.unwrap_or_else(|| bridge::field_symbol(ip.symbol.as_ref()).expect("a field"));
                if let Some(offset) = Self::inside_of(ip) {
                    let is_whole = self.whole.contains(&ip.result);
                    if !ip.result_is_slot
                        && matches!(args[0].kind(), OperandKind::Register | OperandKind::Parameter)
                        && !(args[0].kind() == OperandKind::Register && self.in_place.contains_key(&args[0].index()))
                        && (is_whole
                            || bridge::container_type(asked.container()).is_some_and(|owner| owner.aggregate_kind() == AggregateKind::Struct)
                            || self.is_read_next(ip))
                    {
                        self.insides.insert(ip.result, (holder, from + offset, asked.clone()));
                        if !is_whole {
                            return true;
                        }
                    }

                    self.emit(h!(ForgeStructs::embedded), to, holder, from + offset, None, None, 0);
                    self.name_field(&asked);
                    return true;
                }

                // A field of a struct kept in the frame is a frame word
                if let Some((base, _)) = kept {
                    return self.copy_word(ip, base + word);
                }

                if !self.load_field(ip, to, holder, from, Self::place_of(ip), width, is_float) {
                    return false;
                }

                self.name_field(&asked);
                true
            }
            Op::FieldStore => {
                let Some(word) = Self::field_word(ip).filter(|_| a0 >= 0 && a1 >= 0) else {
                    return self.fail("a field the core cannot find");
                };

                let (holder, from, asked) = self.holder(&args[0], a0);
                let asked = asked.unwrap_or_else(|| bridge::field_symbol(ip.symbol.as_ref()).expect("a field"));
                if ip.r#type.kind == BytecodeTypeKind::Struct {
                    if let Some((base, _)) = self.frame_struct_of(&args[0]) {
                        return self.keep(base + word - 1, &args[1], ip.r#type.aggregate.as_ref().expect("a struct's class"));
                    }

                    if Self::plain_of(&ip.r#type).is_none() {
                        let name = bridge::field_symbol(ip.symbol.as_ref()).map_or(0, |field| ForgeExceptions::name(field.name()));
                        self.emit(h!(ForgeStructs::address_of_field), self.scratch, holder, from / 8 + word, None, None, name);
                    } else {
                        match Self::inside_of(ip) {
                            Some(offset) => self.emit(h!(ForgeStructs::embedded), self.scratch, holder, from + offset, None, None, 0),
                            None => self.emit(h!(ForgeOps::load_field::<Whole>), self.scratch, holder, from / 8 + word, None, None, 0),
                        }

                        self.name_field(&asked);
                    }

                    return self.put_struct(self.scratch, &args[1], ip.r#type.aggregate.as_ref(), false);
                }

                if matches!(ip.r#type.kind, BytecodeTypeKind::Void | BytecodeTypeKind::Struct) {
                    return self.fail(format!("a field of {:?}", ip.r#type.kind));
                }

                // Into a struct kept in the frame: the frame word, narrowed as the field is
                if let Some((base, _)) = self.frame_struct_of(&args[0]) {
                    // Unless it was worked out there
                    if a1 != base + word {
                        self.emit(Self::narrowed_copy(&ip.r#type), base + word, a1, 0, None, None, 0);
                    }

                    return true;
                }

                self.store_field(&ip.r#type, holder, from, Self::place_of(ip), a1);
                self.name_field(&asked);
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

                // A struct kept in the frame goes back as a copy on the heap: the frame does not outlive this. The copy is
                // made in the word before the struct, which nothing reads again
                if let Some((part, base)) = self.part_of(&args[0]).and_then(|part| self.frame_structs.get(&part.key).map(|kept| kept.base).map(|base| (part, base))) {
                    self.new_struct(&part.r#type, base);
                    if !self.put_struct(base, &args[0], Some(&part.r#type), false) {
                        return false;
                    }

                    self.emit(h!(ForgeOps::r#return), base, 0, 0, None, None, 0);
                    return true;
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
                    let held = match ip.op {
                        Op::New => bridge::type_symbol(ip.symbol.as_ref()),
                        Op::StringOf | Op::Box => None,
                        _ => ip.r#type.aggregate.clone(),
                    };
                    if let Some(held) = held.filter(|held| held.aggregate_kind() == AggregateKind::Struct) {
                        self.register_structs.insert(ip.result, held);
                    }

                    if ip.op == Op::StaticAddr && bridge::field_symbol(ip.symbol.as_ref()).is_some_and(|field| Self::is_open(&field)) {
                        self.open_statics.insert(ip.result);
                    }
                }

                for (k, operand) in ip.args().iter().enumerate() {
                    if operand.kind() == OperandKind::Register && !(k == 0 && matches!(ip.op, Op::FieldLoad | Op::FieldStore)) {
                        self.whole.insert(operand.index());
                    }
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
        let fused = self.array_field(code, i);
        if fused > 0 {
            return fused;
        }

        if self.dynamic_unbox(code, i) || self.bitwise_chain(code, i) || self.chain(code, i) || self.field_through(code, i) {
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

        if Self::field_word(address).is_none() {
            return false;
        }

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
            if used.r#type.kind == BytecodeTypeKind::Struct || !self.load_field(used, to, target, 0, Self::place_of(address), width, is_float) {
                return false;
            }
        } else if used.op == Op::Store && used.args().len() == 2 && Self::reads(&used.args()[1], address) {
            let value = self.word(&used.args()[0]);
            if value < 0 {
                return false;
            }

            if matches!(used.r#type.kind, BytecodeTypeKind::Void | BytecodeTypeKind::Struct) {
                return false;
            }

            self.store_field(&used.r#type, target, 0, Self::place_of(address), value);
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
    // The field may be one of a struct inside the element, at any depth: how many instructions it was, or 0.
    fn array_field(&mut self, code: &[BytecodeInstruction], i: usize) -> i32 {
        let element = &code[i];
        if element.op != Op::ArrayLoad
            || i + 1 >= code.len()
            || !element.has_result()
            || element.result_is_slot
            || !matches!(element.r#type.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct)
            || element.args().len() != 2
            || self.reads_of(element) != 1
        {
            return 0;
        }

        let (mut at, mut inside) = (i + 1, 0);
        let (mut holder, mut field) = (element, &code[i + 1]);
        let first = bridge::field_symbol(field.symbol.as_ref());
        while field.op == Op::FieldLoad && field.has_result() && !field.result_is_slot && at + 1 < code.len() {
            let Some(further) = Self::inside_of(field) else { break };
            if !Self::reads(&field.args()[0], holder) || self.reads_of(field) != 1 || field.unwind != element.unwind {
                break;
            }

            inside += further;
            holder = field;
            at += 1;
            field = &code[at];
        }

        if field.op != Op::FieldLoad
            || !field.has_result()
            || !field.r#type.is_numeric()
            || field.args().len() != 1
            || !Self::reads(&field.args()[0], holder)
            || field.unwind != element.unwind
        {
            return 0;
        }

        let Some(symbol) = first.filter(|_| Self::field_word(field).is_some()) else {
            return 0;
        };
        if at == i + 1 && self.used_elsewhere(element, field) {
            return 0;
        }

        let array = self.word(&element.args()[0]);
        let index = self.word(&element.args()[1]);
        if array < 0 || index < 0 {
            return 0;
        }

        let (mut width, mut is_float) = (0, false);
        let to = self.destination(field, &mut width, &mut is_float);
        let held = Self::plain_of(&element.r#type);
        if if is_float { !field.r#type.is_float() } else { field.r#type.is_float() && field.result_is_slot } {
            return 0;
        }

        let place = Self::place_of(field);
        let on = inside + ForgeCells::offset_of(place);
        let cell = ForgeCells::cell_of(place);
        let is_single = width == 4 && is_float;
        let handler: ForgeHandler = match (cell, held.is_some()) {
            (ForgeCell::Byte, true) => ForgeArrayFields::load_inside::<ByteElement, Whole>,
            (ForgeCell::Byte, false) => ForgeArrayFields::load_cell::<ByteElement, Whole>,
            (ForgeCell::Single, true) => ForgeArrayFields::load_inside::<SingleElement, Whole>,
            (ForgeCell::Single, false) => ForgeArrayFields::load_cell::<SingleElement, Whole>,
            (ForgeCell::Int, true) if width == 1 => ForgeArrayFields::load_inside::<IntElement, ByteWide>,
            (ForgeCell::Int, false) if width == 1 => ForgeArrayFields::load_cell::<IntElement, ByteWide>,
            (ForgeCell::Int, true) => ForgeArrayFields::load_inside::<IntElement, Whole>,
            (ForgeCell::Int, false) => ForgeArrayFields::load_cell::<IntElement, Whole>,
            (ForgeCell::Word, true) if field.r#type.is_float() && is_single => ForgeArrayFields::load_inside_real::<Single32>,
            (ForgeCell::Word, true) if field.r#type.is_float() => ForgeArrayFields::load_inside_real::<Double64>,
            (ForgeCell::Word, false) if field.r#type.is_float() && is_single => ForgeArrayFields::load_real::<Single32>,
            (ForgeCell::Word, false) if field.r#type.is_float() => ForgeArrayFields::load_real::<Double64>,
            (ForgeCell::Word, true) => match width {
                4 => ForgeArrayFields::load_inside::<LongElement, Int32Wide>,
                1 => ForgeArrayFields::load_inside::<LongElement, ByteWide>,
                _ => ForgeArrayFields::load_inside::<LongElement, Whole>,
            },
            (ForgeCell::Word, false) => match width {
                4 => ForgeArrayFields::load::<Int32Wide>,
                1 => ForgeArrayFields::load::<ByteWide>,
                _ => ForgeArrayFields::load::<Whole>,
            },
        };
        let d = if held.is_none() && cell == ForgeCell::Word { on / 8 } else { on };
        self.emit_named(handler, format!("array field {}", field.r#type), to, array, index, None, None, d);
        let made = self.code.len() - 1;
        self.code[made].instruction.table = held.map_or_else(|| ForgeExceptions::name(symbol.name()), |held| Self::bytes_of(&held)) as isize as *mut i64;
        self.code[made].not_taken = element.unwind.clone();
        (at - i + 1) as i32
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

        ForgeHandlers::library(handler.0);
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
    fn text_of_reference(&mut self, ip: &BytecodeInstruction, mut from: i32) -> bool {
        // A struct is made an object first: it is its class that says how it is written
        let is_struct = ip.r#type.kind == BytecodeTypeKind::Struct;
        if is_struct {
            let boxed = self.destination_of(ip);
            if boxed == Self::DISCARD {
                return true;
            }

            let class = Self::plain_of(&ip.r#type).map_or(0, |held| self.module.type_id(&held));
            self.emit(h!(ForgeStructs::r#box), boxed, from, class, None, None, 0);
            from = boxed;
        }

        let mut count = 0;
        let own = self.module.to_string_table(&mut count);
        if !self.lower_site(ip, std::ptr::null_mut(), own, count, &BytecodeType::Pointer, "toString") {
            return false;
        }

        let last = self.code.len() - 1;
        self.code[last].instruction.handler = ForgeOps::text_override;
        self.code[last].name = "own ToString".to_string();
        if is_struct {
            self.code[last].instruction.b = from;
            unsafe { *ForgeCallSite::arguments(self.code[last].site) = from };
        }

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

            ForgeHandlers::library(host);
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

            kinds[k] = if let Some(held) = self.struct_of(&args[k]).filter(RuntimeLayout::is_plain) {
                ForgeHostCalls::KIND_STRUCT + self.module.type_id(&held)
            } else if matches!(kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) {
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

    // The plain struct a type is, or None
    fn plain_of(r#type: &BytecodeType) -> Option<TypeSymbol> {
        r#type.aggregate.clone().filter(|held| r#type.kind == BytecodeTypeKind::Struct && RuntimeLayout::is_plain(held))
    }

    // How many values a plain struct has, each a word where it is kept in the frame, and the bytes they take elsewhere
    fn values_of(plain: &TypeSymbol) -> i32 {
        RuntimeLayout::of(plain).size() - 1
    }

    fn bytes_of(plain: &TypeSymbol) -> i32 {
        RuntimeLayout::of(plain).bytes()
    }

    // A field read into a register or a local: the holder's word, and how many bytes on from it what holds the field is
    #[allow(clippy::too_many_arguments)]
    fn load_field(&mut self, load: &BytecodeInstruction, to: i32, holder: i32, from: i32, place: i32, width: i32, is_float: bool) -> bool {
        if if is_float { !load.r#type.is_float() } else { load.r#type.is_float() && load.result_is_slot } {
            return false;
        }

        let at = from + ForgeCells::offset_of(place);
        let (handler, at): (Named, i32) = match ForgeCells::cell_of(place) {
            ForgeCell::Byte => (h!(ForgeOps::load_cell::<ByteElement, Whole>), at),
            ForgeCell::Single => (h!(ForgeOps::load_cell::<SingleElement, Whole>), at),
            ForgeCell::Int if width == 1 => (h!(ForgeOps::load_cell::<IntElement, ByteWide>), at),
            ForgeCell::Int => (h!(ForgeOps::load_cell::<IntElement, Whole>), at),
            ForgeCell::Word if load.r#type.is_float() && width == 4 && is_float => (h!(ForgeOps::load_field_real::<Single32>), at / 8),
            ForgeCell::Word if load.r#type.is_float() => (h!(ForgeOps::load_field_real::<Double64>), at / 8),
            ForgeCell::Word => match width {
                4 => (h!(ForgeOps::load_field::<Int32Wide>), at / 8),
                1 => (h!(ForgeOps::load_field::<ByteWide>), at / 8),
                _ => (h!(ForgeOps::load_field::<Whole>), at / 8),
            },
        };
        self.emit(handler, to, holder, at, None, None, 0);
        true
    }

    // A field written, narrowed to its type
    fn store_field(&mut self, r#type: &BytecodeType, holder: i32, from: i32, place: i32, value: i32) {
        let at = from + ForgeCells::offset_of(place);
        let (handler, at): (Named, i32) = match ForgeCells::cell_of(place) {
            ForgeCell::Byte => (h!(ForgeOps::store_cell::<ByteElement>), at),
            ForgeCell::Int => (h!(ForgeOps::store_cell::<IntElement>), at),
            ForgeCell::Single => (h!(ForgeOps::store_cell::<SingleElement>), at),
            ForgeCell::Word => match r#type.kind {
                BytecodeTypeKind::I32 => (h!(ForgeOps::store_field::<Int32Wide>), at / 8),
                BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => (h!(ForgeOps::store_field::<ByteWide>), at / 8),
                BytecodeTypeKind::F32 => (h!(ForgeOps::store_field_real::<Single32>), at / 8),
                _ => (h!(ForgeOps::store_field::<Whole>), at / 8),
            },
        };
        self.emit(handler, 0, holder, at, None, None, value);
    }

    // The struct an operand is, or None when it is none
    fn struct_of(&self, operand: &BytecodeOperand) -> Option<TypeSymbol> {
        let held = match operand.kind() {
            OperandKind::Parameter if self.is_self(operand) => return self.symbol.as_ref().and_then(|s| bridge::container_type(s.container())),
            OperandKind::Parameter if !self.address_parameters.contains(&operand.index()) => self.parameter_types.get(operand.index() as usize),
            OperandKind::Register => return self.register_structs.get(&operand.index()).cloned(),
            OperandKind::Slot => self.slot_types.get(&operand.index()),
            _ => None,
        };
        held.filter(|held| held.kind == BytecodeTypeKind::Struct).and_then(|held| held.aggregate.clone())
    }

    // A struct method's self: the struct's own pointer, whatever struct it is
    fn is_self(&self, operand: &BytecodeOperand) -> bool {
        operand.kind() == OperandKind::Parameter
            && operand.index() == 0
            && self.symbol.as_ref().is_some_and(|method| {
                !method.is_static() && bridge::container_type(method.container()).is_some_and(|c| c.aggregate_kind() == AggregateKind::Struct)
            })
    }

    // A static whose word points at the plain struct it holds, as its type does not say it holds one
    fn is_open(field: &FieldSymbol) -> bool {
        field.r#type().as_type_parameter().is_some()
    }

    // What puts a struct where only an address of its own says
    fn stores_struct(ip: &BytecodeInstruction) -> bool {
        matches!(ip.op, Op::FieldStore | Op::ArrayStore | Op::StaticStore) && ip.r#type.kind == BytecodeTypeKind::Struct
    }

    // The struct the next instruction puts where an address points, when that is what it does
    fn stored_next(&self, address: &BytecodeInstruction) -> Option<TypeSymbol> {
        let store = self.lowering.get(self.at + 1).filter(|next| next.op == Op::StructStore && Self::reads(&next.args()[0], address))?;
        bridge::type_symbol(store.symbol.as_ref())
    }

    fn address_of_static(&mut self, to: i32, field: &FieldSymbol, word: *mut u64) {
        self.emit(h!(ForgeStructs::address_of_static), to, 0, 0, None, None, 0);
        let last = self.code.len() - 1;
        let is_plain = RuntimeLayout::plain_struct(Some(&field.r#type())).is_some();
        self.code[last].instruction.table = if is_plain { word.wrapping_sub(1) } else { word } as *mut i64;
    }

    // A struct copied into where an operand says: a local, an address, or a struct read from somewhere
    fn store_struct(&mut self, into: &BytecodeOperand, value: &BytecodeOperand, r#type: Option<&TypeSymbol>) -> bool {
        let Some(r#type) = r#type else {
            return self.fail("a struct copy of no struct");
        };

        let is_register = into.kind() == OperandKind::Register;
        let local = if is_register { self.slot_of_register.get(&into.index()).map(|&slot| self.frame_slot(slot)) } else { None };
        if RuntimeLayout::is_plain(r#type) {
            if let Some(kept) = self.frame_struct_of(into).map(|kept| kept.0).or_else(|| self.kept_word(into)) {
                return self.keep(kept, value, r#type);
            }

            let target = local.unwrap_or_else(|| self.word(into));
            let is_open = is_register && self.open_statics.contains(&into.index());
            return self.put_struct(target, value, Some(r#type), is_open);
        }

        let from = self.word(value);
        if let Some(local) = local {
            self.emit(h!(ForgeStructs::store_local), 0, 0, local, None, None, from);
            return true;
        }

        let target = self.word(into);
        if target < 0 {
            return self.fail("a struct copy into nothing");
        }

        if self.is_address(into) && !self.is_self(into) {
            return self.put_struct(target, value, Some(r#type), false);
        }

        self.emit(h!(ForgeStructs::store_into), 0, target, 0, None, None, from);
        true
    }

    // A struct copied over one kept in the frame
    fn keep(&mut self, kept: i32, value: &BytecodeOperand, r#type: &TypeSymbol) -> bool {
        if let Some((source, _)) = self.frame_struct_of(value) {
            self.emit(h!(ForgeStructs::copy_words), kept, source, Self::values_of(r#type), None, None, 0);
            return true;
        }

        // A static declared a type parameter holds no struct until the first is put there
        let may_be_nothing = value.kind() == OperandKind::Register && self.register_ops.get(&value.index()) == Some(&Op::StaticLoad);
        let from = self.word(value);
        if from < 0 {
            return self.fail("a struct copy of nothing");
        }

        self.emit(h!(ForgeStructs::load_words), may_be_nothing as i32, from, kept, None, None, Self::values_of(r#type));
        self.name_places(r#type);
        true
    }

    // Where the values of the struct the instruction copies are in memory
    fn name_places(&mut self, r#type: &TypeSymbol) {
        let last = self.code.len() - 1;
        self.code[last].instruction.table = self.module.places_of(r#type) as *mut i64;
    }

    // A struct copied to where a word of the frame is the address of. is_open: what is there is a word that points at it
    fn put_struct(&mut self, target: i32, value: &BytecodeOperand, r#type: Option<&TypeSymbol>, is_open: bool) -> bool {
        let from = self.word(value);
        let Some(r#type) = r#type.filter(|_| target >= 0 && from >= 0) else {
            return self.fail("a struct copy into nothing");
        };

        if !RuntimeLayout::is_plain(r#type) {
            self.emit(h!(ForgeStructs::store_at), 0, target, 0, None, None, from);
        } else if is_open {
            let class = self.module.type_id(r#type);
            self.emit(h!(ForgeStructs::store_plain_at), 0, target, class, None, None, from);
        } else if let Some((kept, _)) = self.frame_struct_of(value) {
            self.emit(h!(ForgeStructs::save_words), 0, target, Self::values_of(r#type), None, None, kept);
            self.name_places(r#type);
        } else {
            self.emit(h!(ForgeStructs::move_words), 0, target, Self::bytes_of(r#type), None, None, from);
        }

        true
    }

    // A store through an address, at the width of what is stored (the slot rules)
    fn store_through(&mut self, ip: &BytecodeInstruction, value: i32, address: i32) -> bool {
        if address < 0 {
            return self.fail("a store through an address the core cannot read");
        }

        let handler = match ip.r#type.kind {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => h!(ForgeStructs::store_at_cell::<ByteElement>),
            BytecodeTypeKind::I32 => h!(ForgeStructs::store_at_cell::<IntElement>),
            BytecodeTypeKind::F32 => h!(ForgeStructs::store_at_cell::<SingleElement>),
            BytecodeTypeKind::F64 => h!(ForgeStructs::store_at_word_real::<Double64>),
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

        // A struct's address is the struct itself, and so is a struct method's self
        let from = &ip.args()[0];
        let is_open = from.kind() == OperandKind::Register && self.open_statics.contains(&from.index());
        if ip.r#type.kind == BytecodeTypeKind::Struct && (self.is_self(from) || Self::plain_of(&ip.r#type).is_some() && !is_open) {
            self.emit(h!(ForgeOps::copy::<Whole>), to, address, 0, None, None, 0);
            return true;
        }

        if if is_float { !ip.r#type.is_float() } else { ip.r#type.is_float() && ip.result_is_slot } {
            return false;
        }

        let handler = match (ip.r#type.kind, width) {
            (BytecodeTypeKind::I1 | BytecodeTypeKind::I8, _) => h!(ForgeStructs::load_at_cell::<ByteElement, Whole>),
            (BytecodeTypeKind::I32, 1) => h!(ForgeStructs::load_at_cell::<IntElement, ByteWide>),
            (BytecodeTypeKind::I32, _) => h!(ForgeStructs::load_at_cell::<IntElement, Whole>),
            (BytecodeTypeKind::F32, _) => h!(ForgeStructs::load_at_cell::<SingleElement, Whole>),
            (BytecodeTypeKind::F64, 4) => h!(ForgeStructs::load_at_real::<Single32>),
            (BytecodeTypeKind::F64, _) => h!(ForgeStructs::load_at_real::<Double64>),
            (_, 4) => h!(ForgeStructs::load_at::<Int32Wide>),
            (_, 1) => h!(ForgeStructs::load_at::<ByteWide>),
            _ => h!(ForgeStructs::load_at::<Whole>),
        };
        self.emit(handler, to, address, 0, None, None, 0);
        true
    }

    // Structs kept in the frame, each where its block starts: a local of a struct type, or one just made, whose every use is
    // reading or writing what is in it, copying it whole, passing it to a call (which copies it, or reads it in place for a
    // struct's own method), boxing it (a copy) or returning it (a copy on the heap). Anything else leaves it on the heap. A
    // struct inside one is in its block, so the same is asked of every register one is read into. The blocks go after the
    // slots; the words they take.
    fn find_frame_structs(&mut self, first: i32) -> i32 {
        let codes = self.codes.clone();
        let mut candidates: BTreeMap<i32, TypeSymbol> = BTreeMap::new();
        for ip in codes.iter().flat_map(|code| code.iter()) {
            let found = match ip.op {
                Op::Alloca if ip.r#type.kind == BytecodeTypeKind::Struct => {
                    self.slot_of_register.get(&ip.result).copied().zip(ip.r#type.aggregate.clone())
                }
                Op::New if ip.has_result() && !ip.result_is_slot => bridge::type_symbol(ip.symbol.as_ref())
                    .filter(|t| t.aggregate_kind() == AggregateKind::Struct)
                    .map(|made| (!ip.result, made)),
                _ => None,
            };
            let Some((key, r#type)) = found else { continue };
            if !RuntimeLayout::is_plain(&r#type) || RuntimeLayout::of(&r#type).size() > Self::LARGEST_KEPT {
                continue;
            }

            if key >= 0 {
                self.local_structs.insert(key, r#type.clone());
            }

            candidates.insert(key, r#type);
        }

        if candidates.is_empty() {
            return 0;
        }

        self.find_parts(&candidates);
        let mut addressed: HashSet<i32> = HashSet::new();
        for ip in codes.iter().flat_map(|code| code.iter()) {
            if ip.op == Op::Alloca {
                continue;
            }

            // Given a struct as it is, not a copy of it: it holds that one from here on
            if ip.has_result() && ip.result_is_slot {
                candidates.remove(&ip.result);
            }

            let called = matches!(ip.op, Op::Call | Op::CallVirt | Op::CallIface | Op::Invoke);
            for (k, operand) in ip.args().iter().enumerate() {
                let address = if operand.kind() == OperandKind::Register { self.part_addresses.get(&operand.index()) } else { None };
                let (key, is_kept, is_pointed);
                if let Some(address) = address {
                    key = address.key;
                    is_pointed = called;
                    is_kept = called
                        || match ip.op {
                            Op::Load => address.inside.is_none() || self.is_part(ip),
                            Op::Store => k == 1 && address.inside.is_none(),
                            Op::StructStore => k == 0 && address.inside.is_some(),
                            _ => false,
                        };
                } else if let Some(part) = self.part_of(operand).filter(|part| candidates.contains_key(&part.key)) {
                    key = part.key;
                    is_pointed = called || matches!(ip.op, Op::Box | Op::StringOf) || (ip.op == Op::StructStore && k == 1 && self.to_open_static(ip));
                    is_kept = is_pointed
                        || match ip.op {
                            Op::Load => self.is_part(ip),
                            Op::FieldLoad => ip.r#type.kind != BytecodeTypeKind::Struct || self.is_part(ip),
                            Op::FieldAddr => ip.has_result() && !ip.result_is_slot && self.part_addresses.contains_key(&ip.result),
                            Op::FieldStore => k == 0,
                            Op::StructStore => true,

                            // One made to be handed back is made on the heap
                            Op::Ret => key >= 0 || part.offset > 0,
                            _ => false,
                        };
                } else {
                    continue;
                }

                if !is_kept {
                    candidates.remove(&key);
                }

                if is_pointed {
                    addressed.insert(key);
                }
            }
        }

        let mut words = 0;
        for (key, r#type) in candidates {
            let addressed = addressed.contains(&key);
            let taken = if addressed { ForgeCells::words_of(Self::bytes_of(&r#type)) } else { Self::values_of(&r#type) };
            self.frame_structs.insert(key, FrameStruct { base: first + words, r#type, addressed });
            words += 1 + taken;
        }

        words
    }

    // A struct of more words than this is on the heap: a frame is cleared and entered at every call
    const LARGEST_KEPT: i32 = 128;

    // The registers that are a struct that may be kept, or one inside it, or the address of something in it
    fn find_parts(&mut self, candidates: &BTreeMap<i32, TypeSymbol>) {
        let codes = self.codes.clone();
        let mut changed = true;
        while changed {
            changed = false;
            for ip in codes.iter().flat_map(|code| code.iter()) {
                if !matches!(ip.op, Op::Load | Op::FieldLoad | Op::FieldAddr | Op::New)
                    || !ip.has_result()
                    || ip.result_is_slot
                    || self.parts.contains_key(&ip.result)
                    || self.part_addresses.contains_key(&ip.result)
                {
                    continue;
                }

                if ip.op == Op::New {
                    let Some(made) = candidates.get(&!ip.result) else { continue };
                    self.parts.insert(ip.result, Part { key: !ip.result, offset: 0, r#type: made.clone() });
                    changed = true;
                    continue;
                }

                let Some(from) = ip.args().first() else { continue };
                if ip.op == Op::Load && from.kind() == OperandKind::Register {
                    if let Some(address) = self.part_addresses.get(&from.index()).cloned() {
                        let Some(held) = address.inside else { continue };
                        self.parts.insert(ip.result, Part { key: address.key, offset: address.word, r#type: held });
                        changed = true;
                        continue;
                    }
                }

                let Some(part) = self.part_of(from).filter(|part| candidates.contains_key(&part.key)) else { continue };
                if ip.op == Op::Load {
                    self.parts.insert(ip.result, part);
                } else {
                    let Some(word) = Self::field_word(ip) else { continue };
                    let inside = bridge::field_symbol(ip.symbol.as_ref()).and_then(|field| RuntimeLayout::plain_struct(Some(&field.r#type())));
                    let at = part.offset + if inside.is_none() { word } else { word - 1 };
                    if ip.op == Op::FieldAddr {
                        self.part_addresses.insert(ip.result, PartAddress { key: part.key, word: at, inside });
                    } else if let Some(inside) = inside {
                        self.parts.insert(ip.result, Part { key: part.key, offset: at, r#type: inside });
                    } else {
                        continue;
                    }
                }

                changed = true;
            }
        }
    }

    fn is_part(&self, ip: &BytecodeInstruction) -> bool {
        ip.has_result() && !ip.result_is_slot && self.parts.contains_key(&ip.result)
    }

    fn to_open_static(&self, ip: &BytecodeInstruction) -> bool {
        ip.args()[0].kind() == OperandKind::Register && self.open_statics.contains(&ip.args()[0].index())
    }

    // A field of a kept struct is a word of this frame: what only reads it reads it there, as long as nothing writes it
    // before the last of them, and what is worked out only to be put in it is worked out there, as long as nothing looks at
    // it before it is put
    fn find_in_place(&mut self) {
        for b in 0..self.blocks.len() {
            let block = self.blocks[b].clone();
            let code = self.codes[b].clone();
            for i in 0..code.len() {
                let ip = &code[i];
                if ip.op != Op::FieldLoad || !ip.has_result() || ip.result_is_slot || ip.r#type.kind == BytecodeTypeKind::Struct {
                    continue;
                }

                let Some(word) = self.field_of_kept(ip) else { continue };
                let last = self.last_read(ip.result, &block);
                if last > i as i32 && !(i + 1..=last as usize).any(|k| self.touches(&code[k], word, false)) {
                    self.in_place.insert(ip.result, word);
                }
            }

            for at in 1..code.len() {
                let store = &code[at];
                if store.op != Op::FieldStore
                    || store.args()[1].kind() != OperandKind::Register
                    || self.in_place.contains_key(&store.args()[1].index())
                {
                    continue;
                }

                let Some(word) = self.field_of_kept(store) else { continue };
                let register = store.args()[1].index();
                let makes = |ip: &BytecodeInstruction| ip.has_result() && !ip.result_is_slot && ip.result == register;
                let maker = code[..at].iter().rev().find(|ip| makes(ip) || ip.unwind.is_some() || self.touches(ip, word, true));
                if let Some(maker) = maker {
                    if makes(maker)
                        && maker.unwind.is_none()
                        && Self::works_out_once(maker.op)
                        && maker.r#type.kind == store.r#type.kind
                        && self.reads_of(maker) == 1
                        && self.last_read(register, &block) == at as i32
                    {
                        self.in_place.insert(register, word);
                    }
                }
            }
        }
    }

    // The frame word of the field an instruction reads or writes, when it is one of a kept struct
    fn field_of_kept(&self, ip: &BytecodeInstruction) -> Option<i32> {
        let (base, _) = self.frame_struct_of(&ip.args()[0])?;
        Some(base + Self::field_word(ip)?)
    }

    // What reads all its operands and then writes its result, at the width of its type
    fn works_out_once(op: Op) -> bool {
        matches!(op, Op::Add | Op::Sub | Op::Mul | Op::AddReal | Op::SubReal | Op::MulReal | Op::DivReal)
    }

    // The last instruction of a block that reads a register, or -1 when another block reads it
    fn last_read(&self, register: i32, block: &BlockRef) -> i32 {
        let Some(sites) = self.read_sites.get(&(OperandKind::Register, register)) else { return -1 };
        if sites.iter().any(|(site, _)| site != block) {
            return -1;
        }

        sites.iter().map(|&(_, at)| at).max().unwrap_or(-1)
    }

    // Whether every word of a kept struct is written after here, in this block, before any is read: no zero is ever seen
    fn is_filled(&self, key: i32, kept: &FrameStruct, code: &[BytecodeInstruction], from: usize) -> bool {
        let mut empty: HashSet<i32> = (kept.base + 1..kept.base + RuntimeLayout::of(&kept.r#type).size()).collect();
        for ip in code[from..].iter() {
            if empty.is_empty() {
                return true;
            }

            if ip.op == Op::Alloca {
                continue;
            }

            if ip.unwind.is_some() || (ip.op == Op::New && ip.has_result() && !ip.result_is_slot && !ip.result == key) {
                return false;
            }

            if ip.op == Op::StructStore && self.part_of(&ip.args()[0]).is_some_and(|whole| whole.offset == 0 && whole.key == key) {
                return self.part_of(&ip.args()[1]).map(|from| from.key) != Some(key);
            }

            let mut written = None;
            if ip.op == Op::FieldStore {
                written = self.field_of_kept(ip);
            }

            if written.is_none() && ip.has_result() && !ip.result_is_slot && Self::works_out_once(ip.op) {
                written = self.in_place.get(&ip.result).copied();
            }

            if empty.iter().any(|&word| Some(word) != written && self.touches(ip, word, true)) {
                return false;
            }

            for operand in ip.args() {
                let read = if operand.kind() == OperandKind::Register { self.in_place.get(&operand.index()).copied() } else { None };
                if read.is_some_and(|word| empty.contains(&word)) && !(ip.op == Op::FieldStore && read == written) {
                    return false;
                }
            }

            if let Some(word) = written {
                empty.remove(&word);
            }
        }

        empty.is_empty()
    }

    // Whether an instruction may write a word of a kept struct (or read it, when that is asked too)
    fn touches(&self, ip: &BytecodeInstruction, word: i32, reads: bool) -> bool {
        if ip.op == Op::New && ip.has_result() && !ip.result_is_slot && self.holds(!ip.result, word) {
            return true;
        }

        let called = matches!(
            ip.op,
            Op::Call | Op::CallVirt | Op::CallIface | Op::CallDelegate | Op::Invoke | Op::DynamicCall | Op::DynamicInvoke
        );
        for (k, operand) in ip.args().iter().enumerate() {
            if operand.kind() == OperandKind::Register {
                if self.part_addresses.get(&operand.index()).is_some_and(|address| self.holds(address.key, word)) {
                    return true;
                }

                if reads && self.in_place.get(&operand.index()) == Some(&word) {
                    return true;
                }
            }

            let Some(part) = self.part_of(operand).filter(|part| self.holds(part.key, word)) else { continue };

            // Another field of it, or a struct inside it read into a register, is nothing to this one
            let touched = match ip.op {
                Op::FieldLoad | Op::FieldStore if k == 0 && ip.r#type.kind != BytecodeTypeKind::Struct => {
                    let field = Self::field_word(ip).map(|field| self.frame_structs[&part.key].base + part.offset + field);
                    field == Some(word) && (reads || ip.op == Op::FieldStore)
                }
                Op::StructStore => k == 0 || reads,
                Op::Load | Op::FieldLoad | Op::FieldAddr => false,
                _ => called || reads,
            };
            if touched {
                return true;
            }
        }

        false
    }

    fn holds(&self, key: i32, word: i32) -> bool {
        self.frame_structs
            .get(&key)
            .is_some_and(|kept| !kept.addressed && word >= kept.base && word < kept.base + RuntimeLayout::of(&kept.r#type).size())
    }

    // The struct that may be kept an operand names, and where in it: a local (the slot itself, or the register its alloca
    // made), or a register one was read into
    fn part_of(&self, operand: &BytecodeOperand) -> Option<Part> {
        let slot = match operand.kind() {
            OperandKind::Slot => operand.index(),
            OperandKind::Register => {
                if let Some(part) = self.parts.get(&operand.index()) {
                    return Some(part.clone());
                }

                *self.slot_of_register.get(&operand.index())?
            }
            _ => return None,
        };
        self.local_structs.get(&slot).map(|r#type| Part { key: slot, offset: 0, r#type: r#type.clone() })
    }

    // The struct kept in the frame an operand names, if it names one: where its block starts
    fn frame_struct_of(&self, operand: &BytecodeOperand) -> Option<(i32, TypeSymbol)> {
        let part = self.part_of(operand)?;
        self.frame_structs.get(&part.key).filter(|kept| !kept.addressed).map(|kept| (kept.base + part.offset, part.r#type))
    }

    // The kept struct a register is, by where its block starts
    fn kept_part(&self, ip: &BytecodeInstruction) -> Option<i32> {
        if !ip.has_result() || ip.result_is_slot {
            return None;
        }

        let part = self.parts.get(&ip.result)?;
        self.frame_structs.get(&part.key).filter(|kept| !kept.addressed).map(|kept| kept.base + part.offset)
    }

    // The frame word an address is of, when it is one in a kept struct
    fn kept_word(&self, operand: &BytecodeOperand) -> Option<i32> {
        if operand.kind() == OperandKind::Register { self.kept_address(operand.index()) } else { None }
    }

    fn kept_address(&self, register: i32) -> Option<i32> {
        let address = self.part_addresses.get(&register)?;
        self.frame_structs.get(&address.key).filter(|kept| !kept.addressed).map(|kept| kept.base + address.word)
    }

    // A struct made where it is kept, all zeros; false when it is not kept
    fn keep_struct(&mut self, key: i32, to: i32, code: &[BytecodeInstruction], at: usize) -> bool {
        let Some(kept) = self.frame_structs.get(&key).cloned() else {
            return false;
        };

        if !kept.addressed && self.is_filled(key, &kept, code, at + 1) {
            return true;
        }

        if kept.addressed {
            let words = ForgeCells::words_of(Self::bytes_of(&kept.r#type));
            self.emit((ForgeStructs::frame_struct, "kept struct"), to, words, kept.base, None, None, 0);
        } else {
            self.emit((ForgeStructs::frame_struct_local, "kept words"), to, Self::values_of(&kept.r#type), kept.base, None, None, 0);
        }

        true
    }

    // A struct or an object on the heap, the structs inside it made with it
    fn new_struct(&mut self, r#type: &TypeSymbol, to: i32) {
        let is_deep = !ForgeStructStorage::of(r#type).nested.is_empty();
        let handler = if is_deep { h!(ForgeStructs::new_deep) } else { h!(ForgeOps::new_object) };
        let d = self.module.type_id(r#type);
        self.emit(handler, to, 0, 1 + ForgeCells::words_of(Self::bytes_of(r#type)), None, None, d);
    }

    // A field of a kept struct, where this instruction's result goes
    fn copy_word(&mut self, ip: &BytecodeInstruction, word: i32) -> bool {
        let (mut width, mut is_float) = (0, false);
        let to = self.destination(ip, &mut width, &mut is_float);
        if ip.r#type.is_float() {
            if ip.result_is_slot && !is_float {
                return false;
            }

            let handler = if width == 4 && is_float { h!(ForgeOps::copy_real::<Single32>) } else { h!(ForgeOps::copy_real::<Double64>) };
            self.emit(handler, to, word, 0, None, None, 0);
            return true;
        }

        if is_float {
            return false;
        }

        self.emit(Self::fit_copy(width), to, word, 0, None, None, 0);
        true
    }

    // The object a field is asked of, and how far into it what is asked is: the operand itself, or what it is inside
    fn holder(&self, operand: &BytecodeOperand, word: i32) -> (i32, i32, Option<FieldSymbol>) {
        let inside = if operand.kind() == OperandKind::Register { self.insides.get(&operand.index()) } else { None };
        inside.map_or((word, 0, None), |(holder, from, first)| (*holder, *from, Some(first.clone())))
    }

    // How many bytes into an object the struct a field holds is, when it is in the object's own words
    fn inside_of(ip: &BytecodeInstruction) -> Option<i32> {
        let field = bridge::field_symbol(ip.symbol.as_ref()).filter(|field| !field.is_static())?;
        RuntimeLayout::plain_struct(Some(&field.r#type()))?;
        Self::field_word(ip)?;
        Some(ForgeCells::offset_of(Self::place_of(ip)) - 8)
    }

    // Whether a register is first read by a field of it, in this block, with nothing in between that does anything but work
    // a number out: what its own instruction would have faulted with is then faulted with there
    fn is_read_next(&self, ip: &BytecodeInstruction) -> bool {
        for next in self.lowering[self.at + 1..].iter() {
            if next.unwind != ip.unwind {
                return false;
            }

            if matches!(next.op, Op::FieldLoad | Op::FieldStore) && Self::reads(&next.args()[0], ip) {
                return Self::inside_of(next).is_none() || !self.whole.contains(&next.result);
            }

            if !Self::works_out_once(next.op) && !matches!(next.op, Op::ConstInt | Op::ConstBool | Op::ConstFloat) {
                return false;
            }
        }

        false
    }

    // A copy into a field of this type, narrowed as the field is
    fn narrowed_copy(r#type: &BytecodeType) -> Named {
        match r#type.kind {
            BytecodeTypeKind::I32 => h!(ForgeOps::copy::<Int32Wide>),
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => h!(ForgeOps::copy::<ByteWide>),
            BytecodeTypeKind::F32 => h!(ForgeOps::copy_real::<Single32>),
            _ => h!(ForgeOps::copy::<Whole>),
        }
    }

    // The member an `any` is asked for, by its name's id
    fn name_dynamic(&mut self, ip: &BytecodeInstruction) {
        let name = ip.site_target.as_ref().and_then(|t| t.downcast_ref::<String>()).cloned().expect("a member's name");
        let last = self.code.len() - 1;
        self.code[last].instruction.table = ForgeExceptions::name(&name) as isize as *mut i64;
    }

    fn name_field(&mut self, field: &FieldSymbol) {
        let last = self.code.len() - 1;
        self.code[last].instruction.table = ForgeExceptions::name(field.name()) as isize as *mut i64;
    }

    // The word of an object a field is at: after the type id, where RuntimeLayout puts it, which is the
    // same in every class deriving from the one that declared it (a base's fields come first)
    fn field_word(ip: &BytecodeInstruction) -> Option<i32> {
        let field = bridge::field_symbol(ip.symbol.as_ref()).filter(|f| !f.is_static())?;
        let owner = bridge::container_type(field.container())?;
        Some(RuntimeLayout::word_of(Some(&owner), &field)).filter(|&word| word >= 0)
    }

    // Where a field is in memory, of an instruction field_word finds one for
    fn place_of(ip: &BytecodeInstruction) -> i32 {
        let Some(field) = bridge::field_symbol(ip.symbol.as_ref()) else { return -1 };
        RuntimeLayout::place_of(bridge::container_type(field.container()).as_ref(), &field)
    }

    // A virtual or interface call: the callee found through the receiver's type id in a table of
    // every class's override (ForgeModule.DispatchTable)
    fn lower_virtual_call(&mut self, ip: &BytecodeInstruction) -> bool {
        let method = bridge::method_symbol(ip.symbol.as_ref());
        let Some(method) = method.filter(|_| !ip.args().is_empty()) else {
            return self.fail("a virtual call with no method");
        };

        // A struct says what it is here, not when it runs: the method is its class's own
        if let Some(held) = self.struct_of(&ip.args()[0]).filter(RuntimeLayout::is_plain) {
            let Some(own) = self.module.r#override(&held, &method) else {
                return self.fail(format!("a call of '{}' on a struct that has none", method.name()));
            };

            return self.lower_direct(ip, &own);
        }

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

        self.lower_direct(ip, &target)
    }

    fn lower_direct(&mut self, ip: &BytecodeInstruction, target: &FunctionRef) -> bool {
        let mut why = None;
        let callee = self.module.prepare(target, &mut why);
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
        ForgeHandlers::library(handler);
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
        ForgeHandlers::library(handler);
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
        ForgeHandlers::library(handler);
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

// A struct kept in the frame: where its block starts, its class, and whether anything takes its address (rather than only
// reading, writing and copying its words)
#[derive(Clone)]
struct FrameStruct {
    base: i32,
    r#type: TypeSymbol,
    addressed: bool,
}

// A kept struct or one inside it: which, how many words into it, and of what class
#[derive(Clone)]
struct Part {
    key: i32,
    offset: i32,
    r#type: TypeSymbol,
}

// The address of a word of a kept struct, and the class of the struct it holds, if it does
#[derive(Clone)]
struct PartAddress {
    key: i32,
    word: i32,
    inside: Option<TypeSymbol>,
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
