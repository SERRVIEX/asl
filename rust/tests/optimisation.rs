//! The C# `Tests/Unit/ExpressionOptimisationTests.cs` (cross-block value reuse and comparison fusion, including
//! the paths where reuse is unsafe), `Tests/Unit/LoopAndInlineOptimisationTests.cs` (inlining, numeric evaluation
//! and loop motion preserve checked operations and number rules) and `Tests/Unit/CompilationReleaseTests.cs` (what a
//! compilation lets go of once it is done with its syntax).

mod support;

use std::rc::Rc;

use asl::bytecode::bytecode_generator::BytecodeGenerator;
use asl::bytecode::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeModule, BytecodeOperand, OperandKind};
use asl::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use asl::bytecode::op::Op;
use asl::bytecode::optimise::Optimise;
use asl::forge::forge_gate::ForgeGate;
use asl::forge::forge_module::ForgeModule;
use asl::image::ASLX;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use asl::semantics::compilation::Compilation;
use asl::semantics::symbol::Symbol;
use asl::source::SourceFile;
use support::cs::CsFile;
use support::*;

// ---- What the C# tests share

/// A C# `[Fact]` of `Tests/Unit` (`Class.Method`): `body` run as one case, its panic the failure.
fn unit(method: &str, body: fn()) {
    fact(&format!("ASL.Tests.Unit.{method}"), move || {
        body();
        Ok(())
    });
}

fn without_library() -> ASLOptions {
    let mut options = ASLOptions::new();
    options.standard_library = false;
    options
}

/// `ASLScript.Compile(source, options)`: the bytecode, every function's instructions.
fn compiled(source: &str, options: &ASLOptions) -> BytecodeModule {
    match <dyn ASLScript>::compile(source, Some(options)) {
        Ok((_, module, _)) => module,
        Err(failed) => panic!("does not compile: {failed}"),
    }
}

fn code(function: &BytecodeFunction) -> Vec<BytecodeInstruction> {
    function.blocks.iter().flat_map(|block| block.borrow().instructions.clone()).collect()
}

fn all_code(module: &BytecodeModule) -> Vec<BytecodeInstruction> {
    module.functions.iter().flat_map(|function| code(&function.borrow())).collect()
}

fn calls(instructions: &[BytecodeInstruction], name: &str) -> bool {
    instructions.iter().any(|ip| ip.op == Op::Call && ip.symbol.as_ref().is_some_and(|s| s.name() == name))
}

/// `script.Run()?.ToString()`.
fn ran(script: Result<Rc<dyn ASLScript>, String>) -> Option<String> {
    let script = script.unwrap_or_else(|e| panic!("does not compile: {e}"));
    let got = run_plain(&script).unwrap_or_else(|e| panic!("failed: {e}"));
    script.dispose();
    got
}

fn loaded(source: &str, options: &ASLOptions) -> Result<Rc<dyn ASLScript>, String> {
    let image = ASLX::compile(source, Some(options)).map_err(|e| e.to_string())?.bytes;
    <dyn ASLScript>::load(&image, None).map_err(|e| e.to_string())
}

/// The C#'s `CheckImage`: the same answer forged from source and loaded from its compiled file.
fn check_image(source: &str, expected: &str, standard_library: bool) {
    let mut options = ASLOptions::new();
    options.standard_library = standard_library;
    assert_eq!(ran(forge(source, options.clone())).as_deref(), Some(expected), "forged");
    assert_eq!(ran(loaded(source, &options)).as_deref(), Some(expected), "loaded");
}

// An instruction with these set and nothing else (its frozen copies are the crate's own)
fn instruction(op: Op, r#type: BytecodeType, result: i32, operands: Vec<BytecodeOperand>) -> BytecodeInstruction {
    let mut ip = BytecodeInstruction::new();
    ip.op = op;
    ip.r#type = r#type;
    ip.result = result;
    ip.operands = operands;
    ip
}

