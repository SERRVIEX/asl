use crate::semantics::net_map::{NetMap, NetSet};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

use super::bytecode_type::BytecodeType;
use super::op::{Op, Ops};
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{MethodSymbol, ParameterSymbol, Symbol, TypeSymbol};
use crate::source::Span;

/// One shared, mutable node of the bytecode graph, compared and hashed by identity.
///
/// A block is named by every branch that targets it, by every instruction it covers as a handler and
/// by the function that holds it; a function by the module and by the builder emitting into it. The
/// C# shares references; this is that reference: equal only to itself, as a key or anywhere else.
pub struct Shared<T>(Rc<RefCell<T>>);

impl<T> Shared<T> {
    /// Shares a node.
    pub fn new(value: T) -> Shared<T> {
        Shared(Rc::new(RefCell::new(value)))
    }

    /// Whether two handles name the same node.
    pub fn ptr_eq(a: &Shared<T>, b: &Shared<T>) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }

    /// The address that is the node's identity.
    pub fn as_ptr(&self) -> *const RefCell<T> {
        Rc::as_ptr(&self.0)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Shared<T> {
        Shared(Rc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = RefCell<T>;

    fn deref(&self) -> &RefCell<T> {
        &self.0
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Shared<T>) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Eq for Shared<T> {}

impl<T> Hash for Shared<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Rc::as_ptr(&self.0) as *const () as usize).hash(state);
    }
}

impl<T> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Shared({:p})", Rc::as_ptr(&self.0))
    }
}

/// A block, as branches, handlers and its function name it.
pub type BlockRef = Shared<BytecodeBlock>;

/// A function, as the module and the builder name it.
pub type FunctionRef = Shared<BytecodeFunction>;

/// What a site cache holds (`object?` in the C#): whatever the runtime that filled it decided.
pub type SiteObject = Rc<dyn Any>;

/// What an operand names.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OperandKind {
    /// Nothing.
    #[default]
    None,

    /// A virtual register, defined once by the instruction that produced it.
    Register,

    /// One of the function's parameters.
    Parameter,

    /// A block, for a branch.
    Block,

    /// A field, method or type the instruction names.
    Symbol,

    /// A frame slot, read in place.
    ///
    /// A third of everything an interpreter like this executes is otherwise a `load`: every local
    /// lives in a slot and every read of one is an instruction. A slot operand is that same read, done
    /// by the instruction that wanted the value. The `alloca` still exists — a local whose
    /// address is taken still needs one — and this is only how a plain read of it is spelled.
    Slot,

    /// An integer constant the instruction carries.
    ///
    /// `const 17179869183` followed by `and` is two instructions to do one thing, and the
    /// first of them is most of the instructions in code that masks or multiplies by a constant —
    /// which is most arithmetic.
    Immediate,

    /// A floating-point constant the instruction carries.
    ImmediateReal,
}

/// The one reference an operand may carry: the block or the symbol, never both.
#[derive(Clone)]
enum OperandReference {
    Block(BlockRef),
    Symbol(Symbol),
}

/// One operand of one instruction.
///
/// A register number, a constant, a block or a symbol — never two at once, because what an operand IS
/// is decided by its kind and every read of it is already gated on that. The block and the symbol
/// share one reference field for the same reason the C++ shares a union: an operand that carried a
/// field for each would be twice the size, and a handful of them sit inside every instruction.
#[derive(Clone, Default)]
pub struct BytecodeOperand {
    reference: Option<OperandReference>,

    kind: OperandKind,
    index: i32,
    constant: i64,
    width: i32,
    is_float: bool,
}

impl BytecodeOperand {
    /// What it names.
    pub fn kind(&self) -> OperandKind {
        self.kind
    }

    /// The register, parameter or slot number.
    pub fn index(&self) -> i32 {
        self.index
    }

    /// The constant, for an immediate; the raw bits for a real one.
    pub fn constant(&self) -> i64 {
        self.constant
    }

    /// How many bytes a slot read touches.
    ///
    /// Without it a slot read takes the whole eight bytes while a narrow store wrote four, and the
    /// top half of a negative integer survives from whatever was there before.
    pub fn width(&self) -> i32 {
        self.width
    }

