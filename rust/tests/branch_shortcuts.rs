//! Branch cleanup, including shared joins, cycles and exception edges.

mod support;

use asl::bytecode::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand};
use asl::bytecode::bytecode_type::BytecodeType;
use asl::bytecode::op::Op;
use asl::bytecode::optimise::Optimise;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, fact, forge, run_plain};

fn emit(block: &BlockRef, op: Op, operands: Vec<BytecodeOperand>) {
    let mut ip = BytecodeInstruction::new();
    ip.op = op;
    ip.operands = operands;
    block.borrow_mut().instructions.push(ip);
}

fn jump(block: &BlockRef, target: &BlockRef) {
    emit(block, Op::Br, vec![BytecodeOperand::for_block(target)]);
}

fn branch(block: &BlockRef, condition: i32, yes: &BlockRef, no: &BlockRef) {
    emit(block, Op::BrIf, vec![BytecodeOperand::parameter(condition), BytecodeOperand::for_block(yes), BytecodeOperand::for_block(no)]);
}

#[test]
fn removing_a_dead_loop_releases_its_back_edges() {
    let mut function = BytecodeFunction::new(None, "dead_loop");
    let entry = function.add_block("entry");
    let dead = function.add_block("dead");
    emit(&entry, Op::Ret, vec![]);
    jump(&dead, &dead);
    dead.borrow_mut().freeze();

    assert_eq!(Optimise::merge_blocks(&mut function), 1);
    assert_eq!(function.blocks, vec![entry]);
    assert!(dead.borrow().instructions.is_empty());
    assert!(dead.borrow().code().is_empty());
}

#[test]
fn nested_joins_reach_the_shared_body_directly() {
    fact("ASL.Tests.Unit.BranchShortcutTests.NestedJoinsReachTheSharedBodyDirectly", || {
        let mut function = BytecodeFunction::new(None, "nested");
        function.return_type = BytecodeType::Int;
        function.parameter_types.extend([BytecodeType::Bool, BytecodeType::Bool, BytecodeType::Bool]);
        let entry = function.add_block("entry");
        let inner = function.add_block("inner");
        let outer = function.add_block("outer");
        let second = function.add_block("second");
        let third = function.add_block("third");
        let done = function.add_block("done");
        let other = function.add_block("other");

        branch(&entry, 0, &inner, &second);
        jump(&inner, &outer);
        jump(&outer, &done);
        branch(&second, 1, &outer, &third);
        branch(&third, 2, &done, &other);
        emit(&done, Op::Ret, vec![BytecodeOperand::immediate(4)]);
        emit(&other, Op::Ret, vec![BytecodeOperand::immediate(5)]);

        Optimise::run(&mut function);

        assert_eq!(function.blocks.iter().collect::<Vec<_>>(), [&entry, &second, &third, &done, &other]);
        assert_eq!(done.borrow().index, 3);
        for block in [&entry, &second, &third] {
            assert_eq!(block.borrow().code()[0].args()[1].block().as_ref(), Some(&done));
        }
        assert_eq!(third.borrow().code()[0].args()[2].block(), Some(other));
        Ok(())
    });
}

#[test]
fn cyclic_jumps_keep_their_back_edge() {
    fact("ASL.Tests.Unit.BranchShortcutTests.CyclicJumpsKeepTheirBackEdge", || {
        let mut function = BytecodeFunction::new(None, "cycle");
        function.parameter_types.push(BytecodeType::Bool);
        let entry = function.add_block("entry");
        let left = function.add_block("left");
        let right = function.add_block("right");
        branch(&entry, 0, &left, &right);
        jump(&left, &right);
        jump(&right, &left);

        Optimise::run(&mut function);

        assert_eq!(left.borrow().code()[0].args()[0].block().as_ref(), Some(&right));
        assert_eq!(right.borrow().code()[0].args()[0].block(), Some(left));
        Ok(())
    });
}

#[test]
fn continue_and_unwind_both_run_finally() {
    fact("ASL.Tests.Unit.BranchShortcutTests.ContinueAndUnwindBothRunFinally", || {
        let source = CsFile::load("Unit/BranchShortcutTests.cs").local("ContinueAndUnwindBothRunFinally", "source");
        let script = forge(&source, ASLOptions::new())?;
        assert_eq!(run_plain(&script)?.as_deref(), Some("62"));
        script.dispose();
        let image = ASLX::compile(&source, None).map_err(|e| e.to_string())?;
        let loaded = <dyn ASLScript>::load(&image.bytes, None).map_err(|e| e.to_string())?;
        assert_eq!(run_plain(&loaded)?.as_deref(), Some("62"));
        loaded.dispose();
        Ok(())
    });
}
