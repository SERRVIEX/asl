//! What each opcode's instructions look like, as Forge reads them.
//!
//! Whether there is a result (none, a register, a slot), what the symbol is (none, a type, a field, a method), how many
//! operands and of which kinds (a value: register, parameter, slot, constant or none; a block; a symbol), and which
//! extras it carries. Made from every shape the compiler produced over the C# test suite, each operand that holds a
//! value open to any kind of value. An opcode the table does not have is not one Forge runs.

use super::file::{ASLXInstruction, ASLXOperand};
use super::verifier::Kind;
use crate::bytecode::op::Op;

// Data any instruction may carry: a number or a text it does not read does nothing
const ANY_EXTRAS: u8 = ASLXInstruction::EXTRA_INTEGER | ASLXInstruction::EXTRA_REAL | ASLXInstruction::EXTRA_TEXT;

/// One opcode's shape.
///
/// * `results`: bit 0 no result, bit 1 a register, bit 3 a slot (one bit per value of the result flags); an
///   instruction that may write a register may write a slot.
/// * `symbols`: the symbol it may name: '-' none, 't' a type, 'x' a field, 'm' a method.
/// * `fixed`: the first operands, each the kinds it may be: 'v' a value, 'b' a block.
/// * `tail`: the kinds every operand after them may be.
/// * `least`, `most`: the fewest operands and the most (255: no bound but the format's).
/// * `extras`: the extras beyond the ones any instruction may carry.
struct Shape {
    results: i32,
    symbols: &'static str,
    fixed: &'static [&'static str],
    tail: &'static str,
    least: usize,
    most: usize,
    extras: u8,
}

