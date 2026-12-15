use std::fmt::Write;

use super::bytecode_instruction::{format_real_round_trip, BytecodeFunction, BytecodeInstruction, BytecodeModule};
use super::op::{Op, Ops};

/// The bytecode's textual form.
///
/// Round-tripping it is not a goal; being readable is. A code-generation bug should be visible in a
/// diff, not in a hex dump — which is also why an arithmetic opcode carries its type in the mnemonic:
/// a reader should never have to look at an operand to know what an instruction does.
pub struct BytecodePrinter;

impl BytecodePrinter {
    /// Prints a whole module.
    pub fn print(module: &BytecodeModule) -> String {
        let mut text = String::new();
        text.push_str("module ");
        text.push_str(module.name());
        text.push('\n');

        for function in &module.functions {
            text.push('\n');
            Self::print_function_into(&mut text, &function.borrow());
        }

        text
    }

    /// Prints one function.
    pub fn print_function(function: &BytecodeFunction) -> String {
        let mut text = String::new();
        Self::print_function_into(&mut text, function);
        text
    }

    fn print_function_into(text: &mut String, function: &BytecodeFunction) {
        text.push_str("func ");
        text.push_str(function.name());
        text.push('(');
        for i in 0..function.parameter_types.len() {
            if i > 0 {
                text.push_str(", ");
            }

            let _ = write!(text, "{}", function.parameter_types[i]);
            if i < function.parameter_names.len() {
                text.push(' ');
                text.push_str(&function.parameter_names[i]);
            }
        }

        let _ = writeln!(text, ") -> {}", function.return_type);

        for block in &function.blocks {
            let block = block.borrow();
            text.push_str(block.name());
            text.push_str(":\n");
            for instruction in &block.instructions {
                Self::print_instruction(text, instruction);
            }
        }
    }

    fn print_instruction(text: &mut String, instruction: &BytecodeInstruction) {
        text.push_str("  ");

        if instruction.has_result() {
            text.push(if instruction.result_is_slot { '$' } else { '%' });
            let _ = write!(text, "{} = ", instruction.result);
        }

        text.push_str(&Self::mnemonic(instruction));

        match instruction.op {
            Op::ConstInt => {
                let _ = write!(text, " {}", instruction.int_constant);
            }

            Op::ConstFloat => {
                text.push(' ');
                text.push_str(&format_real_round_trip(instruction.float_constant));
            }

            Op::ConstBool => {
                text.push_str(if instruction.int_constant != 0 { " true" } else { " false" });
            }

            Op::ConstString => {
                text.push_str(" \"");
                text.push_str(&instruction.text_constant);
                text.push('"');
            }

            Op::ConstNull => {}

            Op::Alloca => {
                let _ = write!(text, " {}", instruction.r#type);
            }

            _ => Self::print_operands(text, instruction),
        }

        if instruction.op == Op::Switch {
            let mut i = 0;
            while i < instruction.case_values.len() && i < instruction.case_targets.len() {
                text.push_str(if i == 0 { " [" } else { ", " });
                let _ = write!(
                    text,
                    "{} -> {}",
                    instruction.case_values[i],
                    instruction.case_targets[i].borrow().name()
                );
                i += 1;
            }

            if !instruction.case_values.is_empty() {
                text.push(']');
            }
        }

        if let Some(unwind) = &instruction.unwind {
            if instruction.op != Op::Invoke {
                text.push_str("    ; unwind ");
                text.push_str(unwind.borrow().name());
            }
        }

        text.push('\n');
    }

    fn print_operands(text: &mut String, instruction: &BytecodeInstruction) {
        let mut typed = matches!(
            instruction.op,
            Op::Load
                | Op::Store
                | Op::FieldLoad
                | Op::FieldStore
                | Op::StaticLoad
                | Op::StaticStore
                | Op::ArrayLoad
                | Op::ArrayStore
        );

        if typed {
            let _ = write!(text, " {}", instruction.r#type);
        }

        if let Some(symbol) = &instruction.symbol {
            text.push_str(if typed { ", " } else { " " });
            let _ = write!(text, "{}", symbol.qualified_name());
            typed = true;
        }

        for (i, operand) in instruction.operands.iter().enumerate() {
            text.push_str(if i == 0 && !typed { " " } else { ", " });
            let _ = write!(text, "{}", operand);
        }
    }

    /// The opcode's name, with the type it operates on where that is not obvious.
    fn mnemonic(instruction: &BytecodeInstruction) -> String {
        let name = Ops::name_of(instruction.op);

        if instruction.op == Op::Conv {
            return format!("{}.{}.to.{}", name, instruction.second_type, instruction.r#type);
        }

        if Self::takes_type_suffix(instruction.op) {
            format!("{}.{}", name, instruction.r#type)
        } else {
            name.to_string()
        }
    }

    fn takes_type_suffix(op: Op) -> bool {
        matches!(
            op,
            Op::StringOf
                | Op::Add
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
                | Op::CmpEq
                | Op::CmpNe
                | Op::CmpLt
                | Op::CmpLe
                | Op::CmpGt
                | Op::CmpGe
                | Op::ConstInt
                | Op::ConstFloat
        )
    }
}
