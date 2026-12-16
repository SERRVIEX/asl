/// Every instruction the interpreter can execute.
///
/// Deliberately more opcodes than the language has operations. One `add` that asks whether its
/// operands are floating point costs one branch every time it runs; two opcodes cost none, and the
/// answer was fixed when the expression was compiled. The dispatch an interpreter already pays for
/// can carry the type for free.
///
/// The real variants are **appended** rather than placed beside their integer twins. An opcode is
/// written to a library file as its number, so inserting one in the middle renumbers every opcode
/// after it and silently changes the meaning of every file already written.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Op {
    /// An integer constant.
    ConstInt,

    /// A floating-point constant.
    ConstFloat,

    /// A boolean constant.
    ConstBool,

    /// A string constant.
    ConstString,

    /// The null reference.
    ConstNull,

    /// Reserves a frame slot for a local.
    Alloca,

    /// Reads a frame slot.
    Load,

    /// Writes a frame slot.
    Store,

    /// The address of an instance field.
    FieldAddr,

    /// Reads an instance field.
    FieldLoad,

    /// Writes an instance field.
    FieldStore,

    /// The address of a static field.
    StaticAddr,

    /// Reads a static field.
    StaticLoad,

    /// Writes a static field.
    StaticStore,

    /// Allocates an array.
    ArrayNew,

    /// The address of an element.
    ArrayAddr,

    /// Reads an element.
    ArrayLoad,

    /// Writes an element.
    ArrayStore,

    /// An array's length.
    ArrayLen,

    /// A string's length.
    StringLen,

    /// One character of a string.
    StringIndex,

    /// Copies a string into a character array.
    StringToChars,

    /// Copies a character array into a string.
    CharsToString,

    /// The runtime handle for a named type.
    TypeHandle,

    /// Addition.
    Add,

    /// Subtraction.
    Sub,

    /// Multiplication.
    Mul,

    /// Division.
    Div,

    /// Remainder.
    Rem,

    /// Negation.
    Neg,

    /// Bitwise and.
    And,

    /// Bitwise or.
    Or,

    /// Bitwise exclusive or.
    Xor,

    /// Left shift.
    Shl,

    /// Right shift.
    Shr,

    /// Bitwise complement.
    Not,

    /// Equality.
    CmpEq,

    /// Inequality.
    CmpNe,

    /// Less than.
    CmpLt,

    /// Less than or equal.
    CmpLe,

    /// Greater than.
    CmpGt,

    /// Greater than or equal.
    CmpGe,

    /// Converts between numeric types; names both ends.
    Conv,

    /// Allocates an object.
    New,

    /// Puts a value type in a reference.
    Box,

    /// Takes a value type back out of a reference.
    Unbox,

    /// A checked reference conversion.
    Cast,

    /// Whether a reference is of a type.
    IsInst,

    /// A reference conversion yielding null on failure.
    AsInst,

    /// Reads a member of an `any` by its name.
    DynamicGet,

    /// Writes a member of an `any` by its name.
    DynamicSet,

    /// An operator on two `any`s (its token kind the instruction's constant).
    DynamicBinary,

    /// Reads an item of an `any`.
    DynamicIndexGet,

    /// Writes an item of an `any`.
    DynamicIndexSet,

    /// The fields of an array of objects made one new object (`{ ...a, ...b }`).
    ObjectSpread,

    /// An `any` as a condition.
    DynamicTruthy,

    /// String equality by content.
    StrEq,

    /// String inequality by content.
    StrNe,

    /// A throw its own frame catches.
    ThrowTo,

    /// Copies a struct: the bytes move, not a pointer.
    StructStore,

    /// A direct call.
    Call,

    /// A virtual call.
    CallVirt,

    /// An interface call.
    CallIface,

    /// A call with an exception edge.
    Invoke,

    /// Makes a delegate from a target and a method.
    DelegateNew,

    /// Calls through a delegate.
    CallDelegate,

    /// Turns one value into text.
    StringOf,

    /// Joins strings.
    StringConcat,

    /// Where an unwind arrives.
    LandingPad,

    /// Continues unwinding.
    Resume,

    // 70 to 72 are no op: they were the signals' raise, connect and disconnect, which the language no longer has.
    // ASLX stores the ops by number, so they stay as members nothing emits, and the ops after them keep theirs.
    /// No op (was a signal's raise).
    Removed70,

    /// No op (was a signal's connect).
    Removed71,

    /// No op (was a signal's disconnect).
    Removed72,

    /// An unconditional branch.
    Br,

    /// A branch on a condition.
    BrIf,

    /// Compare and branch when equal.
    BrEq,

    /// Compare and branch when unequal.
    BrNe,

    /// Compare and branch when less.
    BrLt,

    /// Compare and branch when less or equal.
    BrLe,

    /// Compare and branch when greater.
    BrGt,

    /// Compare and branch when greater or equal.
    BrGe,

    /// A jump table.
    Switch,

    /// Returns.
    Ret,

    /// Raises an exception.
    Throw,

    /// Control never arrives here.
    #[default]
    Unreachable,

    /// Addition, on floating point.
    AddReal,

    /// Subtraction, on floating point.
    SubReal,

    /// Multiplication, on floating point.
    MulReal,

    /// Division, on floating point.
    DivReal,

    /// Remainder, on floating point.
    RemReal,

    /// Negation, on floating point.
    NegReal,

    /// Equality, on floating point.
    CmpEqReal,

    /// Inequality, on floating point.
    CmpNeReal,

    /// Less than, on floating point.
    CmpLtReal,

    /// Less than or equal, on floating point.
    CmpLeReal,

    /// Greater than, on floating point.
    CmpGtReal,

    /// Greater than or equal, on floating point.
    CmpGeReal,

    /// Compare and branch when equal, on floating point.
    BrEqReal,

    /// Compare and branch when unequal, on floating point.
    BrNeReal,

    /// Compare and branch when less, on floating point.
    BrLtReal,

    /// Compare and branch when less or equal, on floating point.
    BrLeReal,

    /// Compare and branch when greater, on floating point.
    BrGtReal,

    /// Compare and branch when greater or equal, on floating point.
    BrGeReal,

    /// Unsigned right shift: zeros come in from the left.
    Ushr,

    /// Calls a method of an `any` by its name (the site's), the arguments an `any[]`: found on what it
    /// holds when it runs.
    DynamicCall,

    /// Calls the function an `any` holds, the arguments an `any[]`.
    DynamicInvoke,

    /// Closes a generated iterator if the value is one.
    IteratorClose,

    /// Two functions equal, as C#'s `Delegate.Equals`: the same object and the same method (two nulls too), so
    /// `changed -= hud.onHp` finds what `changed += hud.onHp` added.
    DelegateEq,

    /// Two functions not equal: `DelegateEq`'s opposite.
    DelegateNe,
}