    /// Whether the bytes at a slot are a float.
    ///
    /// Four bytes that are a `float` and not an `int`: the bits do not say which.
    pub fn is_float(&self) -> bool {
        self.is_float
    }

    /// The block, for [`OperandKind::Block`].
    pub fn block(&self) -> Option<BlockRef> {
        match &self.reference {
            Some(OperandReference::Block(block)) => Some(block.clone()),
            _ => None,
        }
    }

    /// The symbol, for [`OperandKind::Symbol`].
    pub fn symbol(&self) -> Option<Symbol> {
        match &self.reference {
            Some(OperandReference::Symbol(symbol)) => Some(symbol.clone()),
            _ => None,
        }
    }

    /// Whether it names nothing.
    pub fn is_none(&self) -> bool {
        self.kind == OperandKind::None
    }

    /// The real value of an [`OperandKind::ImmediateReal`].
    pub fn real_value(&self) -> f64 {
        f64::from_bits(self.constant as u64)
    }

    fn new(
        kind: OperandKind,
        index: i32,
        constant: i64,
        reference: Option<OperandReference>,
        width: i32,
        is_float: bool,
    ) -> BytecodeOperand {
        BytecodeOperand { reference, kind, index, constant, width, is_float }
    }

    /// A virtual register.
    pub fn register(index: i32) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Register, index, 0, None, 8, false)
    }

    /// One of the function's parameters; 0 is the receiver on an instance method.
    pub fn parameter(index: i32) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Parameter, index, 0, None, 8, false)
    }

    /// A frame slot, read in place: `width` bytes of it, a float when `is_float` (false by default).
    pub fn slot(index: i32, width: i32, is_float: bool) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Slot, index, 0, None, width, is_float)
    }

    /// An integer constant.
    pub fn immediate(constant: i64) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Immediate, 0, constant, None, 8, false)
    }

    /// A floating-point constant.
    pub fn immediate_real(constant: f64) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::ImmediateReal, 0, constant.to_bits() as i64, None, 8, true)
    }

    /// A branch target.
    pub fn for_block(block: &BlockRef) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Block, 0, 0, Some(OperandReference::Block(block.clone())), 8, false)
    }

    /// Something the instruction names: the field, method or type.
    pub fn for_symbol(symbol: Symbol) -> BytecodeOperand {
        BytecodeOperand::new(OperandKind::Symbol, 0, 0, Some(OperandReference::Symbol(symbol)), 8, false)
    }
}

impl fmt::Display for BytecodeOperand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            OperandKind::Register => write!(f, "%{}", self.index),
            OperandKind::Parameter => write!(f, "arg{}", self.index),
            OperandKind::Slot => write!(f, "[{}:{}{}]", self.index, self.width, if self.is_float { "f" } else { "" }),
            OperandKind::Immediate => write!(f, "{}", self.constant),
            OperandKind::ImmediateReal => f.write_str(&format_real_round_trip(self.real_value())),
            OperandKind::Block => match self.block() {
                Some(block) => f.write_str(block.borrow().name()),
                None => f.write_str("<block>"),
            },
            OperandKind::Symbol => match self.symbol() {
                Some(symbol) => write!(f, "{}", symbol.name()),
                None => f.write_str("<symbol>"),
            },
            _ => f.write_str("-"),
        }
    }
}

impl fmt::Debug for BytecodeOperand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A double as .NET's `"R"` format writes it: the shortest text that reads back as the same
/// bits, `E` notation past fifteen digits, and the names .NET gives the special values.
pub(crate) fn format_real_round_trip(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }

    if value.is_infinite() {
        return if value > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }

    if value == 0.0 {
        return if value.is_sign_negative() { "-0".to_string() } else { "0".to_string() };
    }

    // The shortest round-trip digits, then laid out the way .NET lays them out
    let text = format!("{:e}", value);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if negative { "-" } else { "" };

    if !(-4..15).contains(&exponent) {
        let mut out = String::from(sign);
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }

        out.push_str(&format!("E{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs()));
        return out;
    }

    let mut out = String::from(sign);
    if exponent < 0 {
        out.push_str("0.");
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }

        out.push_str(&digits);
    } else {
        let point = exponent as usize + 1;
        if digits.len() <= point {
            out.push_str(&digits);
            for _ in digits.len()..point {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..point]);
            out.push('.');
            out.push_str(&digits[point..]);
        }
    }

    out
}

