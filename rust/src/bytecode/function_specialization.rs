//! Specialize direct calls whose constant arguments reduce a helper to a small inline body.

use std::collections::HashMap;
use std::rc::Rc;

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeOperand, FunctionRef, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::common_expressions::CommonExpressions;
use super::inline::{Inline, Plan};
use super::op::Op;
use super::optimise::Optimise;
use crate::forge::forge_library::ForgeLibrary;
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::builtins::Intrinsic;
use crate::semantics::symbol::{AggregateKind, Symbol, SymbolKind};
use crate::syntax::node::{Modifier, ParameterMode};

const MAX_ARGUMENTS: usize = 8;
const MAX_BLOCKS: usize = 24;
const MAX_INSTRUCTIONS: usize = 64;
const MAX_INLINE_COST: usize = 6;
const VARIANTS_PER_METHOD: usize = 4;
const MODULE_ATTEMPTS: usize = 128;
const MODULE_GROWTH: usize = 256;

struct Variant {
    bits: Vec<Option<i64>>,
    plan: Option<Rc<Plan>>,
}

pub(super) struct FunctionSpecialization {
    cache: HashMap<FunctionRef, Option<Vec<Variant>>>,
    attempts: usize,
    growth: usize,
}

impl FunctionSpecialization {
    pub fn new() -> Self {
        Self { cache: HashMap::new(), attempts: MODULE_ATTEMPTS, growth: MODULE_GROWTH }
    }

    pub fn try_plan(&mut self, callee: &FunctionRef, call: &BytecodeInstruction) -> Option<Rc<Plan>> {
        let source = callee.borrow();
        if call.dispatches || call.unwind.is_some() || call.r#type != source.return_type || !call.r#type.is_numeric()
            || !(1..=MAX_ARGUMENTS).contains(&call.operands.len()) || !call.operands.iter().any(immediate) {
            return None;
        }
        if self.attempts == 0 && !self.cache.contains_key(callee) { return None; }
        let variants = self.cache.entry(callee.clone()).or_insert_with(|| eligible(&source).then(Vec::new)).as_mut()?;

        // Each parameter has one representation. Retain the bits of real inputs so
        // signed zeros and distinct real values cannot share an answer.
        let mut buffer = [None; MAX_ARGUMENTS];
        let bits = &mut buffer[..call.operands.len()];
        for (i, arg) in call.operands.iter().enumerate() {
            if immediate(arg) {
                if !fits(arg, &source.parameter_types[i]) { return None; }
                bits[i] = Some(arg.constant());
            }
        }
        let plan = if let Some(variant) = variants.iter().find(|variant| variant.bits == bits) {
            variant.plan.clone()
        } else {
            // Cache rejected signatures too. Repeated calls cannot cause unbounded
            // reanalysis, even for helpers with no profitable specialization.
            if variants.len() == VARIANTS_PER_METHOD || self.attempts == 0 { return None; }
            self.attempts -= 1;
            let mut copy = substitute(&source, &call.operands);
            Optimise::run(&mut copy);
            let plan = Inline::plan_for(&copy).filter(|p| p.cost() <= MAX_INLINE_COST).map(Rc::new);
            variants.push(Variant { bits: bits.to_vec(), plan: plan.clone() });
            plan
        }?;
        self.growth = self.growth.checked_sub(plan.cost().saturating_sub(1))?;
        Some(plan)
    }

    pub fn invalidate(&mut self, function: &FunctionRef) {
        self.cache.remove(function);
    }
}

fn immediate(arg: &BytecodeOperand) -> bool {
    matches!(arg.kind(), OperandKind::Immediate | OperandKind::ImmediateReal)
}

fn fits(arg: &BytecodeOperand, ty: &BytecodeType) -> bool {
    if arg.kind() == OperandKind::Immediate {
        ty.is_integer() && i32::try_from(arg.constant()).is_ok()
            && (ty.kind != BytecodeTypeKind::I1 || matches!(arg.constant(), 0 | 1))
            && (ty.kind != BytecodeTypeKind::I8 || u8::try_from(arg.constant()).is_ok())
    } else {
        ty.is_float() && (ty.kind != BytecodeTypeKind::F32 || (arg.real_value() as f32 as f64).to_bits() == arg.constant() as u64)
    }
}

