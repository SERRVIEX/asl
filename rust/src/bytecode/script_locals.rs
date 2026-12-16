//! Private numeric script variables can use frame slots when only one invocation can observe them.

use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand};
use super::op::{Op, Ops};
use super::optimise::Optimise;
use crate::semantics::symbol::{FieldSymbol, Symbol};
use crate::syntax::node::Modifier;

/// Wait for the complete module so uses in closures, other files and ref arguments are visible.
pub(super) fn run(module: &BytecodeModule) {
    if !module.functions.iter().any(|f| {
        let f = f.borrow();
        f.blocks.len() > 1 && f.symbol().is_some_and(|m| m.is_script_body())
    }) {
        return;
    }

    let mut shared = HashSet::new();
    for function in &module.functions {
        let function = function.borrow();
        let body = function.symbol().filter(|m| m.is_script_body()).and_then(|m| m.container());
        for block in &function.blocks {
            for ip in &block.borrow().instructions {
                let Some(Symbol::Field(field)) = &ip.symbol else { continue };
                if field.set_by_script()
                    && (body != field.container()
                        || !matches!(ip.op, Op::StaticLoad | Op::StaticStore)
                        || !ip.r#type.is_numeric()
                        || (field.modifiers() & Modifier::Private) == Modifier::None)
                {
                    shared.insert(field.clone());
                }
            }
        }
    }

    for function in &module.functions {
        let mut function = function.borrow_mut();
        if function.symbol().is_some_and(|m| m.is_script_body()) && function.blocks.len() > 1 {
            promote(&mut function, &shared);
        }
    }
}

fn promote(function: &mut BytecodeFunction, shared: &HashSet<FieldSymbol>) {
    let mut fields = HashSet::new();
    for block in &function.blocks {
        for ip in &block.borrow().instructions {
            if ip.unwind.is_some() || matches!(ip.op, Op::Invoke | Op::ThrowTo | Op::LandingPad | Op::Resume) {
                return;
            }
            if let (Op::StaticLoad, Some(Symbol::Field(field))) = (ip.op, &ip.symbol) {
                if field.set_by_script() && !shared.contains(field) {
                    fields.insert(field.clone());
                }
            }
        }
    }
    if fields.is_empty() {
        return;
    }
    exclude_live_across_calls(function, &mut fields);
    if fields.is_empty() {
        return;
    }

    // First-use order keeps images deterministic across implementations.
    let mut slots = HashMap::new();
    let mut locals = Vec::new();
    for block in function.blocks.clone() {
        for ip in &mut block.borrow_mut().instructions {
            let Some(Symbol::Field(field)) = &ip.symbol else { continue };
            if !fields.contains(field) {
                continue;
            }
            let slot = slots.entry(field.clone()).or_insert_with(|| {
                let result = function.next_register();
                locals.push(BytecodeInstruction {
                    op: Op::Alloca,
                    result,
                    r#type: ip.r#type.clone(),
                    int_constant: 1,
                    span: ip.span,
                    ..Default::default()
                });
                BytecodeOperand::register(result)
            });
            ip.symbol = None;
            ip.op = if ip.op == Op::StaticLoad { Op::Load } else { Op::Store };
            ip.operands.push(slot.clone());
        }
    }

    {
        let mut entry = function.blocks[0].borrow_mut();
        let first = entry.instructions.iter().take_while(|ip| ip.op == Op::Alloca).count();
        entry.instructions.splice(first..first, locals);
    }
    Optimise::run(function);
}

// A read before the first write can observe a previous run. A read live across a callback can
// observe a nested run. Both need the original field, even when the variable is private.
fn exclude_live_across_calls(function: &BytecodeFunction, fields: &mut HashSet<FieldSymbol>) {
    // A fixed candidate set keeps liveness monotone. Equal lengths then imply equal sets.
    let candidates = fields.clone();
    let mut live = vec![HashSet::<FieldSymbol>::new(); function.blocks.len()];
    let mut needed = HashSet::new();
    loop {
        let mut changed = false;
        for (b, block) in function.blocks.iter().enumerate().rev() {
            needed.clear();
            for ip in block.borrow().instructions.iter().rev() {
                for target in ip.operands.iter().filter_map(|operand| operand.block()).chain(ip.case_targets.iter().cloned()) {
                    needed.extend(live[target.borrow().index as usize].iter().cloned());
                }
                if Ops::may_call(ip.op) {
                    for field in &needed {
                        fields.remove(field);
                    }
                }

                let Some(Symbol::Field(field)) = &ip.symbol else { continue };
                if !candidates.contains(field) {
                    continue;
                }
                if ip.op == Op::StaticStore {
                    needed.remove(field);
                } else if ip.op == Op::StaticLoad {
                    needed.insert(field.clone());
                }
            }

            if needed.len() != live[b].len() {
                std::mem::swap(&mut live[b], &mut needed);
                changed = true;
            }
        }
        if !changed || fields.is_empty() {
            break;
        }
    }
    fields.retain(|field| !live[0].contains(field));
}