impl Op {
    /// The opcode with this number, or `None` past the last one (the inverse of `op as u8`).
    pub fn from_u8(value: u8) -> Option<Op> {
        Ops::all().get(value as usize).map(|row| row.op)
    }
}

/// What one opcode is: how it prints, and whether it ends a block.
///
/// * `op`: Which instruction.
/// * `text`: Its printed name.
/// * `is_terminator`: Whether a block ends with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpInfo {
    /// Which instruction.
    pub op: Op,

    /// Its printed name.
    pub text: &'static str,

    /// Whether a block ends with it.
    pub is_terminator: bool,
}

impl OpInfo {
    /// Creates a row.
    pub const fn new(op: Op, text: &'static str, is_terminator: bool) -> OpInfo {
        OpInfo { op, text, is_terminator }
    }
}

/// The opcode table.
///
/// One table read by everything that needs to know about an opcode: the printer, the terminator test,
/// the verifier. They were three hand-written lists once, which is three chances for an opcode to be
/// added to one and missed in the others — and a printer that names an opcode wrongly is a debugging
/// session spent doubting the wrong thing.
pub struct Ops;

static TABLE: [OpInfo; 109] = Ops::build();

impl Ops {
    /// How many opcodes there are.
    ///
    /// Anything indexed by opcode is sized from this, so it cannot fall off the end.
    pub fn count() -> usize {
        TABLE.len()
    }