/// One instruction.
#[derive(Clone)]
pub struct BytecodeInstruction {
    /// Which operation.
    pub op: Op,

    /// The type this field instruction last ran against.
    ///
    /// With [`site_index`](Self::site_index), the answer to "where does this field sit" for the type
    /// that asked it last. Working it out means two dictionary lookups — one to find the type's
    /// layout, one to find the field in it — and a program that reads a field in a loop asks the same
    /// question about the same type every time round.
    ///
    /// Safe to keep here, unlike anything about a *run*, because a layout is decided by the
    /// symbols and not by whoever is executing them: two runtimes sharing this module would work out
    /// the same number. A site that sees a second type simply misses and asks again.
    pub site_type: Option<SiteObject>,

    /// Where the field sat in [`site_type`](Self::site_type).
    pub site_index: i32,

    /// Whose runtime the site's cached answer belongs to.
    ///
    /// Where `site_type` and `site_index` hold something a runtime worked out rather than something
    /// the symbols decide — the block a type's statics actually live in — the answer is only good for
    /// the runtime that made it. Two runtimes sharing this module would each find the other's block
    /// here and read a heap belonging to somebody else, so the one that made the entry is recorded and
    /// the other simply misses and asks again.
    pub site_owner: Option<SiteObject>,

    /// The method a virtual call resolved to for [`site_type`](Self::site_type).
    ///
    /// Resolving one means walking the receiver's chain and comparing a name and a signature at every
    /// member of every type in it. A call in a loop asks that about the same type every time round,
    /// and the answer cannot change: a type's members are fixed once it is declared.
    pub site_target: Option<SiteObject>,

    /// The function [`site_target`](Self::site_target) compiled to.
    ///
    /// For a call that is not virtual there is nothing to resolve, so this alone is the cache and
    /// `site_type` is not consulted. Only ever set for a method with a body that is not an
    /// intrinsic, so a site holding one can go straight to the frame.
    pub site_callee: Option<SiteObject>,

    /// The register this defines, or [`NO_RESULT`](Self::NO_RESULT).
    ///
    /// One definition per register, always — which is what lets the verifier check
    /// use-before-definition by walking rather than by solving. When `result_is_slot` is
    /// set this is a frame slot instead, and the instruction writes its result straight into the
    /// local rather than into a register a `store` then copies out of.
    pub result: i32,

    /// Whether [`result`](Self::result) is a frame slot rather than a register.
    pub result_is_slot: bool,

    /// How wide that slot is, and whether it holds a float.
    ///
    /// Taken from the local's own `alloca`, and **not** the same question as the
    /// instruction's own type: a comparison of two floats is typed real and produces a one-byte
    /// bool. Asking the instruction writes eight bytes over a local that is then read back one byte
    /// wide, and every such local reads as false. Zero means the full width.
    pub result_slot_width: i32,

    /// Whether the slot the result goes into holds a float.
    pub result_slot_is_float: bool,

    /// The result's type, and the type the opcode operates on.
    pub r#type: BytecodeType,

    /// What a conversion converts *from*.
    pub second_type: BytecodeType,

    /// The language type of the operand, for the instructions that need to know what a pointer is.
    pub declared_type: Option<ASLType>,

    /// Its operands.
    ///
    /// A list while it is being built and an array once it is not. The interpreter reads these on
    /// every instruction it executes, and a list costs an indirection and a bounds check that an
    /// array of exactly the right length does not — which is measurable when the loop does nothing
    /// else all day.
    pub operands: Vec<BytecodeOperand>,

    pub(crate) args: Rc<[BytecodeOperand]>,
    pub(crate) targets: Rc<[BlockRef]>,
    pub(crate) cases: Rc<[i64]>,

    /// The field, method or type it names.
    pub symbol: Option<Symbol>,

    /// The handler covering this instruction, or `None` outside any `try`.
    ///
    /// A `try` turns the *calls* inside it into invokes, which carry their unwind edge as
    /// an operand. But a division by zero is not a call, and neither is a field read through null —
    /// so a fault raised by an ordinary instruction would have no handler to reach and would leave
    /// the function, past a `catch` written around it.
    pub unwind: Option<BlockRef>,

