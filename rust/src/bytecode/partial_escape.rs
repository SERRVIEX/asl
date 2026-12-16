use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::BytecodeType;
use super::common_expressions::CommonExpressions;
use super::op::Op;
use crate::semantics::binder::Binder;
use crate::semantics::symbol::{AggregateKind, Symbol};

/// Replaces a small local aggregate with scalar slots until a path needs its identity.
pub(crate) struct PartialEscape;

const MAX_MEMBERS: usize = 8;
const MAX_SCALARS: usize = 32;

// The region consists of one defining block and single-entry arms of an if.
// Either arm can materialize the object once without splitting an edge.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Site {
    block: usize,
    index: usize,
}

#[derive(Clone, Copy)]
struct Use {
    site: Site,
    operand: usize,
}

#[derive(Default)]
struct Plan {
    references: Vec<Site>,
    accesses: Vec<(Site, i32)>,
    binding: Option<Site>,
    declaration: Option<Site>,
    escape: Option<usize>,
}

#[derive(Default)]
struct Edits {
    declarations: Vec<BytecodeInstruction>,
    removed: HashSet<Site>,
    insert: HashMap<Site, Vec<BytecodeInstruction>>,
}

impl PartialEscape {
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        let mut roots = Vec::new();
        for (block, b) in function.blocks.iter().enumerate() {
            for (index, ip) in b.borrow().instructions.iter().enumerate() {
                if candidate(ip) { roots.push(Site { block, index }); }
            }
        }
        if roots.is_empty() { return 0; }

        let mut uses: HashMap<i32, Vec<Use>> = HashMap::new();
        let mut locals = HashMap::new();
        let mut incoming = vec![0usize; function.blocks.len()];
        for (block, b) in function.blocks.iter().enumerate() {
            for (index, ip) in b.borrow().instructions.iter().enumerate() {
                // Promoted operands use frame indices, so a second visit must not
                // insert or delete declarations under those operands.
                if ip.result_is_slot { return 0; }
                let site = Site { block, index };
                if block == 0 && ip.op == Op::Alloca && ip.int_constant <= 1 {
                    locals.insert(ip.result, site);
                }
                for target in ip.case_targets.iter().chain(&ip.unwind) {
                    incoming[target.borrow().index as usize] += 1;
                }
                for (operand, input) in ip.operands.iter().enumerate() {
                    match input.kind() {
                        OperandKind::Slot => return 0,
                        OperandKind::Block => incoming[input.block().unwrap().borrow().index as usize] += 1,
                        OperandKind::Register => uses.entry(input.index()).or_default().push(Use { site, operand }),
                        _ => {}
                    }
                }
            }
        }

        let mut edits = Edits::default();
        let mut changed = 0;
        for root in roots {
            if edits.declarations.len() + MAX_MEMBERS > MAX_SCALARS { break; }
            let Some(plan) = analyse(function, root, &uses, &locals, &incoming) else { continue };
            replace(function, root, plan, &mut edits);
            changed += 1;
        }
        if changed == 0 { return 0; }

        // Apply structural edits only after the use index is no longer needed.
        for (block, b) in function.blocks.iter().enumerate() {
            let mut b = b.borrow_mut();
            let mut kept = Vec::with_capacity(b.instructions.len());
            for (index, ip) in b.instructions.drain(..).enumerate() {
                let site = Site { block, index };
                if let Some(before) = edits.insert.remove(&site) { kept.extend(before); }
                if !edits.removed.contains(&site) { kept.push(ip); }
            }
            b.instructions = kept;
        }
        let mut entry = function.blocks[0].borrow_mut();
        let first = entry.instructions.iter().take_while(|ip| ip.op == Op::Alloca).count();
        entry.instructions.splice(first..first, edits.declarations);
        function.invalidate_slot_limit();
        changed
    }
}