fn eligible(callee: &BytecodeFunction) -> bool {
    let Some(method) = callee.symbol() else { return false };
    let Some(Symbol::Type(owner)) = method.container() else { return false };
    let Some(file) = method.file() else { return false };
    let excluded = Modifier::Abstract | Modifier::Virtual | Modifier::Override | Modifier::Extern | Modifier::Async;
    if !(1..=MAX_BLOCKS).contains(&callee.blocks.len()) || callee.register_count() > 256
        || method.kind() != SymbolKind::Method || !method.is_static() || method.is_script_body()
        || !(method.modifiers() & excluded).is_none() || method.intrinsic() != Intrinsic::None
        || method.is_instantiation() || method.instantiated_from().is_some() || !method.type_parameters().is_empty()
        || !owner.type_parameters().is_empty() || !matches!(owner.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct)
        || StandardLibrary::owns(&file) || ForgeLibrary::is_native_math(method) {
        return false;
    }
    let parameters = method.parameters();
    if parameters.len() != callee.parameter_types.len()
        || parameters.iter().zip(&callee.parameter_types).any(|(p, ty)| p.mode() != ParameterMode::Value || !ty.is_numeric()) {
        return false;
    }

    let mut work = 0;
    let mut first = None;
    let mut varies = false;
    for block in &callee.blocks {
        let block = block.borrow();
        for ip in &block.instructions {
            work += 1 + ip.case_values.len();
            if work > MAX_INSTRUCTIONS || ip.unwind.is_some() || !scalar(ip) { return false; }
            // A loop is unlikely to reduce to a straight-line body. Only clone
            // forward edges so an unreachable cycle cannot outlive the copy.
            if ip.operands.iter().filter_map(BytecodeOperand::block).any(|b| b.borrow().index <= block.index)
                || ip.case_targets.iter().any(|b| b.borrow().index <= block.index) {
                return false;
            }
            if ip.op != Op::Ret { continue; }
            let [result] = ip.operands.as_slice() else { return false };
            let bits = (result.kind(), result.constant());
            varies |= !immediate(result) || first.is_some_and(|prior| prior != bits);
            first = Some(bits);
        }
    }
    // ReturnFacts already handles a function whose exits all return the same immediate.
    varies
}

// No calls, allocation, receiver, escaped addresses or handlers. A division that
// might fault remains an instruction on the selected path.
fn scalar(ip: &BytecodeInstruction) -> bool {
    match ip.op {
        Op::Br | Op::BrIf | Op::Switch | Op::Ret => true,
        Op::BrEq | Op::BrNe | Op::BrLt | Op::BrLe | Op::BrGt | Op::BrGe
        | Op::BrEqReal | Op::BrNeReal | Op::BrLtReal | Op::BrLeReal | Op::BrGtReal | Op::BrGeReal
        | Op::Alloca | Op::Load | Op::Store | Op::ConstInt | Op::ConstFloat | Op::ConstBool
        | Op::Div | Op::Rem | Op::DivReal | Op::RemReal => ip.r#type.is_numeric(),
        _ => CommonExpressions::pure(ip),
    }
}

// Remap edges before optimizing the private copy so the original entry remains
// callable with arbitrary arguments from scripts and hosts.
fn substitute(source: &BytecodeFunction, args: &[BytecodeOperand]) -> BytecodeFunction {
    let mut copy = BytecodeFunction::new(source.symbol().cloned(), source.name());
    copy.return_type = source.return_type.clone();
    copy.set_register_count(source.register_count());
    copy.parameter_types = source.parameter_types.clone();
    for block in &source.blocks {
        copy.add_block(block.borrow().name());
    }
    for (index, block) in source.blocks.iter().enumerate() {
        for ip in &block.borrow().instructions {
            let mut next = ip.clone();
            for input in &mut next.operands {
                match input.kind() {
                    OperandKind::Parameter if immediate(&args[input.index() as usize]) => {
                        *input = args[input.index() as usize].clone();
                    }
                    OperandKind::Block => {
                        let target = input.block().unwrap().borrow().index;
                        *input = BytecodeOperand::for_block(&copy.blocks[target as usize]);
                    }
                    _ => {}
                }
            }
            for target in &mut next.case_targets {
                let dest = target.borrow().index;
                *target = copy.blocks[dest as usize].clone();
            }
            copy.blocks[index].borrow_mut().instructions.push(next);
        }
    }
    copy
}