fn shape_of(op: Op) -> Option<Shape> {
    Some(match op {
        Op::Add => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::AddReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Alloca => Shape { results: 2, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 1 },
        Op::And => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::ArrayAddr => Shape { results: 2, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::ArrayLen => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::ArrayLoad => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::ArrayNew => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 8 },
        Op::ArrayStore => Shape { results: 1, symbols: "-", fixed: &["v", "v", "v"], tail: "", least: 3, most: 3, extras: 0 },
        Op::AsInst => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Box => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 8 },
        Op::Br => Shape { results: 1, symbols: "-", fixed: &["b"], tail: "", least: 1, most: 1, extras: 0 },
        Op::BrEq => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrEqReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrGe => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrGeReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrGt => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrGtReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrIf => Shape { results: 1, symbols: "-", fixed: &["v", "b", "b"], tail: "", least: 3, most: 3, extras: 0 },
        Op::BrLe => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrLeReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrLt => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrLtReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrNe => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::BrNeReal => Shape { results: 1, symbols: "-", fixed: &["v", "v", "b", "b"], tail: "", least: 4, most: 4, extras: 0 },
        Op::Call => Shape { results: 11, symbols: "m", fixed: &[], tail: "v", least: 0, most: 255, extras: 0 },
        Op::CallDelegate => Shape { results: 11, symbols: "-", fixed: &["v"], tail: "v", least: 1, most: 255, extras: 0 },
        Op::CallIface => Shape { results: 11, symbols: "m", fixed: &["v"], tail: "v", least: 1, most: 255, extras: 0 },
        Op::CallVirt => Shape { results: 11, symbols: "m", fixed: &["v"], tail: "v", least: 1, most: 255, extras: 0 },
        Op::Cast => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::CmpEq => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpEqReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpGe => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpGeReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpGt => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpGtReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpLe => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpLeReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpLt => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpLtReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpNe => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::CmpNeReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::ConstInt => Shape { results: 2, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 3 },
        Op::ConstNull => Shape { results: 10, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        Op::ConstString => Shape { results: 10, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 4 },
        Op::Conv => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 8 },
        Op::DelegateNew => Shape { results: 10, symbols: "m", fixed: &[], tail: "v", least: 0, most: 255, extras: 1 },
        Op::Div => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::DivReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::DynamicBinary => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 1 },
        Op::DynamicCall => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 32 },
        Op::DynamicGet => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 32 },
        Op::DynamicIndexGet => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::DynamicIndexSet => Shape { results: 1, symbols: "-", fixed: &["v", "v", "v"], tail: "", least: 3, most: 3, extras: 1 },
        Op::DynamicInvoke => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 32 },
        Op::DynamicSet => Shape { results: 1, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 33 },
        Op::DynamicTruthy => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::FieldAddr => Shape { results: 2, symbols: "x", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::FieldLoad => Shape { results: 10, symbols: "x", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::FieldStore => Shape { results: 1, symbols: "x", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Invoke => Shape { results: 3, symbols: "m", fixed: &["bv", "bv"], tail: "bv", least: 2, most: 255, extras: 0 },
        Op::IsInst => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::IteratorClose => Shape { results: 1, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::LandingPad => Shape { results: 2, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        Op::Load => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Mul => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::MulReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Neg => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::NegReal => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::New => Shape { results: 10, symbols: "t", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        Op::Not => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::ObjectSpread => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Or => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Rem => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::RemReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Resume => Shape { results: 1, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Ret => Shape { results: 1, symbols: "-", fixed: &[], tail: "v", least: 0, most: 255, extras: 0 },
        Op::Shl => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Shr => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StaticAddr => Shape { results: 2, symbols: "x", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        Op::StaticLoad => Shape { results: 10, symbols: "x", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        Op::StaticStore => Shape { results: 1, symbols: "x", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Store => Shape { results: 1, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StrEq => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StrNe => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::DelegateEq => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::DelegateNe => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StringConcat => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StringIndex => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::StringLen => Shape { results: 10, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::StringOf => Shape { results: 2, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::StringToChars => Shape { results: 2, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::StructStore => Shape { results: 1, symbols: "t", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 1 },
        Op::Sub => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::SubReal => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Switch => Shape { results: 1, symbols: "-", fixed: &["v", "b"], tail: "", least: 2, most: 2, extras: 16 },
        Op::Throw => Shape { results: 1, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::ThrowTo => Shape { results: 1, symbols: "-", fixed: &["v", "b"], tail: "", least: 2, most: 2, extras: 0 },
        Op::TypeHandle => Shape { results: 10, symbols: "-t", fixed: &[], tail: "", least: 0, most: 0, extras: 4 },
        Op::Unbox => Shape { results: 10, symbols: "-t", fixed: &["v"], tail: "", least: 1, most: 1, extras: 1 },
        Op::Ushr => Shape { results: 2, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::Xor => Shape { results: 10, symbols: "-", fixed: &["v", "v"], tail: "", least: 2, most: 2, extras: 0 },
        Op::ConstBool => Shape { results: 2, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 3 },
        Op::ConstFloat => Shape { results: 2, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 3 },
        Op::CharsToString => Shape { results: 2, symbols: "-", fixed: &["v"], tail: "", least: 1, most: 1, extras: 0 },
        Op::Unreachable => Shape { results: 1, symbols: "-", fixed: &[], tail: "", least: 0, most: 0, extras: 0 },
        _ => return None,
    })
}

// The extras these must carry: the name a dynamic site asks for, a switch's cases
fn required(op: Op) -> u8 {
    match op {
        Op::DynamicGet | Op::DynamicSet | Op::DynamicCall | Op::DynamicInvoke => ASLXInstruction::EXTRA_MEMBER,
        Op::Switch => ASLXInstruction::EXTRA_CASES,
        _ => 0,
    }
}

/// Why an instruction does not have its opcode's shape, or none when it does.
pub(crate) fn check(ip: &ASLXInstruction, kinds: &[Kind]) -> Option<String> {
    let Some(shape) = Op::from_u8(ip.op).and_then(shape_of) else {
        return Some("not an instruction this runtime runs".to_string());
    };

    let result = 1 << (ip.flags & 3);
    let results = shape.results | if shape.results & 2 != 0 { 8 } else { 0 };
    if results & result == 0 {
        return Some(if ip.flags & 1 == 0 { "it needs a result" } else { "it has a result it may not" }.to_string());
    }

    let symbol = if ip.symbol < 0 {
        '-'
    } else if (ip.symbol as usize) < kinds.len() {
        symbol_letter(kinds[ip.symbol as usize])
    } else {
        '?'
    };
    if !shape.symbols.contains(symbol) {
        return Some(if symbol == '-' { "it names no symbol" } else { "it names a symbol it may not" }.to_string());
    }

    let count = ip.operands.len();
    if count < shape.least || count > shape.most {
        return Some(format!("it has {} operands", count));
    }

    for (i, operand) in ip.operands.iter().enumerate() {
        let allowed = if i < shape.fixed.len() { shape.fixed[i] } else { shape.tail };
        let kind = match operand.kind {
            ASLXOperand::BLOCK => 'b',
            ASLXOperand::SYMBOL => 's',
            _ => 'v',
        };
        if !allowed.contains(kind) {
            let what = match kind {
                'b' => "block",
                's' => "symbol",
                _ => "value",
            };
            return Some(format!("operand {} is a {}", i, what));
        }
    }

    let extras = ip.extras;
    if extras & !(ANY_EXTRAS | shape.extras) != 0 {
        return Some("it carries what it may not".to_string());
    }

    let required = required(Op::from_u8(ip.op).unwrap_or(Op::Unreachable));
    if extras & required != required {
        return Some("it lacks what it must carry".to_string());
    }

    None
}

/// The letter of a symbol's kind: u module, t type, q type parameter, x field, e enum member, a parameter, m method.
pub(crate) fn symbol_letter(kind: Kind) -> char {
    match kind {
        Kind::Module => 'u',
        Kind::Type => 't',
        Kind::TypeParameter => 'q',
        Kind::Field => 'x',
        Kind::EnumMember => 'e',
        Kind::Parameter => 'a',
        Kind::Method => 'm',
        Kind::None => '?',
    }
}
