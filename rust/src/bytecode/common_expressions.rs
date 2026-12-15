use std::collections::{HashMap, HashSet};

use super::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, OperandKind};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::{Op, Ops};
use crate::semantics::r#type::TypeKind;

/// Value reuse without moving work across branches, calls or exception entries.
pub(crate) struct CommonExpressions;

impl CommonExpressions {
    /// Forwards numeric locals written once and reuses pure calculations along dominating paths; how many
    /// instructions were removed.
    pub fn run(function: &mut BytecodeFunction) -> i32 {
        if function.blocks.is_empty() {
            return 0;
        }

        let flow = Dominance::new(function);
        let mut changed = Self::forward_locals(function, &flow);
        let definitions = Self::definitions(&function.blocks);
        let mut replacements: HashMap<i32, BytecodeOperand> = HashMap::new();
        let mut available: HashMap<Expression, i32> = HashMap::new();
        let mut work: Vec<(usize, Option<Vec<Expression>>)> = vec![(flow.root, None)];
        while let Some((at, leaving)) = work.pop() {
            if let Some(leaving) = leaving {
                for key in &leaving {
                    available.remove(key);
                }

                continue;
            }

            let mut added = Vec::new();
            if at != flow.root {
                let mut block = function.blocks[at].borrow_mut();
                let mut i = 0;
                while i < block.instructions.len() {
                    let ip = &mut block.instructions[i];
                    Self::rewrite(ip, &replacements);
                    if !ip.has_result() || ip.result_is_slot || !Self::pure(ip) || !(1..=2).contains(&ip.operands.len()) {
                        i += 1;
                        continue;
                    }

                    let here = definitions[&ip.result];
                    if ip.operands.iter().any(|o| !Self::stable(o, here, &definitions, &flow)) {
                        i += 1;
                        continue;
                    }

                    let key = Expression {
                        op: ip.op,
                        r#type: ip.r#type.clone(),
                        from: ip.second_type.clone(),
                        character: ip.declared_type.as_ref().is_some_and(|t| t.kind() == TypeKind::Char),
                        left: Value::of(&ip.operands[0]),
                        right: if ip.operands.len() == 2 { Value::of(&ip.operands[1]) } else { Value::default() },
                    };
                    if let Some(&previous) = available.get(&key) {
                        replacements.insert(ip.result, BytecodeOperand::register(previous));
                        block.instructions.remove(i);
                        changed += 1;
                    } else {
                        available.insert(key.clone(), ip.result);
                        added.push(key);
                        i += 1;
                    }
                }
            }

            work.push((at, Some(added)));

            // Sibling paths get their parent's values, never each other's.
            for &child in &flow.children[at] {
                work.push((child, None));
            }
        }

        for block in &function.blocks {
            for ip in &mut block.borrow_mut().instructions {
                Self::rewrite(ip, &replacements);
            }
        }

        changed
    }

    /// Whether an instruction is a numeric calculation that cannot trap and reads nothing but its operands.
    pub(crate) fn pure(ip: &BytecodeInstruction) -> bool {
        ip.r#type.is_numeric()
            && match ip.op {
                Op::Add
                | Op::Sub
                | Op::Mul
                | Op::Neg
                | Op::And
                | Op::Or
                | Op::Xor
                | Op::Not
                | Op::Shl
                | Op::Shr
                | Op::Ushr
                | Op::CmpEq
                | Op::CmpNe
                | Op::CmpLt
                | Op::CmpLe
                | Op::CmpGt
                | Op::CmpGe
                | Op::AddReal
                | Op::SubReal
                | Op::MulReal
                | Op::NegReal
                | Op::CmpEqReal
                | Op::CmpNeReal
                | Op::CmpLtReal
                | Op::CmpLeReal
                | Op::CmpGtReal
                | Op::CmpGeReal => true,
                Op::Conv => ip.second_type.is_numeric(),
                _ => false,
            }
    }