fn candidate(ip: &BytecodeInstruction) -> bool {
    if !ip.has_result() || ip.result_is_slot || ip.unwind.is_some() || !ip.r#type.is_managed_pointer() { return false; }
    if ip.op == Op::ArrayNew {
        return ip.second_type.is_numeric() && ip.operands.len() == 1 && ip.operands[0].kind() == OperandKind::Immediate
            && (0..=MAX_MEMBERS as i64).contains(&ip.operands[0].constant());
    }
    if ip.op != Op::New { return false; }
    let Some(Symbol::Type(ty)) = &ip.symbol else { return false };
    if ty.aggregate_kind() != AggregateKind::Class || ty.base_symbol().is_some() ||
        ty.instantiated_from().is_some() || ty.arity() != 0 { return false; }
    let members = ty.members_ref();
    if members.len() > MAX_MEMBERS + 1 { return false; }
    let mut fields = 0;
    for member in members.iter() {
        if matches!(member, Symbol::Method(m) if m.name() == Binder::CREATE_FUNCTION && m.is_static()) { continue; }
        let Some(field) = member.as_field() else { return false };
        if field.is_static() || !BytecodeType::of(Some(&field.r#type())).is_numeric() { return false; }
        fields += 1;
    }
    (1..=MAX_MEMBERS).contains(&fields)
}

fn analyse(f: &BytecodeFunction, root: Site, uses: &HashMap<i32, Vec<Use>>,
    locals: &HashMap<i32, Site>, incoming: &[usize]) -> Option<Plan> {
    let parent = &f.blocks[root.block].borrow().instructions;
    let allocation = &parent[root.index];
    let direct = uses.get(&allocation.result)?;
    let mut plan = Plan::default();
    let branch = parent.last()?;
    let in_region = |at: Site| {
        if at.block == root.block { return at.index > root.index; }
        at.block > root.block && incoming[at.block] == 1 && branch.op == Op::BrIf &&
            branch.operands[1..].iter().any(|o| o.block().is_some_and(|b| b.borrow().index as usize == at.block))
    };
    let observe = |plan: &mut Plan, u: Use| -> Option<()> {
        let ip = &f.blocks[u.site.block].borrow().instructions[u.site.index];
        if !in_region(u.site) || ip.unwind.is_some() { return None; }
        if u.operand == 0 {
            if let Some(m) = member(allocation, ip) {
                plan.accesses.push((u.site, m));
                return Some(());
            }
        }
        if u.site.block == root.block || plan.escape.is_some_and(|b| b != u.site.block) { return None; }
        plan.escape = Some(u.site.block);
        Some(())
    };

    for &u in direct {
        let ip = &f.blocks[u.site.block].borrow().instructions[u.site.index];
        if ip.op != Op::Store || u.operand != 0 || u.site.block != root.block {
            observe(&mut plan, u)?;
            continue;
        }
        // One local binding with a single assignment dominating all reads.
        // Ref/out or any other address use makes the object observable.
        if plan.binding.is_some() || u.site.index <= root.index || ip.unwind.is_some() ||
            ip.operands.len() != 2 || ip.operands[1].kind() != OperandKind::Register { return None; }
        let address = ip.operands[1].index();
        plan.binding = Some(u.site);
        let declaration = *locals.get(&address)?;
        if !f.blocks[0].borrow().instructions[declaration.index].r#type.is_managed_pointer() { return None; }
        plan.declaration = Some(declaration);
        for reader in uses.get(&address)? {
            if reader.site == u.site { continue; }
            let load = &f.blocks[reader.site.block].borrow().instructions[reader.site.index];
            if load.op != Op::Load || load.unwind.is_some() || !load.r#type.is_managed_pointer() ||
                !in_region(reader.site) || reader.site.block == root.block && reader.site.index <= u.site.index {
                return None;
            }
            plan.references.push(reader.site);
            if let Some(reads) = uses.get(&load.result) {
                for &read in reads {
                    if read.site.block != reader.site.block { return None; }
                    observe(&mut plan, read)?;
                }
            }
        }
    }

    if plan.escape.is_some() {
        // Only allocation and direct initializer stores may move. Their numeric
        // inputs are snapshots. Never move a call, aliased load or possible fault.
        for (index, ip) in parent.iter().enumerate().take(parent.len() - 1).skip(root.index + 1) {
            if ip.unwind.is_some() { return None; }
            if matches!(ip.op, Op::ConstInt | Op::ConstBool | Op::ConstFloat) || CommonExpressions::pure(ip)
                || plan.binding == Some(Site { block: root.block, index }) { continue; }
            if matches!(ip.op, Op::ArrayStore | Op::FieldStore) && ip.operands[0].kind() == OperandKind::Register
                && ip.operands[0].index() == allocation.result { continue; }
            if ip.op == Op::Load && ip.r#type.is_numeric() && ip.operands[0].kind() == OperandKind::Register &&
                locals.contains_key(&ip.operands[0].index()) {
                continue;
            }
            return None;
        }
    }
    Some(plan)
}

// -1 is the immutable array length. Unknown indices and incompatible shape
// views must still go through Forge's checked operations.
fn member(allocation: &BytecodeInstruction, ip: &BytecodeInstruction) -> Option<i32> {
    if allocation.op == Op::ArrayNew {
        if ip.op == Op::ArrayLen { return Some(-1); }
        if matches!(ip.op, Op::ArrayLoad | Op::ArrayStore) && ip.r#type == allocation.second_type &&
            ip.operands[1].kind() == OperandKind::Immediate &&
            (0..allocation.operands[0].constant()).contains(&ip.operands[1].constant()) {
            return Some(ip.operands[1].constant() as i32);
        }
    } else if matches!(ip.op, Op::FieldLoad | Op::FieldStore) {
        let field = ip.symbol.as_ref()?.as_field()?;
        if ip.r#type != BytecodeType::of(Some(&field.r#type())) { return None; }
        let Some(Symbol::Type(ty)) = &allocation.symbol else { return None };
        return ty.members_ref().iter().position(|s| s.as_field() == Some(field)).map(|i| i as i32);
    }
    None
}

fn replace(f: &mut BytecodeFunction, root: Site, mut plan: Plan, edits: &mut Edits) {
    let allocation = f.blocks[root.block].borrow().instructions[root.index].clone();
    edits.removed.insert(root);
    edits.removed.extend(plan.binding);
    if plan.escape.is_none() { edits.removed.extend(plan.declaration); }
    for site in plan.references {
        if Some(site.block) != plan.escape { edits.removed.insert(site); }
    }
    if let Some(block) = plan.escape {
        let mut materialize = vec![allocation.clone()];
        let parent = &f.blocks[root.block].borrow().instructions;
        materialize.extend(parent[root.index+1..parent.len()-1].iter()
            .filter(|ip| matches!(ip.op, Op::ArrayStore | Op::FieldStore | Op::Store)).cloned());
        edits.insert.insert(Site { block, index: 0 }, materialize);
    }

    let mut slots: HashMap<i32, BytecodeOperand> = HashMap::new();
    let mut initial = Vec::new();
    // Direct and local uses were discovered separately. A first store in
    // the defining block dominates every later read.
    plan.accesses.sort_unstable_by_key(|(site, _)| (site.block, site.index));
    for (site, member) in plan.accesses {
        if Some(site.block) == plan.escape { continue; }
        let ip = f.blocks[site.block].borrow().instructions[site.index].clone();
        let replacement = if member < 0 {
            BytecodeInstruction {
                op: Op::ConstInt, result: ip.result, r#type: ip.r#type, int_constant: allocation.operands[0].constant(),
                span: ip.span, ..Default::default()
            }
        } else {
            let address = slots.entry(member).or_insert_with(|| {
                let result = f.next_register();
                edits.declarations.push(BytecodeInstruction {
                    op: Op::Alloca, result, r#type: ip.r#type.clone(), int_constant: 1, span: allocation.span, ..Default::default()
                });
                // Each loop iteration starts with the freshly allocated zero values.
                if site.block != root.block || matches!(ip.op, Op::FieldLoad | Op::ArrayLoad) {
                    let zero = if ip.r#type.is_float() { BytecodeOperand::immediate_real(0.0) } else { BytecodeOperand::immediate(0) };
                    initial.push(BytecodeInstruction {
                        op: Op::Store, r#type: ip.r#type.clone(), span: allocation.span,
                        operands: vec![zero, BytecodeOperand::register(result)], ..Default::default()
                    });
                }
                BytecodeOperand::register(result)
            });
            if matches!(ip.op, Op::FieldLoad | Op::ArrayLoad) {
                BytecodeInstruction {
                    op: Op::Load, r#type: ip.r#type, result: ip.result, span: ip.span,
                    operands: vec![address.clone()], ..Default::default()
                }
            } else {
                BytecodeInstruction {
                    op: Op::Store, r#type: ip.r#type, span: ip.span,
                    operands: vec![ip.operands.last().unwrap().clone(), address.clone()], ..Default::default()
                }
            }
        };
        f.blocks[site.block].borrow_mut().instructions[site.index] = replacement;
    }
    if !initial.is_empty() { edits.insert.entry(root).or_default().extend(initial); }
}