    /// Whether an invoke is a virtual or interface call: one made inside a `try`, which
    /// must still run the override the object has rather than the method it names.
    pub dispatches: bool,

    /// An integer the instruction carries.
    pub int_constant: i64,

    /// A real the instruction carries.
    pub float_constant: f64,

    /// Text the instruction carries.
    pub text_constant: String,

    /// Where in the source it came from.
    pub span: Span,

    /// The case values of a switch.
    ///
    /// Beside the operands rather than among them, because a case value is a constant and not a
    /// register — putting constants in the operand list would make every operand-walking pass
    /// special-case it.
    pub case_values: Vec<i64>,

    /// Where each case goes.
    pub case_targets: Vec<BlockRef>,
}

impl Default for BytecodeInstruction {
    fn default() -> BytecodeInstruction {
        BytecodeInstruction {
            op: Op::Unreachable,
            site_type: None,
            site_index: 0,
            site_owner: None,
            site_target: None,
            site_callee: None,
            result: BytecodeInstruction::NO_RESULT,
            result_is_slot: false,
            result_slot_width: 0,
            result_slot_is_float: false,
            r#type: BytecodeType::default(),
            second_type: BytecodeType::default(),
            declared_type: None,
            operands: Vec::new(),
            args: Rc::from(Vec::new()),
            targets: Rc::from(Vec::new()),
            cases: Rc::from(Vec::new()),
            symbol: None,
            unwind: None,
            dispatches: false,
            int_constant: 0,
            float_constant: 0.0,
            text_constant: String::new(),
            span: Span::default(),
            case_values: Vec::new(),
            case_targets: Vec::new(),
        }
    }
}

impl BytecodeInstruction {
    /// The result index meaning "this instruction produces nothing".
    pub const NO_RESULT: i32 = -1;

    /// The operands, frozen for execution.
    pub fn args(&self) -> &[BytecodeOperand] {
        &self.args
    }

    /// The case targets, frozen for execution.
    pub fn targets(&self) -> &[BlockRef] {
        &self.targets
    }

    /// The case values, frozen for execution.
    pub fn cases(&self) -> &[i64] {
        &self.cases
    }

    /// Whether it produces a value.
    pub fn has_result(&self) -> bool {
        self.result != BytecodeInstruction::NO_RESULT
    }

    /// An instruction with nothing set: `unreachable`, producing nothing.
    pub fn new() -> BytecodeInstruction {
        BytecodeInstruction::default()
    }

    /// Takes a copy of what execution reads, so nothing walks a list to run it.
    pub fn freeze(&mut self) {
        self.args = Rc::from(self.operands.clone());
        self.targets = Rc::from(self.case_targets.clone());
        self.cases = Rc::from(self.case_values.clone());
    }
}

/// A straight run of instructions ending in exactly one terminator.
pub struct BytecodeBlock {
    /// Its position in the function.
    pub index: i32,

    name: String,

    /// Its instructions, in order.
    pub instructions: Vec<BytecodeInstruction>,

    code: Rc<[BytecodeInstruction]>,
}

impl BytecodeBlock {
    /// What it is called.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether it already ends in a terminator.
    pub fn is_terminated(&self) -> bool {
        self.instructions.last().is_some_and(|last| Ops::is_terminator(last.op))
    }

    /// The instructions, frozen for execution.
    pub fn code(&self) -> &Rc<[BytecodeInstruction]> {
        &self.code
    }

    // Both copies can hold strong references to this block or another loop member.
    pub(crate) fn clear_instructions(&mut self) {
        self.instructions.clear();
        if !self.code.is_empty() {
            self.code = Rc::from(Vec::new());
        }
    }

    /// Creates a block at `index` in the function, called `name` when printing.
    pub fn new(index: i32, name: impl Into<String>) -> BytecodeBlock {
        BytecodeBlock { index, name: name.into(), instructions: Vec::new(), code: Rc::from(Vec::new()) }
    }

    /// Takes a copy of what execution walks.
    pub fn freeze(&mut self) {
        for instruction in &mut self.instructions {
            instruction.freeze();
        }

        self.code = Rc::from(self.instructions.clone());
    }
}

/// One compiled method.
pub struct BytecodeFunction {
    next_register: i32,
    slot_limit: Cell<i32>,