    /// Every opcode, in order.
    pub fn all() -> &'static [OpInfo] {
        &TABLE
    }

    /// Looks up what an opcode is.
    pub fn of(op: Op) -> OpInfo {
        TABLE[op as usize]
    }

    /// The printed name of an opcode.
    pub fn name_of(op: Op) -> &'static str {
        TABLE[op as usize].text
    }

    /// Whether a block ends with this opcode.
    pub fn is_terminator(op: Op) -> bool {
        TABLE[op as usize].is_terminator
    }

    /// Whether an instruction can run user code, including implicit callbacks.
    pub(crate) fn may_call(op: Op) -> bool {
        matches!(op, Op::Call | Op::CallVirt | Op::CallIface | Op::CallDelegate | Op::Invoke
            | Op::IteratorClose | Op::DynamicCall | Op::DynamicInvoke | Op::DynamicGet | Op::DynamicSet
            | Op::DynamicIndexGet | Op::DynamicIndexSet | Op::DynamicBinary | Op::ObjectSpread | Op::StringOf)
    }

    /// Whether the result is a `bool` while the instruction's type names what it compared.
    ///
    /// Anything reasoning about the type of a RESULT has to ask this first, or it reads a comparison
    /// of two doubles as producing a double.
    pub fn is_comparison(op: Op) -> bool {
        matches!(
            op,
            Op::CmpEq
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
                | Op::CmpGeReal
                | Op::StrEq
                | Op::StrNe
                | Op::DelegateEq
                | Op::DelegateNe
                | Op::IsInst
        )
    }

    const fn build() -> [OpInfo; 109] {
        use Op::*;
        [
            OpInfo::new(ConstInt, "const", false),
            OpInfo::new(ConstFloat, "const", false),
            OpInfo::new(ConstBool, "const.bool", false),
            OpInfo::new(ConstString, "const.str", false),
            OpInfo::new(ConstNull, "const.null", false),
            OpInfo::new(Alloca, "alloca", false),
            OpInfo::new(Load, "load", false),
            OpInfo::new(Store, "store", false),
            OpInfo::new(FieldAddr, "field.addr", false),
            OpInfo::new(FieldLoad, "field.load", false),
            OpInfo::new(FieldStore, "field.store", false),
            OpInfo::new(StaticAddr, "static.addr", false),
            OpInfo::new(StaticLoad, "static.load", false),
            OpInfo::new(StaticStore, "static.store", false),
            OpInfo::new(ArrayNew, "array.new", false),
            OpInfo::new(ArrayAddr, "array.addr", false),
            OpInfo::new(ArrayLoad, "array.load", false),
            OpInfo::new(ArrayStore, "array.store", false),
            OpInfo::new(ArrayLen, "array.len", false),
            OpInfo::new(StringLen, "string.len", false),
            OpInfo::new(StringIndex, "string.index", false),
            OpInfo::new(StringToChars, "string.to.chars", false),
            OpInfo::new(CharsToString, "chars.to.string", false),
            OpInfo::new(TypeHandle, "type.handle", false),
            OpInfo::new(Add, "add", false),
            OpInfo::new(Sub, "sub", false),
            OpInfo::new(Mul, "mul", false),
            OpInfo::new(Div, "div", false),
            OpInfo::new(Rem, "rem", false),
            OpInfo::new(Neg, "neg", false),
            OpInfo::new(And, "and", false),
            OpInfo::new(Or, "or", false),
            OpInfo::new(Xor, "xor", false),
            OpInfo::new(Shl, "shl", false),
            OpInfo::new(Shr, "shr", false),
            OpInfo::new(Not, "not", false),
            OpInfo::new(CmpEq, "cmp.eq", false),
            OpInfo::new(CmpNe, "cmp.ne", false),
            OpInfo::new(CmpLt, "cmp.lt", false),
            OpInfo::new(CmpLe, "cmp.le", false),
            OpInfo::new(CmpGt, "cmp.gt", false),
            OpInfo::new(CmpGe, "cmp.ge", false),
            OpInfo::new(Conv, "conv", false),
            OpInfo::new(New, "new", false),
            OpInfo::new(Box, "box", false),
            OpInfo::new(Unbox, "unbox", false),
            OpInfo::new(Cast, "cast", false),
            OpInfo::new(IsInst, "isinst", false),
            OpInfo::new(AsInst, "asinst", false),
            OpInfo::new(DynamicGet, "dynamic.get", false),
            OpInfo::new(DynamicSet, "dynamic.set", false),
            OpInfo::new(DynamicBinary, "dynamic.binary", false),
            OpInfo::new(DynamicIndexGet, "dynamic.index.get", false),
            OpInfo::new(DynamicIndexSet, "dynamic.index.set", false),
            OpInfo::new(ObjectSpread, "object.spread", false),
            OpInfo::new(DynamicTruthy, "dynamic.truthy", false),
            OpInfo::new(StrEq, "str.eq", false),
            OpInfo::new(StrNe, "str.ne", false),
            OpInfo::new(ThrowTo, "throw.to", true),
            OpInfo::new(StructStore, "struct.store", false),
            OpInfo::new(Call, "call", false),
            OpInfo::new(CallVirt, "call.virt", false),
            OpInfo::new(CallIface, "call.iface", false),
            OpInfo::new(Invoke, "invoke", true),
            OpInfo::new(DelegateNew, "delegate.new", false),
            OpInfo::new(CallDelegate, "call.delegate", false),
            OpInfo::new(StringOf, "str.of", false),
            OpInfo::new(StringConcat, "str.concat", false),
            OpInfo::new(LandingPad, "landingpad", false),
            OpInfo::new(Resume, "resume", true),
            OpInfo::new(Removed70, "signal.emit", false),
            OpInfo::new(Removed71, "signal.connect", false),
            OpInfo::new(Removed72, "signal.disconnect", false),
            OpInfo::new(Br, "br", true),
            OpInfo::new(BrIf, "br.if", true),
            OpInfo::new(BrEq, "br.eq", true),
            OpInfo::new(BrNe, "br.ne", true),
            OpInfo::new(BrLt, "br.lt", true),
            OpInfo::new(BrLe, "br.le", true),
            OpInfo::new(BrGt, "br.gt", true),
            OpInfo::new(BrGe, "br.ge", true),
            OpInfo::new(Switch, "switch", true),
            OpInfo::new(Ret, "ret", true),
            OpInfo::new(Throw, "throw", true),
            OpInfo::new(Unreachable, "unreachable", true),
            OpInfo::new(AddReal, "add.r", false),
            OpInfo::new(SubReal, "sub.r", false),
            OpInfo::new(MulReal, "mul.r", false),
            OpInfo::new(DivReal, "div.r", false),
            OpInfo::new(RemReal, "rem.r", false),
            OpInfo::new(NegReal, "neg.r", false),
            OpInfo::new(CmpEqReal, "cmp.eq.r", false),
            OpInfo::new(CmpNeReal, "cmp.ne.r", false),
            OpInfo::new(CmpLtReal, "cmp.lt.r", false),
            OpInfo::new(CmpLeReal, "cmp.le.r", false),
            OpInfo::new(CmpGtReal, "cmp.gt.r", false),
            OpInfo::new(CmpGeReal, "cmp.ge.r", false),
            OpInfo::new(BrEqReal, "br.eq.r", true),
            OpInfo::new(BrNeReal, "br.ne.r", true),
            OpInfo::new(BrLtReal, "br.lt.r", true),
            OpInfo::new(BrLeReal, "br.le.r", true),
            OpInfo::new(BrGtReal, "br.gt.r", true),
            OpInfo::new(BrGeReal, "br.ge.r", true),
            OpInfo::new(Ushr, "ushr", false),
            OpInfo::new(DynamicCall, "dyncall", false),
            OpInfo::new(DynamicInvoke, "dyninvoke", false),
            OpInfo::new(IteratorClose, "iterator.close", false),
            OpInfo::new(DelegateEq, "delegate.eq", false),
            OpInfo::new(DelegateNe, "delegate.ne", false),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_rows_are_in_opcode_order() {
        for (i, row) in Ops::all().iter().enumerate() {
            assert_eq!(row.op as usize, i);
        }
        assert_eq!(Ops::count(), Op::DelegateNe as usize + 1);
        assert_eq!(Op::ConstInt as u8, 0);
        assert_eq!(Op::Unreachable as u8, 84);
        assert_eq!(Op::IteratorClose as u8, 106);
        assert_eq!(Op::from_u8(60), Some(Op::Call));
        assert_eq!(Op::Br as u8, 73);
        assert_eq!(Op::DelegateEq as u8, 107);
        assert_eq!(Op::from_u8(109), None);
    }
}
