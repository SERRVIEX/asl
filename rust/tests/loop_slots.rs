mod support;

use asl::bytecode::bytecode_instruction::OperandKind;
use asl::bytecode::op::Op;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::cs::CsFile;
use support::{expect, fact, forge, run_plain, run_table};

const CASES: &str = "Unit/LoopSlotTests.cs";

fn options() -> ASLOptions {
    let mut options = ASLOptions::new();
    options.standard_library = false;
    options
}

#[test]
fn row_offset_moves_outside_the_inner_loop_only() {
    fact("ASL.Tests.Unit.LoopSlotTests.RowOffsetMovesOutsideTheInnerLoopOnly", || {
        let cases = CsFile::load(CASES);
        let source = cases.konst("Grid");
        let (_, module, _) = <dyn ASLScript>::compile(source, Some(&options())).map_err(|e| e.to_string())?;
        let grid = module.functions.iter().find(|f| f.borrow().symbol().is_some_and(|s| s.name() == "grid")).unwrap().borrow();
        let mut offsets = Vec::new();
        for (b, block) in grid.blocks.iter().enumerate() {
            for ip in &block.borrow().instructions {
                if ip.op == Op::Mul {
                    offsets.push((b, ip.result));
                }
            }
        }
        assert_eq!(offsets.len(), 1);
        let (row, offset) = offsets[0];
        assert_ne!(row, 0);
        let cell = grid.blocks.iter().position(|block| {
            block.borrow().instructions.iter().any(|ip| {
                ip.op == Op::Add && ip.operands.iter().any(|o| o.kind() == OperandKind::Register && o.index() == offset)
            })
        });
        assert_ne!(row, cell.unwrap());
        check_image("99", source)
    });
}

#[test]
fn loop_motion_preserves_writes_faults_and_rounding() {
    let cases: Vec<_> = CsFile::load(CASES)
        .rows("LoopMotionPreservesWritesFaultsAndRounding")
        .into_iter()
        .map(|row| (row[0].str().to_string(), row[1].str().to_string()))
        .collect();
    assert!(!cases.is_empty());
    run_table("ASL.Tests.Unit.LoopSlotTests.LoopMotionPreservesWritesFaultsAndRounding", cases, |expected, source| {
        check_image(expected, source)
    });
}

fn check_image(expected: &str, source: &str) -> Result<(), String> {
    let script = forge(source, options())?;
    let got = run_plain(&script);
    script.dispose();
    expect(Some(expected), got)?;
    let bytes = ASLX::compile(source, Some(&options())).map_err(|e| e.to_string())?.bytes;
    let loaded = <dyn ASLScript>::load(&bytes, None).map_err(|e| e.to_string())?;
    let got = run_plain(&loaded);
    loaded.dispose();
    expect(Some(expected), got)
}