    /// Its dense number, assigned when the module takes it.
    ///
    /// Everything a *runtime* works out about a function is kept in a list of the runtime's,
    /// indexed by this. Caching it on the function itself is faster to write and wrong the moment two
    /// runtimes share one module: each would overwrite the other's, and the survivor would read a
    /// table belonging to somebody else's heap.
    pub index: i32,

    symbol: Option<MethodSymbol>,
    name: String,

    /// What it returns.
    pub return_type: BytecodeType,

    /// The types of its parameters.
    ///
    /// Parameter 0 is the receiver on an instance method. Making it a real parameter rather than an
    /// implicit one means `self` needs no special case anywhere below this point.
    pub parameter_types: Vec<BytecodeType>,

    /// Their names, for printing.
    pub parameter_names: Vec<String>,

    /// Its blocks, entry first.
    pub blocks: Vec<BlockRef>,
}

impl BytecodeFunction {
    /// The method it came from.
    pub fn symbol(&self) -> Option<&MethodSymbol> {
        self.symbol.as_ref()
    }

    /// Its qualified name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many slots it can reserve.
    ///
    /// Every `alloca` the entry block opens with, added up. Worked out once and kept — unlike
    /// the runtime facts above, this one is a property of the instructions rather than of whoever is
    /// running them, and a function called seventy million times would otherwise have it re-counted
    /// seventy million times to reach a number that cannot change.
    pub fn slot_limit(&self) -> i32 {
        if self.slot_limit.get() < 0 {
            let mut limit = 0;
            if let Some(entry) = self.blocks.first() {
                for instruction in &entry.borrow().instructions {
                    if instruction.op != Op::Alloca {
                        break;
                    }

                    limit += instruction.int_constant.max(1) as i32;
                }
            }

            self.slot_limit.set(limit);
        }

        self.slot_limit.get()
    }

    pub(crate) fn invalidate_slot_limit(&self) {
        self.slot_limit.set(-1);
    }

    /// How many registers it defines.
    pub fn register_count(&self) -> i32 {
        self.next_register
    }

    /// Creates a function from the method it was generated from, under its qualified name.
    pub fn new(symbol: Option<MethodSymbol>, name: impl Into<String>) -> BytecodeFunction {
        BytecodeFunction {
            next_register: 0,
            slot_limit: Cell::new(-1),
            index: 0,
            symbol,
            name: name.into(),
            return_type: BytecodeType::default(),
            parameter_types: Vec::new(),
            parameter_names: Vec::new(),
            blocks: Vec::new(),
        }
    }

    /// Lets go of the instructions once the function is lowered (what runs is Forge's own
    /// code then); its name, symbol and signature stay.
    pub fn release_code(&mut self) {
        self.clear_blocks();
    }

    /// Adds a block at the end, called `name`.
    pub fn add_block(&mut self, name: impl Into<String>) -> BlockRef {
        let block = BlockRef::new(BytecodeBlock::new(self.blocks.len() as i32, name));
        self.blocks.push(block.clone());
        block
    }

    /// Sets how many registers it uses (a function read from a compiled file, whose registers are numbered already).
    pub fn set_register_count(&mut self, count: i32) {
        self.next_register = count;
    }

    /// Takes the next register number: a register nothing else defines.
    pub fn next_register(&mut self) -> i32 {
        let next = self.next_register;
        self.next_register += 1;
        next
    }

    // Blocks name each other (a loop's branch back, a handler), so their instructions are emptied
    // before the list lets go of them: what would otherwise be a cycle of shared blocks is freed.
    fn clear_blocks(&mut self) {
        for block in self.blocks.drain(..) {
            if let Ok(mut block) = block.try_borrow_mut() {
                block.clear_instructions();
            }
        }
    }
}

impl Drop for BytecodeFunction {
    fn drop(&mut self) {
        self.clear_blocks();
    }
}

/// Everything compiled together.
pub struct BytecodeModule {
    static_sites: i32,