    fn stable(operand: &BytecodeOperand, at: Location, definitions: &HashMap<i32, Location>, flow: &Dominance) -> bool {
        match operand.kind() {
            OperandKind::Immediate | OperandKind::ImmediateReal | OperandKind::Parameter => true,
            OperandKind::Register => definitions
                .get(&operand.index())
                .is_some_and(|definition| definition.op != Op::Alloca && flow.before(*definition, at)),
            _ => false,
        }
    }

    // A local that is written once, never passed by address, and read only after its write is just
    // the value it was given. Restrict this to numeric scalars: structs copy and references have GC roots.
    fn forward_locals(function: &mut BytecodeFunction, flow: &Dominance) -> i32 {
        let definitions = Self::definitions(&function.blocks);
        let mut locals: Vec<Local> = Vec::new();
        let mut by_register: HashMap<i32, usize> = HashMap::new();
        let mut by_slot: HashMap<i32, usize> = HashMap::new();
        let mut slot = 0;
        for ip in &function.blocks[0].borrow().instructions {
            if ip.op != Op::Alloca {
                break;
            }

            if ip.has_result() && ip.r#type.is_numeric() && ip.int_constant <= 1 {
                by_register.insert(ip.result, locals.len());
                by_slot.insert(slot, locals.len());
                locals.push(Local::new(ip.r#type.clone()));
            }

            slot += ip.int_constant.max(1) as i32;
        }

        if by_slot.is_empty() {
            return 0;
        }

        for (b, block) in function.blocks.iter().enumerate() {
            for (i, ip) in block.borrow().instructions.iter().enumerate() {
                let here = Location { block: b, index: i, op: ip.op };
                if ip.has_result() && ip.result_is_slot {
                    if let Some(&written) = by_slot.get(&ip.result) {
                        locals[written].refused = true;
                    }
                }

                for (k, operand) in ip.operands.iter().enumerate() {
                    if operand.kind() == OperandKind::Slot {
                        if let Some(&read) = by_slot.get(&operand.index()) {
                            let read = &mut locals[read];
                            if operand.width() != read.r#type.width() || operand.is_float() != read.r#type.is_float() {
                                read.refused = true;
                            }

                            read.reads.push((here, k));
                            continue;
                        }
                    }

                    if operand.kind() == OperandKind::Register {
                        if let Some(&local) = by_register.get(&operand.index()) {
                            let local = &mut locals[local];
                            if ip.op == Op::Load
                                && k == 0
                                && ip.operands.len() == 1
                                && ip.has_result()
                                && !ip.result_is_slot
                                && ip.r#type == local.r#type
                            {
                                local.loads.push(here);
                            } else if ip.op == Op::Store && k == 1 && ip.operands.len() == 2 && ip.r#type == local.r#type {
                                local.writes.push(here);
                            } else {
                                local.refused = true;
                            }
                        }
                    }
                }
            }
        }

        let mut replacements: HashMap<i32, BytecodeOperand> = HashMap::new();
        let mut removed: HashSet<(usize, usize)> = HashSet::new();
        for local in &locals {
            if local.refused || local.writes.len() != 1 {
                continue;
            }

            let store = local.writes[0];
            let value = function.blocks[store.block].borrow().instructions[store.index].operands[0].clone();
            if !Self::stable(&value, store, &definitions, flow)
                || !Self::same_representation(&value, &local.r#type, function, &definitions)
            {
                continue;
            }

            if local.loads.iter().any(|read| !flow.before(store, *read)) || local.reads.iter().any(|read| !flow.before(store, read.0)) {
                continue;
            }

            for load in &local.loads {
                let result = function.blocks[load.block].borrow().instructions[load.index].result;
                replacements.insert(result, value.clone());
                removed.insert((load.block, load.index));
            }

            for (at, operand) in &local.reads {
                function.blocks[at.block].borrow_mut().instructions[at.index].operands[*operand] = value.clone();
            }

            removed.insert((store.block, store.index));
        }

        for (b, block) in function.blocks.iter().enumerate() {
            let mut block = block.borrow_mut();
            let mut i = 0;
            block.instructions.retain(|_| {
                let kept = !removed.contains(&(b, i));
                i += 1;
                kept
            });
            for ip in &mut block.instructions {
                Self::rewrite(ip, &replacements);
            }
        }

        removed.len() as i32
    }