fn value(function: &mut BytecodeFunction, block: &BlockRef, op: Op, r#type: BytecodeType, operands: Vec<BytecodeOperand>) -> i32 {
    let result = function.next_register();
    block.borrow_mut().instructions.push(instruction(op, r#type, result, operands));
    result
}

fn void(block: &BlockRef, op: Op, operands: Vec<BytecodeOperand>) {
    block.borrow_mut().instructions.push(instruction(op, BytecodeType::default(), BytecodeInstruction::NO_RESULT, operands));
}

/// Whether a block still holds the instruction that defines a register.
fn holds(block: &BlockRef, register: i32) -> bool {
    block.borrow().instructions.iter().any(|ip| ip.has_result() && !ip.result_is_slot && ip.result == register)
}

fn position(block: &BlockRef, register: i32) -> usize {
    block.borrow().instructions.iter().position(|ip| ip.has_result() && ip.result == register).expect("held")
}

fn last_op(block: &BlockRef) -> Op {
    block.borrow().instructions.last().expect("an instruction").op
}

fn param(index: i32) -> BytecodeOperand {
    BytecodeOperand::parameter(index)
}

fn imm(constant: i64) -> BytecodeOperand {
    BytecodeOperand::immediate(constant)
}

fn reg(index: i32) -> BytecodeOperand {
    BytecodeOperand::register(index)
}

fn to(block: &BlockRef) -> BytecodeOperand {
    BytecodeOperand::for_block(block)
}

fn rows(path: &str, method: &str) -> Vec<(String, String)> {
    let file = CsFile::load(path);
    let rows: Vec<(String, String)> = file.rows(method).iter().map(|row| (row[0].str().to_string(), row[1].str().to_string())).collect();
    assert!(!rows.is_empty(), "no rows for {method}");
    rows
}

// ---- ExpressionOptimisationTests

fn expression_function() -> BytecodeFunction {
    let mut function = BytecodeFunction::new(None, "test");
    function.return_type = BytecodeType::Int;
    function.parameter_types.extend([BytecodeType::Int, BytecodeType::Int, BytecodeType::Bool]);
    function
}

#[test]
fn a_calculation_dominating_both_branches_is_computed_once() {
    unit("ExpressionOptimisationTests.ACalculationDominatingBothBranchesIsComputedOnce", a_calculation_dominating_both_branches_is_computed_once_);
}

fn a_calculation_dominating_both_branches_is_computed_once_() {
    const SOURCE: &str = r#"function calculate(a: int, b: int, choose: bool): int
{
    const original = a * b;
    if (choose) { return a * b + original; }
    return a * b - original;
}
return calculate(5, 7, true) + calculate(5, 7, false);"#;
    let module = compiled(SOURCE, &without_library());
    let functions: Vec<_> =
        module.functions.iter().filter(|f| f.borrow().symbol().is_some_and(|s| s.name() == "calculate")).collect();
    assert_eq!(functions.len(), 1);
    let instructions = code(&functions[0].borrow());
    assert_eq!(instructions.iter().filter(|ip| ip.op == Op::Mul).count(), 1);
    assert!(!instructions.iter().any(|ip| ip.op == Op::Load || ip.op == Op::Store));
    assert_eq!(ran(forge(SOURCE, ASLOptions::new())).as_deref(), Some("70"));
    assert_eq!(ran(loaded(SOURCE, &without_library())).as_deref(), Some("70"));
}

#[test]
fn forwarded_parameter_locals_keep_small_helpers_inlineable() {
    unit("ExpressionOptimisationTests.ForwardedParameterLocalsKeepSmallHelpersInlineable", forwarded_parameter_locals_keep_small_helpers_inlineable_);
}

fn forwarded_parameter_locals_keep_small_helpers_inlineable_() {
    const SOURCE: &str = r#"function square(value: int): int { return value * value; }
return square(7);"#;
    let module = compiled(SOURCE, &without_library());
    assert!(!calls(&all_code(&module), "square"));
    assert_eq!(ran(forge(SOURCE, ASLOptions::new())).as_deref(), Some("49"));
}

#[test]
fn inlining_refreshes_a_cached_plan_after_optimising_its_callee() {
    unit("ExpressionOptimisationTests.InliningRefreshesACachedPlanAfterOptimisingItsCallee", inlining_refreshes_a_cached_plan_after_optimising_its_callee_);
}

fn inlining_refreshes_a_cached_plan_after_optimising_its_callee_() {
    // early caches combine's plan, then combine is optimised before later uses that plan.
    // Inlining offset makes two equal products; reusing one changes the returned add's operands.
    const SOURCE: &str = r#"function early(value: int): int { return combine(value); }
function combine(value: int): int { return offset(value) + 3 * value; }
function later(value: int): int { return combine(value); }
function offset(value: int): int { return 3 * value + 1; }
return early(3) + later(4);"#;
    assert_eq!(ran(loaded(SOURCE, &without_library())).as_deref(), Some("44"));
}

#[test]
fn sibling_branches_do_not_share_their_calculations() {
    unit("ExpressionOptimisationTests.SiblingBranchesDoNotShareTheirCalculations", sibling_branches_do_not_share_their_calculations_);
}

fn sibling_branches_do_not_share_their_calculations_() {
    let mut function = expression_function();
    let entry = function.add_block("entry");
    let left = function.add_block("left");
    let right = function.add_block("right");
    void(&entry, Op::BrIf, vec![param(2), to(&left), to(&right)]);
    let a = value(&mut function, &left, Op::Mul, BytecodeType::Int, vec![param(0), param(1)]);
    void(&left, Op::Ret, vec![reg(a)]);
    let b = value(&mut function, &right, Op::Mul, BytecodeType::Int, vec![param(0), param(1)]);
    void(&right, Op::Ret, vec![reg(b)]);

    assert_eq!(Optimise::reuse_expressions(&mut function), 0);
    assert_eq!(code(&function).iter().filter(|ip| ip.op == Op::Mul).count(), 2);
}

#[test]
fn a_handler_does_not_reuse_work_after_the_throwing_instruction() {
    unit("ExpressionOptimisationTests.AHandlerDoesNotReuseWorkAfterTheThrowingInstruction", a_handler_does_not_reuse_work_after_the_throwing_instruction_);
}

fn a_handler_does_not_reuse_work_after_the_throwing_instruction_() {
    let mut function = expression_function();
    let entry = function.add_block("entry");
    let handler = function.add_block("handler");
    value(&mut function, &entry, Op::Div, BytecodeType::Int, vec![param(0), param(1)]);
    entry.borrow_mut().instructions.last_mut().unwrap().unwind = Some(handler.clone());
    let normal = value(&mut function, &entry, Op::Mul, BytecodeType::Int, vec![param(0), param(1)]);
    void(&entry, Op::Ret, vec![reg(normal)]);
    let caught = value(&mut function, &handler, Op::Mul, BytecodeType::Int, vec![param(0), param(1)]);
    void(&handler, Op::Ret, vec![reg(caught)]);

    assert_eq!(Optimise::reuse_expressions(&mut function), 0);
    assert_eq!(code(&function).iter().filter(|ip| ip.op == Op::Mul).count(), 2);
}

#[test]
fn a_comparison_fuses_across_independent_work() {
    let cases = vec![
        ("comparison: CmpLt, fused: BrLt".to_string(), (Op::CmpLt, Op::BrLt)),
        ("comparison: CmpLtReal, fused: BrLtReal".to_string(), (Op::CmpLtReal, Op::BrLtReal)),
    ];
    run_table("ASL.Tests.Unit.ExpressionOptimisationTests.AComparisonFusesAcrossIndependentWork", cases, |_, &(comparison, fused)| {
        let mut function = expression_function();
        let entry = function.add_block("entry");
        let yes = function.add_block("yes");
        let no = function.add_block("no");
        let r#type = if comparison == Op::CmpLtReal { BytecodeType::Double } else { BytecodeType::Int };
        let compare = value(&mut function, &entry, comparison, r#type, vec![param(0), param(1)]);
        let independent = value(&mut function, &entry, Op::Add, BytecodeType::Int, vec![param(0), imm(3)]);
        void(&entry, Op::BrIf, vec![reg(compare), to(&yes), to(&no)]);
        void(&yes, Op::Ret, vec![reg(independent)]);
        void(&no, Op::Ret, vec![imm(0)]);

        assert_eq!(Optimise::fuse_compare_branches(&mut function), 1);
        assert_eq!(last_op(&entry), fused);
        assert!(!code(&function).iter().any(|ip| ip.op == comparison));
        assert!(holds(&entry, independent));
        Ok(())
    });
}

#[test]
fn a_comparison_of_a_slot_stays_before_its_write() {
    unit("ExpressionOptimisationTests.AComparisonOfASlotStaysBeforeItsWrite", a_comparison_of_a_slot_stays_before_its_write_);
}

fn a_comparison_of_a_slot_stays_before_its_write_() {
    let mut function = expression_function();
    let entry = function.add_block("entry");
    let yes = function.add_block("yes");
    let no = function.add_block("no");
    let compare = value(&mut function, &entry, Op::CmpLt, BytecodeType::Int, vec![BytecodeOperand::slot(0, 4, false), imm(10)]);
    value(&mut function, &entry, Op::Add, BytecodeType::Int, vec![param(0), imm(3)]);
    {
        let mut block = entry.borrow_mut();
        let write = block.instructions.last_mut().unwrap();
        write.result = 0;
        write.result_is_slot = true;
        write.result_slot_width = 4;
    }
    void(&entry, Op::BrIf, vec![reg(compare), to(&yes), to(&no)]);
    void(&yes, Op::Ret, vec![imm(1)]);
    void(&no, Op::Ret, vec![imm(0)]);

    assert_eq!(Optimise::fuse_compare_branches(&mut function), 0);
    assert_eq!(last_op(&entry), Op::BrIf);
}

#[test]
fn narrowing_stores_are_not_forwarded_as_wide_values() {
    unit("ExpressionOptimisationTests.NarrowingStoresAreNotForwardedAsWideValues", narrowing_stores_are_not_forwarded_as_wide_values_);
}

fn narrowing_stores_are_not_forwarded_as_wide_values_() {
    let mut function = expression_function();
    let entry = function.add_block("entry");
    let narrow = BytecodeType::of_kind(BytecodeTypeKind::I8);
    let address = value(&mut function, &entry, Op::Alloca, narrow.clone(), vec![]);
    let wide = value(&mut function, &entry, Op::Add, BytecodeType::Int, vec![param(0), imm(10)]);
    void(&entry, Op::Store, vec![reg(wide), reg(address)]);
    entry.borrow_mut().instructions.last_mut().unwrap().r#type = narrow.clone();
    let load = value(&mut function, &entry, Op::Load, narrow, vec![reg(address)]);
    void(&entry, Op::Ret, vec![reg(load)]);

    assert_eq!(Optimise::reuse_expressions(&mut function), 0);
    assert!(holds(&entry, load));
    assert!(entry.borrow().instructions.iter().any(|ip| ip.op == Op::Store));
}

#[test]
fn reuse_keeps_mutation_loops_exceptions_and_number_rules() {
    let cases: Vec<(String, (String, String))> = rows("Unit/ExpressionOptimisationTests.cs", "ReuseKeepsMutationLoopsExceptionsAndNumberRules")
        .into_iter()
        .enumerate()
        .map(|(i, row)| (format!("ReuseKeepsMutationLoopsExceptionsAndNumberRules#{i}"), row))
        .collect();
    run_table("ASL.Tests.Unit.ExpressionOptimisationTests.ReuseKeepsMutationLoopsExceptionsAndNumberRules", cases, |_, (expected, source)| {
        let script = forge(source, ASLOptions::new())?;
        let got = run_plain(&script);
        script.dispose();
        expect(Some(expected), got)
    });
}

// ---- LoopAndInlineOptimisationTests

#[test]
fn checked_array_swaps_inline_and_still_swap_aliased_indices() {
    unit("LoopAndInlineOptimisationTests.CheckedArraySwapsInlineAndStillSwapAliasedIndices", checked_array_swaps_inline_and_still_swap_aliased_indices_);
}

fn checked_array_swaps_inline_and_still_swap_aliased_indices_() {
    const SOURCE: &str = r#"function swap(values: int[], a: int, b: int)
{
    const held = values[a];
    values[a] = values[b];
    values[b] = held;
}
const values = [4, 7, 9];
swap(values, 0, 2);
swap(values, 1, 1);
return values[0] * 100 + values[1] * 10 + values[2];"#;
    let instructions = all_code(&compiled(SOURCE, &without_library()));
    assert!(!calls(&instructions, "swap"));
    assert!(instructions.iter().any(|ip| ip.op == Op::ArrayLoad));
    assert!(instructions.iter().any(|ip| ip.op == Op::ArrayStore));
    check_image(SOURCE, "974", false);
}

#[test]
fn numeric_identity_and_constant_returns_inline_and_fold_the_caller() {
    unit("LoopAndInlineOptimisationTests.NumericIdentityAndConstantReturnsInlineAndFoldTheCaller", numeric_identity_and_constant_returns_inline_and_fold_the_caller_);
}

fn numeric_identity_and_constant_returns_inline_and_fold_the_caller_() {
    const SOURCE: &str = r#"function identity(value: int): int { return value; }
function answer(): int { return 21; }
return identity(answer()) * 2;"#;
    let instructions = all_code(&compiled(SOURCE, &without_library()));
    assert!(!instructions.iter().any(|ip| ip.op == Op::Call));
    assert!(!instructions.iter().any(|ip| ip.op == Op::Mul));
    check_image(SOURCE, "42", false);
}

#[test]
fn inlining_assigns_the_return_after_the_callees_side_effects() {
    unit("LoopAndInlineOptimisationTests.InliningAssignsTheReturnAfterTheCalleesSideEffects", inlining_assigns_the_return_after_the_callees_side_effects_);
}

fn inlining_assigns_the_return_after_the_callees_side_effects_() {
    const SOURCE: &str = r#"class Observation { public static seen: int; }
function observe(ref value: int) { Observation.seen = value; }
function helper(value: int, ref original: int): int
{
    const result = value + 5;
    observe(ref original);
    return result;
}
let value = 9;
value = helper(value, ref value);
return Observation.seen + " " + value;"#;
    let instructions = all_code(&compiled(SOURCE, &ASLOptions::new()));
    assert!(!calls(&instructions, "helper"));
    check_image(SOURCE, "9 14", true);
}

#[test]
fn runtime_and_image_keep_faults_overflow_rounding_and_loop_mutation() {
    let method = "RuntimeAndImageKeepFaultsOverflowRoundingAndLoopMutation";
    let cases: Vec<(String, (String, String))> = rows("Unit/LoopAndInlineOptimisationTests.cs", method)
        .into_iter()
        .enumerate()
        .map(|(i, row)| (format!("{method}#{i}"), row))
        .collect();
    run_table("ASL.Tests.Unit.LoopAndInlineOptimisationTests.RuntimeAndImageKeepFaultsOverflowRoundingAndLoopMutation", cases, |_, (expected, source)| {
        let forged = forge(source, ASLOptions::new())?;
        let got = run_plain(&forged);
        forged.dispose();
        expect(Some(expected), got).map_err(|e| format!("forged: {e}"))?;
        let image = loaded(source, &ASLOptions::new())?;
        let got = run_plain(&image);
        image.dispose();
        expect(Some(expected), got).map_err(|e| format!("loaded: {e}"))
    });
}

// A loop: entry (a local, then into the header), the header testing parameter 0, its body and what follows
fn loop_function() -> (BytecodeFunction, BlockRef, BlockRef) {
    let mut function = BytecodeFunction::new(None, "loop");
    function.return_type = BytecodeType::Int;
    function.parameter_types.extend([BytecodeType::Bool, BytecodeType::Int]);
    let entry = function.add_block("entry");
    let header = function.add_block("header");
    let body = function.add_block("body");
    let done = function.add_block("done");
    value(&mut function, &entry, Op::Alloca, BytecodeType::Int, vec![]);
    void(&entry, Op::Br, vec![to(&header)]);
    void(&header, Op::BrIf, vec![param(0), to(&body), to(&done)]);
    void(&done, Op::Ret, vec![imm(0)]);
    (function, entry, body)
}

fn finish_loop(function: &BytecodeFunction, body: &BlockRef) {
    void(body, Op::Br, vec![to(&function.blocks[1])]);
}

#[test]
fn an_invariant_chain_moves_before_the_loop_but_loads_and_division_stay_inside() {
    unit("LoopAndInlineOptimisationTests.AnInvariantChainMovesBeforeTheLoopButLoadsAndDivisionStayInside", an_invariant_chain_moves_before_the_loop_but_loads_and_division_stay_inside_);
}

fn an_invariant_chain_moves_before_the_loop_but_loads_and_division_stay_inside_() {
    let (mut function, entry, body) = loop_function();
    let first = value(&mut function, &body, Op::Mul, BytecodeType::Int, vec![param(1), imm(3)]);
    let next = value(&mut function, &body, Op::Add, BytecodeType::Int, vec![reg(first), imm(2)]);
    let changing = value(&mut function, &body, Op::Mul, BytecodeType::Int, vec![BytecodeOperand::slot(0, 4, false), imm(3)]);
    let divides = value(&mut function, &body, Op::Div, BytecodeType::Int, vec![imm(10), param(1)]);
    finish_loop(&function, &body);

    assert_eq!(Optimise::hoist_loop_invariants(&mut function), 2);
    assert!(holds(&entry, first));
    assert!(holds(&entry, next));
    assert!(holds(&body, changing));
    assert!(holds(&body, divides));
    assert_eq!(last_op(&entry), Op::Br);
    assert!(position(&entry, first) < position(&entry, next));
}

#[test]
fn loops_with_exception_entries_or_calls_are_left_in_place() {
    unit("LoopAndInlineOptimisationTests.LoopsWithExceptionEntriesOrCallsAreLeftInPlace", loops_with_exception_entries_or_calls_are_left_in_place_);
}

fn loops_with_exception_entries_or_calls_are_left_in_place_() {
    for exception in [false, true] {
        let (mut function, _, body) = loop_function();
        let made = value(&mut function, &body, Op::Mul, BytecodeType::Int, vec![param(1), imm(3)]);
        if exception {
            let done = function.blocks.last().unwrap().clone();
            body.borrow_mut().instructions.last_mut().unwrap().unwind = Some(done);
        } else {
            void(&body, Op::Call, vec![]);
        }

        finish_loop(&function, &body);
        assert_eq!(Optimise::hoist_loop_invariants(&mut function), 0);
        assert!(holds(&body, made));
    }
}

#[test]
fn folding_rounds_every_float_operation_and_keeps_integer_divide_by_zero() {
    unit("LoopAndInlineOptimisationTests.FoldingRoundsEveryFloatOperationAndKeepsIntegerDivideByZero", folding_rounds_every_float_operation_and_keeps_integer_divide_by_zero_);
}

fn folding_rounds_every_float_operation_and_keeps_integer_divide_by_zero_() {
    let mut function = BytecodeFunction::new(None, "numbers");
    let entry = function.add_block("entry");
    let single = BytecodeType::of_kind(BytecodeTypeKind::F32);
    let sum = value(
        &mut function,
        &entry,
        Op::AddReal,
        single.clone(),
        vec![BytecodeOperand::immediate_real(16777216.0), BytecodeOperand::immediate_real(1.0)],
    );
    let difference = value(&mut function, &entry, Op::SubReal, single, vec![reg(sum), BytecodeOperand::immediate_real(16777216.0)]);
    let fault = value(&mut function, &entry, Op::Div, BytecodeType::Int, vec![imm(3), imm(0)]);
    void(&entry, Op::Ret, vec![reg(difference)]);

    assert!(Optimise::fold_numeric_constants(&mut function) > 0);
    let block = entry.borrow();
    assert_eq!(block.instructions.last().unwrap().operands[0].real_value(), 0.0);
    assert!(block.instructions.iter().any(|ip| ip.result == fault && ip.op == Op::Div));
    assert!(!block.instructions.iter().any(|ip| matches!(ip.op, Op::AddReal | Op::SubReal)));
}

#[test]
fn constants_exposed_by_inlining_also_fold_fused_branches() {
    unit("LoopAndInlineOptimisationTests.ConstantsExposedByInliningAlsoFoldFusedBranches", constants_exposed_by_inlining_also_fold_fused_branches_);
}

fn constants_exposed_by_inlining_also_fold_fused_branches_() {
    let mut function = BytecodeFunction::new(None, "branch");
    let entry = function.add_block("entry");
    let yes = function.add_block("yes");
    let no = function.add_block("no");
    let made = value(&mut function, &entry, Op::Mul, BytecodeType::Int, vec![imm(6), imm(7)]);
    entry.borrow_mut().instructions.push(instruction(
        Op::BrEq,
        BytecodeType::Int,
        BytecodeInstruction::NO_RESULT,
        vec![reg(made), imm(42), to(&yes), to(&no)],
    ));
    void(&yes, Op::Ret, vec![imm(1)]);
    void(&no, Op::Ret, vec![imm(0)]);

    assert!(Optimise::fold_numeric_constants(&mut function) > 0);
    let block = entry.borrow();
    let branch = block.instructions.last().unwrap();
    assert_eq!(branch.op, Op::Br);
    assert_eq!(branch.operands.len(), 1);
    assert!(branch.operands[0].block().is_some_and(|b| b == yes));
}

#[test]
fn folding_leaves_boolean_real_conversions_and_slot_narrowing_to_the_backend() {
    unit("LoopAndInlineOptimisationTests.FoldingLeavesBooleanRealConversionsAndSlotNarrowingToTheBackend", folding_leaves_boolean_real_conversions_and_slot_narrowing_to_the_backend_);
}

fn folding_leaves_boolean_real_conversions_and_slot_narrowing_to_the_backend_() {
    let mut function = BytecodeFunction::new(None, "conversions");
    let entry = function.add_block("entry");
    value(&mut function, &entry, Op::Conv, BytecodeType::Bool, vec![BytecodeOperand::immediate_real(257.0)]);
    entry.borrow_mut().instructions.last_mut().unwrap().second_type = BytecodeType::Double;
    value(&mut function, &entry, Op::Conv, BytecodeType::Int, vec![imm(257)]);
    {
        let mut block = entry.borrow_mut();
        let narrow = block.instructions.last_mut().unwrap();
        narrow.second_type = BytecodeType::Int;
        narrow.result = 0;
        narrow.result_is_slot = true;
        narrow.result_slot_width = 1;
    }

    assert_eq!(Optimise::fold_numeric_constants(&mut function), 0);
    let block = entry.borrow();
    assert_eq!(block.instructions[0].op, Op::Conv);
    assert_eq!(block.instructions[1].op, Op::Conv);
}

#[test]
fn narrow_integer_shifts_use_the_same_five_bit_count_as_the_backend() {
    unit("LoopAndInlineOptimisationTests.NarrowIntegerShiftsUseTheSameFiveBitCountAsTheBackend", narrow_integer_shifts_use_the_same_five_bit_count_as_the_backend_);
}

fn narrow_integer_shifts_use_the_same_five_bit_count_as_the_backend_() {
    let mut function = BytecodeFunction::new(None, "shift");
    let entry = function.add_block("entry");
    let shift = value(&mut function, &entry, Op::Shl, BytecodeType::of_kind(BytecodeTypeKind::I8), vec![imm(1), imm(32)]);
    void(&entry, Op::Ret, vec![reg(shift)]);

    assert!(Optimise::fold_numeric_constants(&mut function) > 0);
    let block = entry.borrow();
    let returned = &block.instructions.last().unwrap().operands[0];
    assert_eq!(returned.kind(), OperandKind::Immediate);
    assert_eq!(returned.constant(), 1);
}

#[test]
fn branch_cleanup_removes_an_unreachable_exception_region_together() {
    unit("LoopAndInlineOptimisationTests.BranchCleanupRemovesAnUnreachableExceptionRegionTogether", branch_cleanup_removes_an_unreachable_exception_region_together_);
}

fn branch_cleanup_removes_an_unreachable_exception_region_together_() {
    let mut function = BytecodeFunction::new(None, "cleanup");
    function.parameter_types.push(BytecodeType::Bool);
    let entry = function.add_block("entry");
    let orphan = function.add_block("orphan");
    let left = function.add_block("left");
    let right = function.add_block("right");
    void(&entry, Op::Ret, vec![imm(0)]);
    let exception = value(&mut function, &orphan, Op::LandingPad, BytecodeType::Pointer, vec![]);
    void(&orphan, Op::BrIf, vec![param(0), to(&left), to(&right)]);
    void(&left, Op::ThrowTo, vec![reg(exception), to(&entry)]);
    void(&right, Op::ThrowTo, vec![reg(exception), to(&entry)]);

    assert_eq!(Optimise::merge_blocks(&mut function), 3);
    assert_eq!(function.blocks.len(), 1);
    assert!(function.blocks[0] == entry);
}

// ---- CompilationReleaseTests

const LIBRARY: &str = r#"module Kept
{
    public type Mapper = (value: int) => int;
    public class Settings
    {
        public static values = [1, 2, 3];
        public static function map(value: int = 4): int
        {
            const factor = 3;
            const apply: Mapper = (x: int) => { return x * factor; };
            return apply(value) + values[0];
        }
    }
}"#;

fn diagnostics(compilation: &Compilation) -> String {
    compilation.diagnostics().items().iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")
}

fn bound_library() -> Compilation {
    let compilation = Compilation::new();
    compilation.set_lint(false);
    compilation.add_source(Rc::new(SourceFile::new("kept.asl", LIBRARY)));
    assert!(compilation.declare(), "{}", diagnostics(&compilation));
    assert!(compilation.bind_bodies(), "{}", diagnostics(&compilation));
    compilation
}

fn map_of(library: &Compilation) -> asl::semantics::symbol::MethodSymbol {
    let settings = library.find_type("Kept.Settings", -1).expect("Kept.Settings");
    settings
        .members()
        .into_iter()
        .find_map(|m| match m {
            Symbol::Method(method) if method.name() == "map" => Some(method),
            _ => None,
        })
        .expect("map")
}

#[test]
fn released_syntax_does_not_retain_field_or_bound_closure_trees() {
    unit("CompilationReleaseTests.ReleasedSyntaxDoesNotRetainFieldOrBoundClosureTrees", released_syntax_does_not_retain_field_or_bound_closure_trees_);
}

fn released_syntax_does_not_retain_field_or_bound_closure_trees_() {
    let library = bound_library();
    let settings = library.find_type("Kept.Settings", -1).expect("Kept.Settings");
    let field = settings
        .members()
        .into_iter()
        .find_map(|m| match m {
            Symbol::Field(field) if field.name() == "values" => Some(field),
            _ => None,
        })
        .expect("values");
    let method = map_of(&library);
    let closures: Vec<_> = library.bodies().keys().filter_map(|m| library.closure_for(m)).collect();
    assert!(!closures.is_empty());
    assert!(field.initializer().is_some());
    assert!(field.inferred_initializer().is_some());
    assert!(closures.iter().all(|closure| closure.syntax().is_some()));

    library.release_syntax();

    assert!(field.initializer().is_none());
    assert!(field.inferred_initializer().is_none());
    assert!(method.body().is_none());
    assert!(closures.iter().all(|closure| closure.syntax().is_none() && closure.body().is_some()));
    assert!(method.parameters()[0].default_value().is_some());
    assert!(library.body_of(&method).is_some());
    assert!(library.files().is_empty());
}

#[test]
fn a_new_script_still_uses_released_library_initializers_closures_and_defaults() {
    unit("CompilationReleaseTests.ANewScriptStillUsesReleasedLibraryInitializersClosuresAndDefaults", a_new_script_still_uses_released_library_initializers_closures_and_defaults_);
}

fn a_new_script_still_uses_released_library_initializers_closures_and_defaults_() {
    let library = bound_library();
    library.release_syntax();
    let compilation = Compilation::with_library(library);
    compilation.set_lint(false);
    compilation.add_source(Rc::new(SourceFile::new(
        "caller.asl",
        r#"module Caller
{
    import { Settings } from Kept;
    public class Program
    {
        public static function run(): int { return Settings.map() + Settings.map(5); }
    }
}"#,
    )));
    assert!(compilation.declare(), "{}", diagnostics(&compilation));
    assert!(compilation.bind_bodies(), "{}", diagnostics(&compilation));
    let mut bytecode = BytecodeModule::new("release");
    BytecodeGenerator::new(compilation.clone(), &mut bytecode).generate_all();
    let run = bytecode.functions.iter().find(|f| f.borrow().name() == "Caller.Program.run").cloned().expect("Caller.Program.run");

    let _gate = ForgeGate::enter();
    let module = ForgeModule::new(Some(Rc::new(bytecode)));
    assert!(module.initialize_statics(&compilation).is_empty());
    let mut reason = None;
    let function = module.compile(&run, &mut reason).unwrap_or_else(|| panic!("not lowered: {reason:?}"));
    assert_eq!(function.run(&[]), 29);
    function.dispose();
    module.dispose();
}

#[test]
fn releasing_own_compilation_preserves_the_shared_library_bodies() {
    unit("CompilationReleaseTests.ReleasingOwnCompilationPreservesTheSharedLibraryBodies", releasing_own_compilation_preserves_the_shared_library_bodies_);
}

fn releasing_own_compilation_preserves_the_shared_library_bodies_() {
    let library = bound_library();
    library.release_syntax();
    let method = map_of(&library);
    let body = library.body_of(&method).expect("map's body");
    let compilation = Compilation::with_library(library.clone());
    compilation.set_lint(false);
    compilation.add_source(Rc::new(SourceFile::new("caller.asl", "return 1;")));
    assert!(compilation.declare());
    assert!(compilation.bind_bodies());
    compilation.release();
    assert!(library.body_of(&method).is_some_and(|kept| kept == body));
    assert!(!compilation.own_types().is_empty());
}