    pub(crate) constructed_bases: NetSet<TypeSymbol>,
    pub(crate) dynamic_delegates: NetSet<MethodSymbol>,
    pub(crate) dynamic_parameters: NetMap<MethodSymbol, Vec<ParameterSymbol>>,
    pub(crate) dynamic_functions: NetMap<MethodSymbol, Vec<MethodSymbol>>,
    pub(crate) dynamic_methods: NetMap<(TypeSymbol, String), Vec<MethodSymbol>>,
    // System.Arrays's functions by name, as an array held in an any is asked for them: the array their first argument
    pub(crate) dynamic_array_methods: NetMap<String, Vec<MethodSymbol>>,
    // System.Types's functions by name, as a Type held in an any is asked for them: the type their first argument
    pub(crate) dynamic_type_methods: NetMap<String, Vec<MethodSymbol>>,

    name: String,

    /// Its functions, in the order they were generated.
    pub functions: Vec<FunctionRef>,

    /// The static initialisers of the generic types it uses, each made for the arguments it uses them with
    /// (`Box<string>`'s): run when it starts, after the plain ones.
    pub generic_static_initializers: Vec<MethodSymbol>,
}

impl BytecodeModule {
    /// What it is called.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The functions an `any` call enters by their parameters' names, with those parameters (the C#
    /// `DynamicParameters`).
    pub fn dynamic_parameters(&self) -> &NetMap<MethodSymbol, Vec<ParameterSymbol>> {
        &self.dynamic_parameters
    }

    /// How many access sites have been claimed.
    pub fn static_site_count(&self) -> i32 {
        self.static_sites
    }

    /// Creates a module called `name`.
    pub fn new(name: impl Into<String>) -> BytecodeModule {
        BytecodeModule {
            static_sites: 0,
            constructed_bases: NetSet::new(),
            dynamic_delegates: NetSet::new(),
            dynamic_parameters: NetMap::new(),
            dynamic_functions: NetMap::new(),
            dynamic_methods: NetMap::new(),
            dynamic_array_methods: NetMap::new(),
            dynamic_type_methods: NetMap::new(),
            name: name.into(),
            functions: Vec::new(),
            generic_static_initializers: Vec::new(),
        }
    }

    /// Adds a function from the method it came from, under its qualified name.
    pub fn add_function(&mut self, symbol: Option<MethodSymbol>, name: impl Into<String>) -> FunctionRef {
        let mut function = BytecodeFunction::new(symbol, name);
        function.index = self.functions.len() as i32;
        let function = FunctionRef::new(function);
        self.functions.push(function.clone());
        function
    }

    /// Takes a dense number for one static-access site: a number nothing else has.
    ///
    /// Nothing a runtime works out may be cached on shared code: a static's address belongs to one
    /// isolate's block, so an isolate that cached one and then ended would leave the others pointing
    /// at freed memory. The *number* is shared; everything behind it is not.
    pub fn claim_static_site(&mut self) -> i32 {
        let site = self.static_sites;
        self.static_sites += 1;
        site
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_print_as_dotnet_round_trips_them() {
        assert_eq!(format_real_round_trip(1.5), "1.5");
        assert_eq!(format_real_round_trip(100.0), "100");
        assert_eq!(format_real_round_trip(0.1), "0.1");
        assert_eq!(format_real_round_trip(-2.25), "-2.25");
        assert_eq!(format_real_round_trip(1e20), "1E+20");
        assert_eq!(format_real_round_trip(1.25e-7), "1.25E-07");
        assert_eq!(format_real_round_trip(0.0001), "0.0001");
        assert_eq!(format_real_round_trip(0.00001), "1E-05");
    }

    #[test]
    fn blocks_terminate_and_functions_count_slots() {
        let mut function = BytecodeFunction::new(None, "f");
        let entry = function.add_block("bb0");
        let register = function.next_register();
        let alloca = BytecodeInstruction { op: Op::Alloca, int_constant: 2, result: register, ..Default::default() };
        entry.borrow_mut().instructions.push(alloca);
        assert!(!entry.borrow().is_terminated());
        entry.borrow_mut().instructions.push(BytecodeInstruction { op: Op::Ret, ..Default::default() });
        assert!(entry.borrow().is_terminated());
        assert_eq!(function.slot_limit(), 2);
        assert_eq!(function.register_count(), 1);
        let operand = BytecodeOperand::for_block(&entry);
        assert_eq!(operand.to_string(), "bb0");
        assert!(operand.block().is_some_and(|b| b == entry));
    }
}