    fn same_representation(
        value: &BytecodeOperand,
        r#type: &BytecodeType,
        function: &BytecodeFunction,
        definitions: &HashMap<i32, Location>,
    ) -> bool {
        match value.kind() {
            OperandKind::Parameter => {
                value.index() >= 0
                    && (value.index() as usize) < function.parameter_types.len()
                    && function.parameter_types[value.index() as usize] == *r#type
            }
            OperandKind::Register => match definitions.get(&value.index()) {
                Some(definition) => {
                    let block = function.blocks[definition.block].borrow();
                    let made = &block.instructions[definition.index];
                    let produced = if Ops::is_comparison(made.op) { BytecodeType::Bool } else { made.r#type.clone() };
                    produced == *r#type
                }
                None => false,
            },
            OperandKind::Immediate => match r#type.kind {
                BytecodeTypeKind::I1 => matches!(value.constant(), 0 | 1),
                BytecodeTypeKind::I8 => (u8::MIN as i64..=u8::MAX as i64).contains(&value.constant()),
                BytecodeTypeKind::I32 => (i32::MIN as i64..=i32::MAX as i64).contains(&value.constant()),
                BytecodeTypeKind::I64 => true,
                _ => false,
            },
            OperandKind::ImmediateReal => {
                r#type.kind == BytecodeTypeKind::F64
                    || r#type.kind == BytecodeTypeKind::F32 && (value.real_value() as f32 as f64).to_bits() as i64 == value.constant()
            }
            _ => false,
        }
    }

    fn definitions(blocks: &[BlockRef]) -> HashMap<i32, Location> {
        let mut result = HashMap::new();
        for (b, block) in blocks.iter().enumerate() {
            for (i, ip) in block.borrow().instructions.iter().enumerate() {
                if ip.has_result() && !ip.result_is_slot {
                    result.insert(ip.result, Location { block: b, index: i, op: ip.op });
                }
            }
        }

        result
    }

    fn rewrite(ip: &mut BytecodeInstruction, replacements: &HashMap<i32, BytecodeOperand>) {
        if replacements.is_empty() {
            return;
        }

        for operand in &mut ip.operands {
            while operand.kind() == OperandKind::Register {
                match replacements.get(&operand.index()) {
                    Some(next) => *operand = next.clone(),
                    None => break,
                }
            }
        }
    }
}

/// Where an instruction is: its block's position in the function, its own in the block, and what it does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Location {
    pub block: usize,
    pub index: usize,
    pub op: Op,
}

// An operand as a key: what it names and its bits
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Value {
    kind: OperandKind,
    index: i32,
    bits: i64,
    width: i32,
    is_float: bool,
}

