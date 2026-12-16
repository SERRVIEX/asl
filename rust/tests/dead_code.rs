mod support;

use asl::bytecode::bytecode_instruction::{BytecodeFunction, BytecodeInstruction, BytecodeOperand};
use asl::bytecode::bytecode_type::BytecodeType;
use asl::bytecode::op::Op;
use asl::bytecode::optimise::Optimise;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, expect, fact, forge, run_plain, run_table};

const CASES: &str = "Unit/DeadCodeTests.cs";

#[test]
fn dead_arithmetic_includes_overwritten_stores_and_unused_recurrences() {
    fact("ASL.Tests.Unit.DeadCodeTests.DeadArithmeticIncludesOverwrittenStoresAndUnusedRecurrences", || {
        let cases = CsFile::load(CASES);
        let source = cases.konst("Prune");
        let (_, module, _) = <dyn ASLScript>::compile(source, None).map_err(|e| e.to_string())?;
        let body = module.functions.iter().find(|f| f.borrow().symbol().is_some_and(|m| m.name() == "prune")).unwrap().borrow();
        for block in &body.blocks {
            assert!(block.borrow().instructions.iter().all(|ip| ip.op != Op::Mul));
        }
        check_image("12", source)
    });
}

#[test]
fn promoted_write_can_die_before_another_write_but_keeps_its_inputs_when_read() {
    fact("ASL.Tests.Unit.DeadCodeTests.PromotedWriteCanDieBeforeAnotherWriteButKeepsItsInputsWhenRead", || {
        let mut function = BytecodeFunction::new(None, "promoted");
        function.return_type = BytecodeType::Int;
        function.parameter_types.push(BytecodeType::Int);
        let block = function.add_block("entry");
        let mut alloc = BytecodeInstruction::new();
        alloc.op = Op::Alloca;
        alloc.result = function.next_register();
        alloc.r#type = BytecodeType::Int;
        alloc.int_constant = 1;
        block.borrow_mut().instructions.push(alloc);
        let slot = BytecodeOperand::slot(0, 4, false);
        for op in [Op::Mul, Op::Sub, Op::Add] {
            let mut ip = BytecodeInstruction::new();
            ip.op = op;
            ip.r#type = BytecodeType::Int;
            ip.result = 0;
            ip.result_is_slot = true;
            ip.result_slot_width = 4;
            ip.operands = vec![if op == Op::Add { slot.clone() } else { BytecodeOperand::parameter(0) }, BytecodeOperand::immediate(5)];
            block.borrow_mut().instructions.push(ip);
        }
        let mut ret = BytecodeInstruction::new();
        ret.op = Op::Ret;
        ret.r#type = BytecodeType::Int;
        ret.operands = vec![slot];
        block.borrow_mut().instructions.push(ret);

        Optimise::run(&mut function);
        let ops: Vec<_> = block.borrow().code().iter().map(|ip| ip.op).collect();
        assert_eq!(ops, [Op::Alloca, Op::Sub, Op::Add, Op::Ret]);
        Ok(())
    });
}

#[test]
fn paths_aliases_and_observable_effects_survive() {
    let cases: Vec<_> = CsFile::load(CASES)
        .rows("PathsAliasesAndObservableEffectsSurvive")
        .into_iter()
        .map(|row| (row[0].str().to_string(), row[1].str().to_string()))
        .collect();
    assert!(!cases.is_empty());
    run_table("ASL.Tests.Unit.DeadCodeTests.PathsAliasesAndObservableEffectsSurvive", cases, |expected, source| {
        check_image(expected, source)
    });
}

fn check_image(expected: &str, source: &str) -> Result<(), String> {
    let script = forge(source, ASLOptions::new())?;
    let got = run_plain(&script);
    script.dispose();
    expect(Some(expected), got)?;
    let bytes = ASLX::compile(source, None).map_err(|e| e.to_string())?.bytes;
    let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
    let got = run_plain(&loaded);
    loaded.dispose();
    expect(Some(expected), got)
}
