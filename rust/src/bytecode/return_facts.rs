//! Propagate a direct callee's answer when every normal exit returns the same immediate.

use std::collections::{HashMap, VecDeque};

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::Op;
use super::optimise::Optimise;
use crate::forge::forge_library::ForgeLibrary;
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::builtins::Intrinsic;
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol, SymbolKind};
use crate::syntax::node::Modifier;

pub(super) fn run(module: &BytecodeModule) {
    let mut known = HashMap::new();
    for function in &module.functions {
        record(&function.borrow(), &mut known);
    }
    if known.is_empty() { return; }

    // Only a new answer can expose more work. Keep the reverse edges between bodies,
    // not instruction indices, since optimizing a caller can remove a whole branch.
    let mut callers: HashMap<MethodSymbol, Vec<usize>> = HashMap::new();
    let mut queued = vec![false; module.functions.len()];
    let mut pending = VecDeque::new();
    let mut budget: i64 = 0;
    for (index, function) in module.functions.iter().enumerate() {
        for block in &function.borrow().blocks {
            let block = block.borrow();
            budget += 8 * block.instructions.len() as i64;
            for ip in &block.instructions {
                let Some(method) = target(ip) else { continue };
                let sites = callers.entry(method.clone()).or_default();
                if sites.last() != Some(&index) { sites.push(index); }
                if !queued[index] && known.contains_key(method) {
                    queued[index] = true;
                    pending.push_back(index);
                }
            }
        }
    }

    let mut replacements = HashMap::new();
    while let Some(index) = pending.pop_front() {
        queued[index] = false;
        let mut caller = module.functions[index].borrow_mut();
        replacements.clear();
        for block in &caller.blocks {
            let block = block.borrow();
            // Bound repeated analysis of callers with many independent callees.
            budget -= block.instructions.len() as i64;
            if budget < 0 { return; }
            for ip in &block.instructions {
                if let Some(value) = target(ip).and_then(|method| known.get(method)).filter(|v| fits(v, &ip.r#type)) {
                    replacements.insert(ip.result, value.clone());
                }
            }
        }

        // Substitute register reads only. The call still evaluates its arguments, runs
        // its side effects and can unwind before the register acquires a value.
        if Optimise::rewrite(&mut caller, &replacements) == 0 { continue; }
        Optimise::run(&mut caller);
        if !record(&caller, &mut known) { continue; }
        if let Some(users) = caller.symbol().and_then(|method| callers.get(method)) {
            for &user in users {
                if !queued[user] {
                    queued[user] = true;
                    pending.push_back(user);
                }
            }
        }
    }
}

fn target(ip: &BytecodeInstruction) -> Option<&MethodSymbol> {
    match &ip.symbol {
        Some(Symbol::Method(method)) if matches!(ip.op, Op::Call | Op::Invoke)
            && !ip.dispatches && ip.has_result() && !ip.result_is_slot && ip.r#type.is_numeric() => Some(method),
        _ => None,
    }
}

fn record(function: &BytecodeFunction, known: &mut HashMap<MethodSymbol, BytecodeOperand>) -> bool {
    let Some(method) = function.symbol() else { return false };
    if !function.return_type.is_numeric() || known.contains_key(method) { return false; }
    let mut answer: Option<BytecodeOperand> = None;
    for block in &function.blocks {
        let block = block.borrow();
        let Some((last, body)) = block.instructions.split_last() else { continue };
        if last.op != Op::Ret { continue; }
        let [value] = last.operands.as_slice() else { return false };
        // A direct recursive return forwards the next frame's answer. Every finite
        // normal return still has to reach a base case, and at least one must exist.
        if value.kind() == OperandKind::Register && body.last().is_some_and(|call| {
            call.op == Op::Call && call.result == value.index() && target(call) == Some(method)
        }) { continue; }
        if !fits(value, &function.return_type) { return false; }
        // Use the bits for floating point. The sign of zero affects later divisions.
        if answer.as_ref().is_some_and(|a| value.constant() != a.constant()) { return false; }
        answer = Some(value.clone());
    }

    let Some(answer) = answer else { return false };
    let dispatched = Modifier::Abstract | Modifier::Virtual | Modifier::Override | Modifier::Extern | Modifier::Async;
    let Some(Symbol::Type(owner)) = method.container() else { return false };
    let Some(file) = method.file() else { return false };
    if method.kind() != SymbolKind::Method || method.is_script_body() || !(method.modifiers() & dispatched).is_none()
        || method.intrinsic() != Intrinsic::None || method.is_instantiation() || method.instantiated_from().is_some()
        || !method.type_parameters().is_empty() || !owner.type_parameters().is_empty()
        || !matches!(owner.aggregate_kind(), AggregateKind::Class | AggregateKind::Struct)
        || StandardLibrary::owns(&file) || ForgeLibrary::is_native_math(method)
    {
        return false;
    }

    known.insert(method.clone(), answer);
    true
}

// ASLX carries wide integers in registers. Never substitute those as immediate operands.
fn fits(value: &BytecodeOperand, ty: &BytecodeType) -> bool {
    match value.kind() {
        OperandKind::Immediate => ty.is_integer() && i32::try_from(value.constant()).is_ok()
            && (ty.kind != BytecodeTypeKind::I1 || matches!(value.constant(), 0 | 1))
            && (ty.kind != BytecodeTypeKind::I8 || u8::try_from(value.constant()).is_ok()),
        OperandKind::ImmediateReal => ty.is_float()
            && (ty.kind != BytecodeTypeKind::F32 || (value.real_value() as f32 as f64).to_bits() == value.constant() as u64),
        _ => false,
    }
}