impl Value {
    fn of(operand: &BytecodeOperand) -> Value {
        Value {
            kind: operand.kind(),
            index: operand.index(),
            bits: operand.constant(),
            width: operand.width(),
            is_float: operand.is_float(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Expression {
    op: Op,
    r#type: BytecodeType,
    from: BytecodeType,
    character: bool,
    left: Value,
    right: Value,
}

// A numeric local of one slot: where it is written, loaded through its register and read in place
struct Local {
    r#type: BytecodeType,
    writes: Vec<Location>,
    loads: Vec<Location>,
    reads: Vec<(Location, usize)>,
    refused: bool,
}

impl Local {
    fn new(r#type: BytecodeType) -> Local {
        Local { r#type, writes: Vec::new(), loads: Vec::new(), reads: Vec::new(), refused: false }
    }
}

/// Which blocks every path to another passes through: the dominator tree, with the function's handlers
/// as entries of their own.
pub(crate) struct Dominance {
    indices: HashMap<BlockRef, usize>,
    enter: Vec<i32>,
    leave: Vec<i32>,

    /// The entry above the function's own: one past its last block.
    pub root: usize,

    /// Each block's children in the tree, the root's last.
    pub children: Vec<Vec<usize>>,
}

impl Dominance {
    /// Works out the tree of a function's blocks.
    pub fn new(function: &BytecodeFunction) -> Dominance {
        let root = function.blocks.len();
        let indices: HashMap<BlockRef, usize> = function.blocks.iter().enumerate().map(|(i, b)| (b.clone(), i)).collect();
        let mut successors: Vec<Vec<usize>> = vec![Vec::new(); root + 1];
        let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); root + 1];
        let mut edge = |from: usize, target: &BlockRef| {
            let Some(&to) = indices.get(target) else {
                return;
            };

            if successors[from].contains(&to) {
                return;
            }

            successors[from].push(to);
            if !predecessors[to].contains(&from) {
                predecessors[to].push(from);
            }
        };

        edge(root, &function.blocks[0]);
        for (b, block) in function.blocks.iter().enumerate() {
            for ip in &block.borrow().instructions {
                for operand in &ip.operands {
                    if let Some(target) = operand.block() {
                        edge(b, &target);
                    }
                }

                for target in &ip.case_targets {
                    edge(b, target);
                }

                // An exception may leave before any given instruction in its block executed.
                // Treat handlers as independent entries, never inheriting that block's values.
                if let Some(unwind) = &ip.unwind {
                    edge(root, unwind);
                }

                if ip.op == Op::Invoke {
                    if let Some(handler) = ip.operands.last().and_then(|o| o.block()) {
                        edge(root, &handler);
                    }
                }
            }
        }

        let mut order: Vec<usize> = Vec::new();
        let mut visited = vec![false; root + 1];
        let mut walk: Vec<(usize, bool)> = vec![(root, false)];
        while let Some((block, exit)) = walk.pop() {
            if exit {
                order.push(block);
                continue;
            }

            if visited[block] {
                continue;
            }

            visited[block] = true;
            walk.push((block, true));
            for &next in &successors[block] {
                walk.push((next, false));
            }
        }

        order.reverse();
        let mut rank = vec![0usize; root + 1];
        for (i, &block) in order.iter().enumerate() {
            rank[block] = i;
        }

        let mut parent: Vec<i64> = vec![-1; root + 1];
        parent[root] = root as i64;
        let intersect = |parent: &[i64], mut a: usize, mut b: usize| -> usize {
            while a != b {
                while rank[a] > rank[b] {
                    a = parent[a] as usize;
                }

                while rank[b] > rank[a] {
                    b = parent[b] as usize;
                }
            }

            a
        };

        let mut changed = true;
        while changed {
            changed = false;
            for &block in order.iter().skip(1) {
                let mut common: i64 = -1;
                for &before in &predecessors[block] {
                    if parent[before] >= 0 {
                        common = if common < 0 { before as i64 } else { intersect(&parent, common as usize, before) as i64 };
                    }
                }

                if parent[block] != common {
                    parent[block] = common;
                    changed = true;
                }
            }
        }

        let mut children: Vec<Vec<usize>> = vec![Vec::new(); root + 1];
        for (i, &above) in parent.iter().enumerate().take(root) {
            if above >= 0 {
                children[above as usize].push(i);
            }
        }

        let mut enter = vec![-1; root + 1];
        let mut leave = vec![0; root + 1];
        let mut clock = 0;
        walk.push((root, false));
        while let Some((block, exit)) = walk.pop() {
            if exit {
                leave[block] = clock;
                continue;
            }

            enter[block] = clock;
            clock += 1;
            walk.push((block, true));
            for &child in &children[block] {
                walk.push((child, false));
            }
        }

        Dominance { indices, enter, leave, root, children }
    }

    /// A block's position, when it is one of the function's.
    pub fn index_of(&self, block: &BlockRef) -> Option<usize> {
        self.indices.get(block).copied()
    }

    /// Whether a definition is done on every path before a use is reached.
    pub fn before(&self, definition: Location, at: Location) -> bool {
        self.dominates(definition.block, at.block) && (definition.block != at.block || definition.index < at.index)
    }

    /// Whether every path to one block passes through another.
    pub fn dominates(&self, definition: usize, at: usize) -> bool {
        let (a, b) = (definition, at);
        self.enter[a] >= 0 && self.enter[b] >= 0 && self.enter[a] <= self.enter[b] && self.enter[b] < self.leave[a]
    }
}
