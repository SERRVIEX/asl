//! The C# `Tests/Unit` Forge cases of the bytecode-execution and runtime-memory work: `ForgeBulkTests`,
//! `ForgeBulkCopyTests`, `ForgeArrayFieldTests`, `ForgeBitwiseTests`, `ForgeDynamicCacheTests`,
//! `ForgeDynamicUnboxTests`, `ForgeFrameCompactionTests`, `ForgeEventLoopStorageTests`, `ForgeOwnerStorageTests`,
//! `ForgeRegisterTests`, `ForgeInstructionTests`, `ForgeStringJoinTests`, `StructStorageTests` and `SweeperLargeAllocationTests`.
//!
//! Each runs alone (the C# "Limits" collection runs alone too): Forge's heap, owners and forced threshold are one for
//! the process, and the library each thread compiles is its own.

mod support;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::time::Duration;

use asl::bytecode::bytecode_instruction::{BlockRef, BytecodeFunction, BytecodeInstruction, BytecodeOperand, FunctionRef};
use asl::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use asl::bytecode::op::Op;
use asl::forge::forge_arrays::ForgeArrays;
use asl::forge::forge_cells::ForgeCells;
use asl::forge::forge_compiler::ForgeCompiler;
use asl::forge::forge_event_loop::ForgeEventLoop;
use asl::forge::forge_function::ForgeFunction;
use asl::forge::forge_gate::ForgeGate;
use asl::forge::forge_instruction::ForgeInstruction;
use asl::forge::forge_limits::ForgeLimits;
use asl::forge::forge_listing::ForgeListing;
use asl::forge::forge_module::ForgeModule;
use asl::forge::forge_registers::{ForgeRegisterWords, ForgeRegisters};
use asl::forge::forge_roots::ForgeRoots;
use asl::forge::forge_runtime::{ForgeCallee, ForgeContext, ForgeStack};
use asl::forge::forge_stats::ForgeStats;
use asl::forge::forge_strings::ForgeStrings;
use asl::forge::forge_structs::ForgeStructs;
use asl::forge::forge_types::ForgeTypes;
use asl::forge::sweeper::Sweeper;
use asl::image::ASLX;
use asl::runtime::runtime_layout::RuntimeLayout;
use asl::runtime::foreign::HostObject;
use asl::scripting::asl_exception::{ASLException, ASLLimit, ASLLimitException};
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_runtime::ASLRuntime;
use asl::scripting::asl_script::ASLScript;
use asl::semantics::r#type::TypeSystem;
use asl::semantics::symbol::{AggregateKind, FieldSymbol, Symbol, TypeSymbol};
use asl::source::SourceFile;
use support::show;

// ---- What the cases share

const UNIT: &str = "ASL.Tests.Unit.";

// A C# `[Fact]` of `Tests/Unit` (`Class.Method`): run alone (one table at a time), on a thread with room for Forge's
// nested calls, and counted for the C# method
fn fact<F: FnOnce() + Send + 'static>(method: &str, body: F) {
    support::fact(&format!("{UNIT}{method}"), move || {
        body();
        Ok(())
    });
}

// A C# `[Theory]` of `Tests/Unit`: one case a row, each named by its values
fn theory<C: std::fmt::Debug + Send + 'static>(method: &str, rows: Vec<C>, body: impl Fn(&C) + Send + 'static) {
    let cases = rows.into_iter().map(|row| (format!("{row:?}"), row)).collect();
    support::run_table(&format!("{UNIT}{method}"), cases, move |_, row| {
        body(row);
        Ok(())
    });
}

// `Sweeper.ForcedThreshold = bytes` until dropped (the C#'s `finally { Sweeper.ForcedThreshold = null; }`)
struct Forced;

impl Forced {
    fn at(bytes: i64) -> Forced {
        Sweeper::set_forced_threshold(Some(bytes));
        Forced
    }
}

impl Drop for Forced {
    fn drop(&mut self) {
        Sweeper::set_forced_threshold(None);
    }
}

fn named(file_name: &str) -> ASLOptions {
    support::runtime_catalog_bootstrap();
    let mut options = ASLOptions::new();
    options.file_name = file_name.to_string();
    options
}

fn listed(file_name: &str) -> ASLOptions {
    let mut options = named(file_name);
    options.listings = true;
    options
}

// A script, disposed when dropped (the C#'s `using`)
struct Script(Rc<dyn ASLScript>);

impl std::ops::Deref for Script {
    type Target = Rc<dyn ASLScript>;
    fn deref(&self) -> &Rc<dyn ASLScript> {
        &self.0
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

fn forged(source: &str, options: ASLOptions) -> Script {
    Script(support::forge(source, options).unwrap_or_else(|e| panic!("does not compile: {e}")))
}

fn loaded(source: &str, options: ASLOptions) -> Script {
    let bytes = ASLX::compile(source, Some(&options)).unwrap_or_else(|e| panic!("does not compile: {e}")).bytes;
    Script(<dyn ASLScript>::load(&bytes, Some(options)).unwrap_or_else(|e| panic!("does not load: {e}")))
}

fn create(source: &str, options: ASLOptions, image: bool) -> Script {
    if image {
        loaded(source, options)
    } else {
        forged(source, options)
    }
}

// `script.Run()?.ToString()`, a throw a failure
fn ran(script: &Script) -> String {
    match script.run(&[]) {
        Ok(value) => value.map(|v| show(&v)).unwrap_or_default(),
        Err(e) => panic!("it threw: {}", e.message()),
    }
}

fn called(script: &Script, name: &str, arguments: &[Option<HostObject>]) -> Result<String, ASLException> {
    script.call(name, arguments).map(|v| v.map(|v| show(&v)).unwrap_or_default())
}

fn call(script: &Script, name: &str, arguments: &[Option<HostObject>]) -> String {
    called(script, name, arguments).unwrap_or_else(|e| panic!("{name} threw: {}", e.message()))
}

fn int(value: i32) -> Option<HostObject> {
    Some(Rc::new(value))
}

fn long(value: i64) -> Option<HostObject> {
    Some(Rc::new(value))
}

fn listing(script: &Script) -> String {
    ForgeListing::of(&***script).into_iter().map(|(_, listing)| listing).collect::<Vec<_>>().join("\n")
}

fn stopped_by(result: Result<String, ASLException>) -> Option<ASLLimit> {
    match result {
        Ok(got) => panic!("it was not stopped: {got}"),
        Err(e) => e.limit(),
    }
}

// What a panicking body unwound with, when it is a limit
fn limit_thrown<R>(body: impl FnOnce() -> R) -> ASLLimit {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(_) => panic!("no limit was thrown"),
        Err(payload) => match payload.downcast::<ASLLimitException>() {
            Ok(limit) => limit.limit(),
            Err(other) => std::panic::resume_unwind(other),
        },
    }
}

fn add(block: &BlockRef, op: Op, r#type: BytecodeType, result: i32, operands: Vec<BytecodeOperand>) {
    let mut ip = BytecodeInstruction::new();
    ip.op = op;
    ip.r#type = r#type;
    ip.result = result;
    ip.operands = operands;
    block.borrow_mut().instructions.push(ip);
}

fn ret(block: &BlockRef, r#type: BytecodeType, operand: BytecodeOperand) {
    add(block, Op::Ret, r#type, BytecodeInstruction::NO_RESULT, vec![operand]);
}

fn freeze(function: BytecodeFunction) -> FunctionRef {
    for block in function.blocks.iter() {
        block.borrow_mut().freeze();
    }

    FunctionRef::new(function)
}

// `ForgeCompiler.Compile(function, out reason)`, disposed when dropped
struct Lowered(ForgeFunction);

impl std::ops::Deref for Lowered {
    type Target = ForgeFunction;
    fn deref(&self) -> &ForgeFunction {
        &self.0
    }
}

impl Drop for Lowered {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

fn compile(function: BytecodeFunction) -> Lowered {
    let mut reason = None;
    match ForgeCompiler::compile(&freeze(function), &mut reason) {
        Some(lowered) => Lowered(lowered),
        None => panic!("not lowered: {}", reason.unwrap_or_default()),
    }
}

// ---- ForgeBulkTests

#[test]
fn fill_preserves_values_across_chunk_boundaries_and_image_loading() {
    theory("ForgeBulkTests.FillPreservesValuesAcrossChunkBoundariesAndImageLoading", vec![
            ("byte", "(byte)255", "255", "i8"),
            ("bool", "true", "true", "i1"),
            ("int", "-1234567", "-1234567", "i32"),
            ("long", "(long)-9876543210", "-9876543210", "i64"),
            ("float", "(float)-1.25", "-1.25", "f32"),
            ("double", "-1.25", "-1.25", "f64"),
        ], move |&(r#type, value, expected, shape)| {
            let source = format!(
                "module Bulk;
public function run(): string
{{
    const a = new {type}[8193];
    const same = a.fill({value});
    const empty = new {type}[0];
    empty.fill({value});
    return $\"{{a == same}} {{a[0]}} {{a[4095]}} {{a[4096]}} {{a[8192]}} {{empty.length}}\";
}}
return run();",
                type = r#type,
                value = value
            );
            for image in [false, true] {
                let script = create(&source, listed("bulk.asl"), image);
                assert_eq!(ran(&script), format!("true {expected} {expected} {expected} {expected} 0"), "{type} image={image}", type = r#type);
                assert!(listing(&script).contains(&format!("fill {shape}")), "{} image={image}: no fill {shape}", r#type);
            }
    });
}

#[test]
fn null_still_throws_and_reference_and_struct_fills_keep_language_semantics() {
    fact("ForgeBulkTests.NullStillThrowsAndReferenceAndStructFillsKeepLanguageSemantics", || {
        let script = forged(
            r#"struct Pair { public n: int; }
function fillNull(a: int[]): int[] { return a.fill(7); }
let caught = false;
try { fillNull(null); } catch (NullReferenceException e) { caught = true; }
const p = new Pair(); p.n = 3;
const a = new Pair[2]; a.fill(p); a[0].n = 9;
const words = new string[2]; words.fill("ok");
return $"{caught} {p.n} {a[0].n} {a[1].n} {words[1]}";"#,
            named("bulk-values.asl"),
        );
        assert_eq!(ran(&script), "true 3 9 3 ok");
    });
}

#[test]
fn a_user_function_with_the_same_name_retains_its_body() {
    fact("ForgeBulkTests.AUserFunctionWithTheSameNameRetainsItsBody", || {
        const ARRAYS: &str = r#"module System
{
    public static class Arrays
    {
        public static function fill(array: int[], value: int): int[]
        {
            if (value < 0) { array[0] = -5; }
            else { array[0] = value + 1; }
            return array;
        }
    }
}"#;
        let mut options = named("custom-fill.asl");
        options.standard_library = false;
        options.sources = vec![Rc::new(SourceFile::new("custom-arrays.asl".to_string(), ARRAYS.to_string()))];
        let script = forged(
            r#"module Example;
const a = new int[2];
System.Arrays.fill(a, 7);
return a[0] + a[1];"#,
            options,
        );
        assert_eq!(ran(&script), "8");
    });
}

#[test]
fn bulk_fill_observes_cancellation_and_the_script_can_run_again() {
    fact("ForgeBulkTests.BulkFillObservesCancellationAndTheScriptCanRunAgain", || {
        let script = forged(
            r#"const a = new int[16384];
public function fill(): int { a.fill(7); return a[16383]; }
return 0;"#,
            named("bulk-cancel.asl"),
        );
        ran(&script);
        script.cancel();
        assert_eq!(stopped_by(called(&script, "fill", &[])), Some(ASLLimit::Cancelled));
        assert_eq!(call(&script, "fill", &[]), "7");
    });
}

// ---- ForgeBulkCopyTests

#[test]
fn primitive_copies_keep_their_type_values_and_independent_storage_across_chunks_and_images() {
    theory("ForgeBulkCopyTests.PrimitiveCopiesKeepTheirTypeValuesAndIndependentStorageAcrossChunksAndImages", vec![
            ("byte", "(byte)255", "255", "i8"),
            ("bool", "true", "true", "i1"),
            ("char", "'😀'", "😀", "i32"),
            ("int", "-1234567", "-1234567", "i32"),
            ("long", "(long)-9876543210", "-9876543210", "i64"),
            ("float", "(float)-1.25", "-1.25", "f32"),
            ("double", "-1.25", "-1.25", "f64"),
        ], move |&(r#type, value, expected, shape)| {
            let source = format!(
                "module Bulk;
public function run(): string
{{
    const a = new {type}[8193];
    a.fill({value});
    const sliced = a.slice(1);
    const joined = sliced.concat(sliced);
    const typeKept = a.getType() == sliced.getType() && sliced.getType() == joined.getType();
    const separate = a != sliced && sliced != joined;
    return $\"{{typeKept}} {{separate}} {{sliced.length}} {{joined.length}} {{sliced[0]}} {{sliced[4095]}} {{sliced[4096]}} {{sliced[8191]}} {{joined[8192]}} {{joined[16383]}}\";
}}
return run();",
                type = r#type,
                value = value
            );
            for image in [false, true] {
                let mut options = listed("bulk-copy.asl");
                options.keep_bytecode = false;
                let script = create(&source, options, image);
                let e = expected;
                assert_eq!(ran(&script), format!("true true 8192 16384 {e} {e} {e} {e} {e} {e}"), "{} image={image}", r#type);
                let listing = listing(&script);
                assert!(listing.contains(&format!("slice {shape}")), "{} image={image}: no slice {shape}", r#type);
                assert!(listing.contains(&format!("concat {shape}")), "{} image={image}: no concat {shape}", r#type);
            }
    });
}

#[test]
fn slice_clamps_endpoints_and_copies_the_requested_range() {
    fact("ForgeBulkCopyTests.SliceClampsEndpointsAndCopiesTheRequestedRange", || {
        let script = forged(
            r#"const a = [10, 20, 30, 40];
const copied = a.slice();
copied[0] = 99;
const empty = new int[0];
return $"{a[0]} {copied[0]}|{a.slice(1, 3).join()}|{a.slice(-3, -1).join()}|{a.slice(int.minValue, int.maxValue).join()}|{a.slice(3, 1).length} {a.slice(8).length} {a.slice(0, -8).length} {empty.slice().length}|{empty.concat(a).join()}|{a.concat(empty).join()}|{empty.concat(empty).length}";"#,
            named("bulk-copy-ranges.asl"),
        );
        assert_eq!(ran(&script), "10 99|20,30|20,30|10,20,30,40|0 0 0 0|10,20,30,40|10,20,30,40|0");
    });
}

#[test]
fn concat_preserves_order_and_self_aliasing_without_sharing_the_result() {
    fact("ForgeBulkCopyTests.ConcatPreservesOrderAndSelfAliasingWithoutSharingTheResult", || {
        let script = forged(
            r#"const a = new int[5001];
for (let i = 0; i < a.length; i++) { a[i] = i * 3 - 7; }
const b = a.concat(a);
b[0] = 100;
return $"{a[0]} {b[0]} {b[4095]} {b[4096]} {b[5000]} {b[5001]} {b[9096]} {b[9097]} {b[10001]}";"#,
            named("bulk-concat-order.asl"),
        );
        assert_eq!(ran(&script), "-7 100 12278 12281 14993 -7 12278 12281 14993");
    });
}

#[test]
fn floating_copies_keep_nan_infinity_and_negative_zero() {
    theory("ForgeBulkCopyTests.FloatingCopiesKeepNaNInfinityAndNegativeZero", vec!["float", "double"], move |&r#type| {
            let script = forged(
                &format!(
                    "const a = new {t}[4];
a[0] = ({t})(0.0 / 0.0);
a[1] = ({t})(1.0 / 0.0);
a[2] = ({t})(-1.0 / 0.0);
a[3] = ({t})-0.0;
const b = a.slice().concat(a);
return $\"{{double.isNaN(b[0])}} {{b[1]}} {{b[2]}} {{1.0 / b[3]}} {{double.isNaN(b[4])}} {{1.0 / b[7]}}\";",
                    t = r#type
                ),
                named("bulk-copy-float.asl"),
            );
            assert_eq!(ran(&script), "true Infinity -Infinity -Infinity true -Infinity", "{}", r#type);
    });
}

#[test]
fn enum_metadata_and_reference_and_struct_copy_semantics_remain_intact() {
    fact("ForgeBulkCopyTests.EnumMetadataAndReferenceAndStructCopySemanticsRemainIntact", || {
        let script = forged(
            r#"enum Mark { First = 5, Second = 7 }
struct Pair { public n: int; }
class Item { public n = 3; }
const marks = [Mark.First, Mark.Second];
const marked = marks.slice().concat(marks);
const p = new Pair(); p.n = 4;
const pairs = [p];
const copy = pairs.slice().concat(pairs);
copy[0].n = 8;
copy[1].n = 9;
const item = new Item();
const items = [item];
const refs = items.slice().concat(items);
refs[0].n = 12;
return $"{marked.getType() == marks.getType()} {marked[0]} {marked[3]} {p.n} {pairs[0].n} {copy[0].n} {copy[1].n} {item.n} {refs[1].n}";"#,
            named("bulk-copy-values.asl"),
        );
        assert_eq!(ran(&script), "true First Second 4 4 8 9 12 12");
    });
}

#[test]
fn null_inputs_still_throw_inside_the_call_and_evaluate_arguments_once_in_order() {
    fact("ForgeBulkCopyTests.NullInputsStillThrowInsideTheCallAndEvaluateArgumentsOnceInOrder", || {
        let script = forged(
            r#"let order = "";
function source(): int[] { order += "a"; return null; }
function bound(n: int): int { order += n; return n; }
function more(): int[] { order += "b"; return [1]; }
function slice(): int[] { return source().slice(bound(1), bound(2)); }
function concat(): int[] { return source().concat(more()); }
function rightNull(): int[] { const a = [1]; return a.concat(null); }
let caught = 0;
try { slice(); } catch (NullReferenceException e) { caught++; }
try { concat(); } catch (NullReferenceException e) { caught++; }
try { rightNull(); } catch (NullReferenceException e) { caught++; }
return $"{caught} {order}";"#,
            named("bulk-copy-null.asl"),
        );
        assert_eq!(ran(&script), "3 a12ab");
    });
}

#[test]
fn slice_converts_its_any_end_parameter_and_keeps_the_original_error_order() {
    fact("ForgeBulkCopyTests.SliceConvertsItsAnyEndParameterAndKeepsTheOriginalErrorOrder", || {
        let script = forged(
            r#"function copy(a: int[], end: any): string { return a.slice(0, end).join(); }
const a = [10, 20, 30, 40];
let errors = "";
try { copy(null, "bad"); } catch (NullReferenceException e) { errors += "n"; }
try { copy(a, "2"); } catch (InvalidCastException e) { errors += "s"; }
try { copy(a, true); } catch (InvalidCastException e) { errors += "b"; }
try { copy(a, 2147483648L); } catch (InvalidCastException e) { errors += "l"; }
return $"{copy(a, null)}|{copy(a, 2.9)}|{copy(a, 3L)}|{errors}";"#,
            named("bulk-slice-end.asl"),
        );
        assert_eq!(ran(&script), "|10,20|10,20,30|nsbl");
    });
}

#[test]
fn allocating_the_result_keeps_temporary_sources_alive_across_collection() {
    fact("ForgeBulkCopyTests.AllocatingTheResultKeepsTemporarySourcesAliveAcrossCollection", || {
        let script = forged(
            r#"public function run(): int
{
    const result = new int[8193].fill(7).slice(1).concat(new int[8193].fill(3));
    return result.length + result[0] + result[8191] + result[8192] + result[16384];
}
return run();"#,
            named("bulk-copy-gc.asl"),
        );
        let _forced = Forced::at(128);
        assert_eq!(ran(&script), "16405");
        assert_eq!(ran(&script), "16405");
    });
}

#[test]
fn bulk_copies_observe_cancellation_and_can_run_again() {
    theory("ForgeBulkCopyTests.BulkCopiesObserveCancellationAndCanRunAgain", vec!["a.slice()", "a.concat(a)"], move |&expression| {
            let script = forged(
                &format!(
                    "const a = new int[16384].fill(7);
public function copy(): int {{ const b = {expression}; return b[b.length - 1]; }}
return 0;"
                ),
                named("bulk-copy-cancel.asl"),
            );
            ran(&script);
            script.cancel();
            assert_eq!(stopped_by(called(&script, "copy", &[])), Some(ASLLimit::Cancelled), "{expression}");
            assert_eq!(call(&script, "copy", &[]), "7", "{expression}");
    });
}

#[test]
fn user_functions_with_the_same_names_are_not_replaced() {
    fact("ForgeBulkCopyTests.UserFunctionsWithTheSameNamesAreNotReplaced", || {
        const ARRAYS: &str = r#"module System
{
    public static class Arrays
    {
        public static function slice(array: int[], start: int, end: int): int[] { return [start, end]; }
        public static function concat(array: int[], more: int[]): int[] { return [array[0] + more[0]]; }
    }
}"#;
        let mut options = named("custom-copy.asl");
        options.standard_library = false;
        options.sources = vec![Rc::new(SourceFile::new("custom-arrays.asl".to_string(), ARRAYS.to_string()))];
        let script = forged(
            r#"const a = System.Arrays.slice([10], 3, 7);
const b = System.Arrays.concat(a, [20]);
return a[1] + b[0];"#,
            options,
        );
        assert_eq!(ran(&script), "30");
    });
}

// ---- ForgeArrayFieldTests

fn read_field(structure: bool, real: bool) -> BytecodeFunction {
    let types = TypeSystem::new();
    let owner = TypeSymbol::new("Item", if structure { AggregateKind::Struct } else { AggregateKind::Class });
    let field = FieldSymbol::new("value", if real { types.double() } else { types.int() });
    field.set_container(Some(Symbol::Type(owner.clone())));
    owner.members_mut().push(Symbol::Field(field.clone()));
    let r#type = if real { BytecodeType::Double } else { BytecodeType::Int };
    let mut function = BytecodeFunction::new(None, "arrayField");
    function.return_type = r#type.clone();
    function.parameter_types.extend([BytecodeType::Pointer, BytecodeType::Int]);
    let entry = function.add_block("entry");
    let element = function.next_register();
    let result = function.next_register();
    let kind = if structure { BytecodeTypeKind::Struct } else { BytecodeTypeKind::Ptr };
    add(&entry, Op::ArrayLoad, BytecodeType::new(kind, Some(owner)), element, vec![BytecodeOperand::parameter(0), BytecodeOperand::parameter(1)]);
    add(&entry, Op::FieldLoad, r#type.clone(), result, vec![BytecodeOperand::register(element)]);
    entry.borrow_mut().instructions[1].symbol = Some(Symbol::Field(field));
    ret(&entry, r#type, BytecodeOperand::register(result));
    function
}

// The C#'s Compile: a module of its own keeping listings, let go of with the function
struct Listed(ForgeFunction, Rc<ForgeModule>);

impl Drop for Listed {
    fn drop(&mut self) {
        self.0.dispose();
        self.1.dispose();
    }
}

fn compile_listed(function: BytecodeFunction) -> Listed {
    let module = ForgeModule::new(None);
    module.set_keep_listings(true);
    let mut reason = None;
    match module.compile(&freeze(function), &mut reason) {
        Some(lowered) => Listed(lowered, module),
        None => {
            module.dispose();
            panic!("not lowered: {}", reason.unwrap_or_default());
        }
    }
}

#[test]
fn single_use_array_element_and_numeric_field_use_one_handler() {
    theory("ForgeArrayFieldTests.SingleUseArrayElementAndNumericFieldUseOneHandler", vec![(false, false), (false, true), (true, false), (true, true)], move |&(structure, real)| {
            let forge = compile_listed(read_field(structure, real));
            assert_eq!(forge.0.instruction_count(), 2, "struct={structure} real={real}:\n{}", forge.0.listing()); // array + field, then return
            assert!(forge.0.listing().contains("array field"), "struct={structure} real={real}:\n{}", forge.0.listing());
    });
}

#[test]
fn another_use_of_the_element_keeps_its_original_load() {
    fact("ForgeArrayFieldTests.AnotherUseOfTheElementKeepsItsOriginalLoad", || {
        let mut function = read_field(false, false);
        let entry = function.blocks[0].clone();
        let (operand, symbol) = {
            let block = entry.borrow();
            (block.instructions[1].operands[0].clone(), block.instructions[1].symbol.clone())
        };
        let result = function.next_register();
        let mut second = BytecodeInstruction::new();
        second.op = Op::FieldLoad;
        second.r#type = BytecodeType::Int;
        second.result = result;
        second.symbol = symbol;
        second.operands.push(operand);
        entry.borrow_mut().instructions.insert(2, second);
        let forge = compile_listed(function);
        assert_eq!(forge.0.instruction_count(), 4, "{}", forge.0.listing());
        assert!(!forge.0.listing().contains("array field"), "{}", forge.0.listing());
    });
}

#[test]
fn different_exception_edges_cannot_be_combined() {
    fact("ForgeArrayFieldTests.DifferentExceptionEdgesCannotBeCombined", || {
        let mut function = read_field(false, false);
        let caught = function.add_block("caught");
        ret(&caught, BytecodeType::Int, BytecodeOperand::immediate(-1));
        function.blocks[0].borrow_mut().instructions[0].unwind = Some(caught);
        let forge = compile_listed(function);
        assert!(!forge.0.listing().contains("array field"), "{}", forge.0.listing());
    });
}

#[test]
fn class_and_struct_array_fields_retain_their_widths_in_source_and_images() {
    theory("ForgeArrayFieldTests.ClassAndStructArrayFieldsRetainTheirWidthsInSourceAndImages", vec![
            ("byte", "(byte)255", "255"),
            ("int", "-2147483647", "-2147483647"),
            ("long", "-9876543210L", "-9876543210"),
            ("float", "(float)-1.25", "-1.25"),
            ("double", "-1.25", "-1.25"),
        ], move |&(r#type, value, expected)| {
            let source = format!(
                "class Base {{ public padding: long = 17; public value: {t}; }}
class Item extends Base {{ public extra: int = 29; }}
struct Pair {{ public padding: long = 31; public value: {t}; }}
function objectValue(items: Item[], i: int): {t} {{ return items[i].value; }}
function structValue(items: Pair[], i: int): {t} {{ return items[i].value; }}
const item = new Item();
item.value = {value};
const pair = new Pair();
pair.value = {value};
const objects = [item];
const pairs = [pair];
const copy = pairs[0];
copy.value = ({t})9;
return $\"{{objectValue(objects, 0)}} {{structValue(pairs, 0)}} {{copy.value}} {{objects[0].padding}} {{objects[0].extra}} {{pairs[0].padding}}\";",
                t = r#type
            );
            for image in [false, true] {
                let script = create(&source, listed("array-fields.asl"), image);
                let copied = if matches!(r#type, "float" | "double") { "9.0" } else { "9" };
                assert_eq!(ran(&script), format!("{expected} {expected} {copied} 17 29 31"), "{} image={image}", r#type);
                assert!(listing(&script).contains("array field"), "{} image={image}", r#type);
            }
    });
}

#[test]
fn null_range_and_element_faults_preserve_order_and_messages() {
    theory("ForgeArrayFieldTests.NullRangeAndElementFaultsPreserveOrderAndMessages", vec![false, true], move |&image| {
        const SOURCE: &str = r#"class Item { public value: double; }
let evaluations = 0;
function index(value: int): int { evaluations++; return value; }
function read(items: Item[], i: int): double { return items[index(i)].value; }
const empty = new Item[1];
let errors = "";
try { read(null, -1); } catch (NullReferenceException e) { errors += e.message() + "|"; }
try { read(empty, -1); } catch (OutOfRangeException e) { errors += e.message() + "|"; }
try { read(empty, 1); } catch (OutOfRangeException e) { errors += e.message() + "|"; }
try { read(empty, 0); } catch (NullReferenceException e) { errors += e.message() + "|"; }
return errors + evaluations;"#;
            let script = create(SOURCE, listed("array-field-faults.asl"), image);
            assert_eq!(
                ran(&script),
                "the array was null|index -1 is outside an array of 1|index 1 is outside an array of 1|'value' was read through a null|4",
                "image={image}"
            );
            assert!(listing(&script).contains("array field"), "image={image}");
    });
}

#[test]
fn floating_fields_keep_nan_infinity_and_negative_zero() {
    theory("ForgeArrayFieldTests.FloatingFieldsKeepNaNInfinityAndNegativeZero", vec!["float", "double"], move |&r#type| {
            let script = forged(
                &format!(
                    "struct Item {{ public value: {t}; }}
function read(items: Item[], i: int): {t} {{ return items[i].value; }}
const items = new Item[4];
items[0].value = ({t})(0.0 / 0.0);
items[1].value = ({t})(1.0 / 0.0);
items[2].value = ({t})(-1.0 / 0.0);
items[3].value = ({t})-0.0;
return $\"{{double.isNaN(read(items, 0))}} {{read(items, 1)}} {{read(items, 2)}} {{1.0 / read(items, 3)}}\";",
                    t = r#type
                ),
                ASLOptions::new(),
            );
            assert_eq!(ran(&script), "true Infinity -Infinity -Infinity", "{}", r#type);
    });
}

#[test]
fn arrays_and_their_interior_elements_survive_collections_before_field_reads() {
    theory("ForgeArrayFieldTests.ArraysAndTheirInteriorElementsSurviveCollectionsBeforeFieldReads", vec![false, true], move |&image| {
        const SOURCE: &str = r#"struct Leaf { public value: int; public text: string; }
struct Branch { public leaf: Leaf; public value: double; }
function index(): int
{
    for (let i = 0; i < 40; i++) { const temporary = new int[100]; temporary[0] = i; }
    return 1;
}
function run(): string
{
    const items = new Branch[2];
    items[1].value = -1.25;
    items[1].leaf.value = 37;
    items[1].leaf.text = "alive";
    const number = items[index()].value;
    const leaf = items[index()].leaf;
    return $"{number} {leaf.value} {leaf.text}";
}
return run();"#;
            let script = create(SOURCE, ASLOptions::new(), image);
            let _forced = Forced::at(128);
            assert_eq!(ran(&script), "-1.25 37 alive", "image={image}");
    });
}

// ---- ForgeBitwiseTests

fn chain(first: Op, second: Op, input: BytecodeType, output: BytecodeType, left: bool) -> BytecodeFunction {
    let mut function = BytecodeFunction::new(None, "bitwisePair");
    function.return_type = output.clone();
    function.parameter_types.extend([input.clone(), input.clone(), output.clone()]);
    let block = function.add_block("entry");
    let temporary = function.next_register();
    let result = function.next_register();
    let mut before = vec![BytecodeOperand::parameter(0)];
    if !matches!(first, Op::Neg | Op::Not) {
        before.push(BytecodeOperand::parameter(1));
    }

    add(&block, first, input, temporary, before);
    let value = BytecodeOperand::register(temporary);
    let other = BytecodeOperand::parameter(2);
    add(&block, second, output.clone(), result, if left { vec![value, other] } else { vec![other, value] });
    ret(&block, output, BytecodeOperand::register(result));
    function
}

fn fit(value: i64, wide: bool) -> i64 {
    if wide {
        value
    } else {
        value as i32 as i64
    }
}

fn evaluate(op: Op, a: i64, b: i64, wide: bool) -> i64 {
    if !wide {
        let (x, y) = (a as i32, b as i32);
        return match op {
            Op::Or => x | y,
            Op::And => x & y,
            Op::Xor => x ^ y,
            Op::Shl => x.wrapping_shl(y as u32),
            Op::Shr => x.wrapping_shr(y as u32),
            Op::Ushr => (x as u32).wrapping_shr(y as u32) as i32,
            Op::Neg => x.wrapping_neg(),
            Op::Not => !x,
            _ => panic!("not a bitwise op"),
        } as i64;
    }

    match op {
        Op::Or => a | b,
        Op::And => a & b,
        Op::Xor => a ^ b,
        Op::Shl => a.wrapping_shl(b as i32 as u32),
        Op::Shr => a.wrapping_shr(b as i32 as u32),
        Op::Ushr => (a as u64).wrapping_shr(b as i32 as u32) as i64,
        Op::Neg => a.wrapping_neg(),
        Op::Not => !a,
        _ => panic!("not a bitwise op"),
    }
}

// A small deterministic generator for the random cases (the C#'s seeded Random, by other numbers)
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as i64
    }
}

#[test]
fn selected_pairs_use_one_handler_and_match_integer_semantics() {
    let pairs = [
        (Op::Or, Op::Or),
        (Op::Or, Op::Shl),
        (Op::Or, Op::Shr),
        (Op::Or, Op::Ushr),
        (Op::Shr, Op::Xor),
        (Op::Ushr, Op::Xor),
        (Op::Neg, Op::And),
        (Op::Not, Op::And),
    ];
    let mut chains = Vec::new();
    for (first, second) in pairs {
        for wide in [false, true] {
            for left in [false, true] {
                chains.push((first, second, wide, left));
            }
        }
    }

    theory("ForgeBitwiseTests.SelectedPairsUseOneHandlerAndMatchIntegerSemantics", chains, |&(first, second, wide, left)| {
                {
                    let r#type = if wide { BytecodeType::Long } else { BytecodeType::Int };
                    let forge = compile(chain(first, second, r#type.clone(), r#type, left));
                    let what = format!("{first:?}->{second:?} wide={wide} left={left}");
                    assert_eq!(forge.instruction_count(), 2, "{what}:\n{}", forge.listing()); // one fused pair followed by the return
                    let check = |a: i64, b: i64, c: i64| {
                        let intermediate = evaluate(first, a, b, wide);
                        let expected = if left { evaluate(second, intermediate, c, wide) } else { evaluate(second, c, intermediate, wide) };
                        assert_eq!(forge.run(&[a, b, c]), expected, "{what}: ({a}, {b}, {c})");
                    };
                    let boundaries: Vec<i64> = if wide {
                        vec![i64::MIN, i64::MIN + 1, i32::MIN as i64, -65, -33, -1, 0, 1, 31, 32, 63, 64, i32::MAX as i64, i64::MAX]
                    } else {
                        vec![i32::MIN as i64, i32::MIN as i64 + 1, -65, -33, -1, 0, 1, 31, 32, 63, 64, i32::MAX as i64]
                    };
                    let shifts = [-65i64, -33, -1, 0, 31, 32, 63, 64];
                    for &value in boundaries.iter() {
                        for &shift in shifts.iter() {
                            check(value, shift, shift);
                            check(shift, 0, value); // first result is also tested as the second shift's count
                            check(value, value, !value);
                        }
                    }

                    let mut random = Numbers(0x5A17);
                    for _ in 0..256 {
                        check(fit(random.next(), wide), fit(random.next(), wide), fit(random.next(), wide));
                    }
                }
    });
}

#[test]
fn a_result_read_twice_is_not_fused() {
    theory("ForgeBitwiseTests.AResultReadTwiceIsNotFused", vec![false, true], move |&wide| {
            let r#type = if wide { BytecodeType::Long } else { BytecodeType::Int };
            let function = chain(Op::Or, Op::Or, r#type.clone(), r#type, true);
            {
                let mut block = function.blocks[0].borrow_mut();
                let first = block.instructions[1].operands[0].clone();
                block.instructions[1].operands[1] = first;
            }
            let forge = compile(function);
            assert_eq!(forge.instruction_count(), 3, "wide={wide}:\n{}", forge.listing());
            assert_eq!(forge.run(&[-37, 18, 0]), fit(-37 | 18, wide));
    });
}

#[test]
fn different_intermediate_widths_are_not_fused() {
    theory("ForgeBitwiseTests.DifferentIntermediateWidthsAreNotFused", vec![false, true], move |&left| {
            let forge = compile(chain(Op::Neg, Op::And, BytecodeType::Int, BytecodeType::Long, left));
            assert_eq!(forge.instruction_count(), 3, "left={left}:\n{}", forge.listing());
            // Negating int.MinValue wraps before the value is used by the long operation.
            assert_eq!(forge.run(&[i32::MIN as i64, 0, -1]), i32::MIN as i64);
    });
}

#[test]
fn source_and_images_preserve_mask_and_shift_results() {
    theory("ForgeBitwiseTests.SourceAndImagesPreserveMaskAndShiftResults", vec![false, true], move |&image| {
        const SOURCE: &str = r#"function narrow(a: int, b: int, count: int): int
{
    const shifted = (a | b) >>> count;
    const mask = (-a) & b;
    return shifted ^ mask;
}
function wide(a: long, b: long, count: int): long
{
    const shifted = (a | b) >> count;
    const mask = (~a) & b;
    return shifted ^ mask;
}"#;
            let script = create(SOURCE, ASLOptions::new(), image);
            for shift in [-65i32, -33, -1, 0, 31, 32, 63, 64] {
                let (a, b) = (i32::MIN, 0x12345678i32);
                let expected = (((a | b) as u32).wrapping_shr(shift as u32) as i32) ^ (a.wrapping_neg() & b);
                assert_eq!(call(&script, "narrow", &[int(a), int(b), int(shift)]), expected.to_string(), "narrow {shift}");
                let (x, y) = (i64::MIN, 0x123456789ABCDEFi64);
                let expected = (x | y).wrapping_shr(shift as u32) ^ (!x & y);
                assert_eq!(call(&script, "wide", &[long(x), long(y), int(shift)]), expected.to_string(), "wide {shift}");
            }
    });
}

// ---- ForgeDynamicCacheTests

const DYNAMIC_CASES: [(&str, &str, &str); 6] = [
    (
        "polymorphic_fields_and_computed_names",
        "900 9 changed 7 true",
        r#"class Left { public value = 3; }
class Right { public padding = "pad"; public value = 6; }
function read(target: any): any { return target.value; }
function write(target: any, value: any) { target.value = value; }
function key(target: any, name: string): any { return target[name]; }
const left: any = new Left();
const right: any = new Right();
let sum = 0;
for (let i = 0; i < 100; i++) { sum += read(left); sum += read(right); }
write(left, 9);
const thing: any = { a: 7, b: "before" };
key(thing, "b");
thing.b = "changed";
const missing = key(thing, "extra") == null;
thing.extra = 7;
return sum + " " + read(left) + " " + key(thing, "b") + " " + key(thing, "extra") + " " + missing;"#,
    ),
    (
        "own_callable_mutation_shadows_a_cached_method",
        "base first second 8",
        r#"class Base { public function run(): string { return "base"; } }
function call(target: any): any { return target.run(); }
const target: any = new Base();
let answer = call(target);
for (let i = 0; i < 20; i++) { call(target); }
target.run = () => "first";
answer += " " + call(target);
target.run = () => "second";
answer += " " + call(target);
function invoke(f: any): any { return f(2); }
const two: any = (x: int) => x * 2;
const four: any = (x: int) => x * 4;
for (let i = 0; i < 20; i++) { invoke(two); }
return answer + " " + invoke(four);"#,
    ),
    (
        "overloads_defaults_rest_and_arity",
        "6 hi! 7 12 23",
        r#"class Choose
{
    public function run(n = 7): int { return n; }
    public function run(s: string): string { return s + "!"; }
    public function apply(f: (x: int) => int): int { return f(2); }
    public function apply(f: (x: int, y: int) => int): int { return f(2, 3); }
}
function run(target: any, value: any): any { return target.run(value); }
function apply(target: any, f: any): any { return target.apply(f); }
function spread(f: any, args: any[]): any { return f(...args); }
function sum(start = 7, ...values: int[]): int
{ foreach (const value in values) { start += value; } return start; }
const target: any = new Choose();
for (let i = 0; i < 20; i++) { run(target, i); }
const a = run(target, 6);
const b = run(target, "hi");
const f: any = sum;
const c = spread(f, []);
const d = spread(f, [3, 4, 5]);
const one: (x: int) => int = x => x * 10;
const two: (x: int, y: int) => int = (x, y) => x * 10 + y;
for (let i = 0; i < 20; i++) { apply(target, one); }
return a + " " + b + " " + c + " " + d + " " + apply(target, two);"#,
    ),
    (
        "boxed_long_overloads_follow_int_range",
        "int any any int int",
        r#"class Choose
{
    public function run(value: int): string { return "int"; }
    public function run(value: any): string { return "any"; }
}
function call(target: any, value: long): any { return target.run(value); }
const target: any = new Choose();
for (let i = 0; i < 20; i++) { call(target, 7L); }
return call(target, 7L) + " " + call(target, 2147483648L) + " "
    + call(target, -2147483649L) + " " + call(target, 2147483647L) + " " + call(target, -2147483648L);"#,
    ),
    (
        "reference_array_overloads_follow_mutated_elements",
        "strings nodes strings",
        r#"class Node { }
class Choose
{
    public function run(values: string[]): string { return "strings"; }
    public function run(values: Node[]): string { return "nodes"; }
}
function call(target: any, values: any): any { return target.run(values); }
const target: any = new Choose();
const values: any[] = ["a"];
let answer = call(target, values);
for (let i = 0; i < 20; i++) { call(target, values); }
values[0] = new Node();
answer += " " + call(target, values);
values[0] = "b";
return answer + " " + call(target, values);"#,
    ),
    (
        "properties_overrides_and_null_faults",
        "109 204 1",
        r#"import { NullReferenceException } from System;
class Base
{
    public stored = 0;
    public value: int { public get { return self.stored; } public set { self.stored = value; } }
    public virtual function run(n = 4): int { return self.stored + n; }
}
class Derived extends Base { public override function run(n = 4): int { return self.stored + n + 100; } }
function set(target: any, n: int) { target.value = n; }
function get(target: any): any { return target.value; }
function call(target: any): any { return target.run(); }
const a: any = new Base();
const b: any = new Derived();
for (let i = 0; i < 100; i++) { set(a, i); set(b, i + 1); get(a); get(b); call(a); call(b); }
set(a, 105);
let caught = 0;
try { get(null); } catch (NullReferenceException e) { caught++; }
return call(a) + " " + call(b) + " " + caught;"#,
    ),
];

#[test]
fn warm_sites_keep_dynamic_semantics() {
    theory("ForgeDynamicCacheTests.WarmSitesKeepDynamicSemantics", DYNAMIC_CASES.to_vec(), move |&(name, expected, source)| {
            let script = forged(source, named(&format!("{name}.asl")));
            assert_eq!(ran(&script), expected, "{name}");
            let _forced = Forced::at(256);
            assert_eq!(ran(&script), expected, "{name} (collecting)");
    });
}

#[test]
fn disposed_scripts_and_reused_type_numbers_do_not_reuse_resolutions() {
    fact("ForgeDynamicCacheTests.DisposedScriptsAndReusedTypeNumbersDoNotReuseResolutions", || {
        let retained = forged(
            r#"class Item { public value = 5; public function run(): int { return 8; } }
function read(target: any): any { return target.value + target.run(); }
function run(): int { const item: any = new Item(); return read(item); }"#,
            ASLOptions::new(),
        );
        for i in 0..16 {
            assert_eq!(call(&retained, "run", &[]), "13");
            let fresh = forged(
                &format!(
                    "class Item
{{
    public padding = \"pad\";
    public value = {i};
    public function run(): int {{ return {two}; }}
}}
function read(target: any): any {{ return target.value + target.run(); }}
const item: any = new Item();
let sum = 0;
for (let n = 0; n < 20; n++) {{ sum += read(item); }}
return sum;",
                    two = i + 2
                ),
                ASLOptions::new(),
            );
            assert_eq!(ran(&fresh), ((2 * i + 2) * 20).to_string(), "{i}");
        }

        assert_eq!(call(&retained, "run", &[]), "13");
    });
}

// ---- ForgeDynamicUnboxTests

#[test]
fn primitive_field_reads_do_not_allocate_per_iteration() {
    theory("ForgeDynamicUnboxTests.PrimitiveFieldReadsDoNotAllocatePerIteration", vec![false, true], move |&image| {
        const SOURCE: &str = r#"class First { public value = 3; }
class Second { public padding = 99; public value = 7; }
function work(n: int): long
{
    const values: any[] = [new First(), new Second()];
    let sum = 0L;
    for (let i = 0; i < n; i++)
    {
        const item = values[i % 2];
        const value: int = item.value;
        sum += value;
    }
    return sum;
}"#;
            let script = create(SOURCE, listed("dynamic-unbox-allocation.asl"), image);
            call(&script, "work", &[int(2)]); // warm the field cache and any lazy runtime setup
            let before = ForgeStats::allocations();
            assert_eq!(call(&script, "work", &[int(0)]), "0");
            let fixed = ForgeStats::allocations() - before;
            let before = ForgeStats::allocations();
            assert_eq!(call(&script, "work", &[int(10000)]), "50000");
            assert_eq!(ForgeStats::allocations() - before, fixed, "image={image}");
            assert!(listing(&script).contains("dynamic field unboxed"), "image={image}");
    });
}

#[test]
fn polymorphic_sites_preserve_properties_missing_fields_added_fields_and_faults() {
    theory("ForgeDynamicUnboxTests.PolymorphicSitesPreservePropertiesMissingFieldsAddedFieldsAndFaults", vec![false, true], move |&image| {
        const SOURCE: &str = r#"class First { public value = 3; }
class Second { public padding = 99; public value = 7L; }
class Fraction { public value = -1.75; }
class Large { public value = 2147483648L; }
class Flag { public value = true; }
class Counter
{
    public hits = 0;
    public value: int { public get { self.hits++; return 10 + self.hits; } }
}
class Broken
{
    public value: int { public get { throw new InvalidOperationException("getter"); } }
}
function read(target: any): int { return target.value; }
function length(target: any): int { return target.length; }
const first: any = new First();
const second: any = new Second();
const added: any = {};
added.value = 23;
const counter = new Counter();
const text = "a😀";
let sum = 0;
for (let i = 0; i < 20; i++) { sum += read(first) + read(second); }
first.value = 9;
let faults = "";
try { read(null); } catch (NullReferenceException e) { faults += "n"; }
try { read(new Large()); } catch (InvalidCastException e) { faults += "l"; }
try { read(new Flag()); } catch (InvalidCastException e) { faults += "b"; }
try { read(new Broken()); } catch (InvalidOperationException e) { faults += e.message(); }
return $"{sum} {read(first)} {read(second)} {read(new Fraction())} {read(added)} {read({})} {read(counter)} {read(counter)} {counter.hits} {length([1, 2, 3])} {length(text)} {faults}";"#;
            let script = create(SOURCE, listed("dynamic-unbox-fallback.asl"), image);
            {
                let _forced = Forced::at(256);
                assert_eq!(ran(&script), "200 9 7 -1 23 0 11 12 2 3 2 nlbgetter", "image={image}");
            }
            assert!(listing(&script).contains("dynamic field unboxed"), "image={image}");
    });
}

#[test]
fn primitive_conversions_use_the_same_unboxing_rules() {
    theory("ForgeDynamicUnboxTests.PrimitiveConversionsUseTheSameUnboxingRules", vec![
            ("bool", "true", "bool", "true"),
            ("byte", "(byte)255", "int", "255"),
            ("char", "'😀'", "char", "😀"),
            ("long", "-9223372036854775807L", "long", "-9223372036854775807"),
            ("double", "-2147483649.75", "int", "2147483647"),
            ("double", "1.234567890123", "float", "1.2345679"),
            ("float", "(float)-1.25", "double", "-1.25"),
        ], move |&(field_type, value, result_type, expected)| {
            let source = format!(
                "class Item {{ public value: {field_type} = {value}; }}
function read(target: any): {result_type} {{ return target.value; }}
return $\"{{read(new Item())}}\";"
            );
            for image in [false, true] {
                let script = create(&source, named("dynamic-unbox-widths.asl"), image);
                assert_eq!(ran(&script), expected, "{field_type} as {result_type} image={image}");
            }
    });
}

#[test]
fn floating_edge_cases_and_enums_keep_their_existing_semantics() {
    fact("ForgeDynamicUnboxTests.FloatingEdgeCasesAndEnumsKeepTheirExistingSemantics", || {
        let script = forged(
            r#"enum Mark { Value = 37 }
class Item { public value: double; }
class Marked { public value = Mark.Value; }
function number(target: any): double { return target.value; }
function integer(target: any): int { return target.value; }
const item = new Item();
item.value = 0.0 / 0.0;
const nan = double.isNaN(number(item));
item.value = -0.0;
const zero = 1.0 / number(item);
item.value = 1.0 / 0.0;
return $"{nan} {zero} {number(item)} {integer(item)} {integer(new Marked())}";"#,
            ASLOptions::new(),
        );
        assert_eq!(ran(&script), "true -Infinity Infinity 0 37");
    });
}

// ---- ForgeFrameCompactionTests

#[test]
fn deleted_register_numbers_do_not_reserve_frame_words() {
    fact("ForgeFrameCompactionTests.DeletedRegisterNumbersDoNotReserveFrameWords", || {
        let mut function = BytecodeFunction::new(None, "holes");
        function.return_type = BytecodeType::Long;
        function.parameter_types.push(BytecodeType::Long);
        let block = function.add_block("entry");
        for _ in 0..1000 {
            function.next_register();
        }

        let result = function.next_register();
        add(&block, Op::Xor, BytecodeType::Long, result, vec![BytecodeOperand::parameter(0), BytecodeOperand::immediate(17)]);
        ret(&block, BytecodeType::Long, BytecodeOperand::register(result));
        let forge = compile(function);
        assert!(forge.frame_word_count() < 16, "deleted register IDs reserved {} words", forge.frame_word_count());
        assert_eq!(forge.run(&[37]), 37 ^ 17);
    });
}

fn with_gap(gap: i64) -> BytecodeFunction {
    let mut function = BytecodeFunction::new(None, "slotGap");
    function.return_type = BytecodeType::Long;
    function.parameter_types.push(BytecodeType::Long);
    let block = function.add_block("entry");
    let alloca = |function: &mut BytecodeFunction, r#type: BytecodeType, count: i64| {
        let result = function.next_register();
        add(&block, Op::Alloca, r#type, result, vec![]);
        block.borrow_mut().instructions.last_mut().unwrap().int_constant = count;
        result
    };
    let first = alloca(&mut function, BytecodeType::Long, 1);
    if gap > 0 {
        alloca(&mut function, BytecodeType::Long, gap);
    }

    alloca(&mut function, BytecodeType::Pointer, 1);
    alloca(&mut function, BytecodeType::Long, 1);
    let text_slot = 1 + gap as i32;
    let number_slot = 2 + gap as i32;
    add(&block, Op::Store, BytecodeType::Long, BytecodeInstruction::NO_RESULT, vec![BytecodeOperand::parameter(0), BytecodeOperand::register(first)]);
    add(&block, Op::ConstString, BytecodeType::Pointer, text_slot, vec![]);
    {
        let mut written = block.borrow_mut();
        let ip = written.instructions.last_mut().unwrap();
        ip.result_is_slot = true;
        ip.text_constant = "text".to_string();
    }
    add(&block, Op::Add, BytecodeType::Long, number_slot, vec![BytecodeOperand::slot(0, 8, false), BytecodeOperand::immediate(7)]);
    block.borrow_mut().instructions.last_mut().unwrap().result_is_slot = true;
    let length = function.next_register();
    let answer = function.next_register();
    add(&block, Op::StringLen, BytecodeType::Long, length, vec![BytecodeOperand::slot(text_slot, 8, false)]);
    add(&block, Op::Add, BytecodeType::Long, answer, vec![BytecodeOperand::slot(number_slot, 8, false), BytecodeOperand::register(length)]);
    ret(&block, BytecodeType::Long, BytecodeOperand::register(answer));
    function
}

#[test]
fn an_unused_numeric_slot_in_the_middle_does_not_shift_live_values_or_roots() {
    fact("ForgeFrameCompactionTests.AnUnusedNumericSlotInTheMiddleDoesNotShiftLiveValuesOrRoots", || {
        let dense = compile(with_gap(0));
        let sparse = compile(with_gap(1));
        let multiword = compile(with_gap(2));
        assert_eq!(dense.frame_word_count(), sparse.frame_word_count());
        assert_eq!(dense.frame_word_count() + 2, multiword.frame_word_count());
        for forge in [&dense, &sparse, &multiword] {
            assert_eq!(forge.run(&[35]), 46);
        }
    });
}

#[test]
fn reference_struct_and_ref_out_locals_remain_live_across_calls_collections_and_unwind() {
    theory("ForgeFrameCompactionTests.ReferenceStructAndRefOutLocalsRemainLiveAcrossCallsCollectionsAndUnwind", vec![false, true], move |&image| {
        const SOURCE: &str = r#"struct Leaf { public number: int; public text: string; }
function churn(): void
{
    for (let i = 0; i < 40; i++) { const values = new int[100]; values[0] = i; }
}
function change(ref number: int, out text: string, ref leaf: Leaf): void
{
    churn();
    number += 5;
    text = "out " + number;
    leaf.number += 7;
    leaf.text += "!";
}
function work(n: int): string
{
    const first = "kept " + n;
    const unused = n + 1;
    let number = n;
    let text = "before";
    let leaf = new Leaf();
    leaf.number = 3;
    leaf.text = first;
    change(ref number, out text, ref leaf);
    try
    {
        const missing: int[] = null;
        number += missing.length;
    }
    catch { number += 2; }
    churn();
    return $"{first}|{number}|{text}|{leaf.number}|{leaf.text}";
}"#;
            let script = create(SOURCE, ASLOptions::new(), image);
            let _forced = Forced::at(512);
            assert_eq!(call(&script, "work", &[int(4)]), "kept 4|11|out 9|10|kept 4!", "image={image}");
    });
}

// ---- ForgeEventLoopStorageTests

static DRAINED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn zeroed<T>() -> T {
    // SAFETY: the runtime's plain descriptors (numbers, pointers and optional function pointers) are valid all zero
    unsafe { std::mem::MaybeUninit::<T>::zeroed().assume_init() }
}

fn wake(owner: i32) {
    let mut callee: ForgeCallee = zeroed();
    callee.owner = owner;
    let mut frame = [0u64; ForgeStack::FIRST_PARAMETER as usize];
    frame[ForgeStack::CALLEE_WORD] = &mut callee as *mut ForgeCallee as u64;
    let mut instruction: ForgeInstruction = zeroed();
    let at = &mut instruction as *mut ForgeInstruction;
    let next = unsafe { ForgeEventLoop::wake(at, frame.as_mut_ptr()) };
    assert_eq!(next, unsafe { at.add(1) });
}

unsafe fn rewake_once(instruction: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
    if DRAINED.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == 1 {
        ForgeEventLoop::wake(instruction, frame);
    }

    std::ptr::null_mut()
}

#[test]
fn forgetting_and_checking_unregistered_owners_never_allocates_pages() {
    fact("ForgeEventLoopStorageTests.ForgettingAndCheckingUnregisteredOwnersNeverAllocatesPages", || {
        let _gate = ForgeGate::enter();
        let before = ForgeEventLoop::allocated_pages();
        for owner in 0..=ForgeLimits::MOST_OWNERS {
            ForgeEventLoop::forget(owner);
            assert!(!ForgeEventLoop::waiting(owner));
            ForgeEventLoop::drain(owner);
        }

        assert_eq!(ForgeEventLoop::allocated_pages(), before);
    });
}

#[test]
fn owner_wake_and_registration_are_independent_across_pages() {
    theory("ForgeEventLoopStorageTests.OwnerWakeAndRegistrationAreIndependentAcrossPages", vec![(0, 1), (255, 256), (65534, 65535)], move |&(first, second)| {
            let _gate = ForgeGate::enter();
            let mut drain: ForgeCallee = zeroed();
            let drain = &mut drain as *mut ForgeCallee;
            let before = ForgeEventLoop::allocated_pages();
            let checked = catch_unwind(AssertUnwindSafe(|| {
                ForgeEventLoop::forget(first);
                ForgeEventLoop::forget(second);
                wake(first);
                assert!(!ForgeEventLoop::waiting(first));
                ForgeEventLoop::register(first, drain);
                assert!(!ForgeEventLoop::waiting(first)); // Registration resets an earlier wake.
                ForgeEventLoop::register(second, drain);
                wake(first);
                assert!(ForgeEventLoop::waiting(first));
                assert!(!ForgeEventLoop::waiting(second));
                wake(second);
                ForgeEventLoop::forget(first);
                assert!(!ForgeEventLoop::waiting(first));
                assert!(ForgeEventLoop::waiting(second));

                ForgeEventLoop::register(first, drain); // The same owner now belongs to another script.
                assert!(!ForgeEventLoop::waiting(first));
                wake(first);
                assert!(ForgeEventLoop::waiting(first));
                let grew = ForgeEventLoop::allocated_pages() - before;
                assert!((0..=2).contains(&grew), "{grew} pages were made");
            }));
            ForgeEventLoop::forget(first);
            ForgeEventLoop::forget(second);
            if let Err(payload) = checked {
                std::panic::resume_unwind(payload);
            }
    });
}

#[test]
fn draining_executes_newly_queued_work_and_a_reused_owner_starts_asleep() {
    fact("ForgeEventLoopStorageTests.DrainingExecutesNewlyQueuedWorkAndAReusedOwnerStartsAsleep", || {
        let _gate = ForgeGate::enter();
        let owner = ForgeLimits::take(0, Duration::ZERO);
        let mut instruction: ForgeInstruction = ForgeInstruction::new(rewake_once);
        let mut drain: ForgeCallee = zeroed();
        drain.owner = owner;
        drain.code = &mut instruction;
        drain.frame_words = ForgeStack::FIRST_PARAMETER;
        let drain = &mut drain as *mut ForgeCallee;
        let checked = catch_unwind(AssertUnwindSafe(|| {
            DRAINED.store(0, std::sync::atomic::Ordering::SeqCst);
            ForgeEventLoop::register(owner, drain);
            wake(owner);
            ForgeEventLoop::drain(owner);
            assert_eq!(DRAINED.load(std::sync::atomic::Ordering::SeqCst), 2);
            assert!(!ForgeEventLoop::waiting(owner));
            ForgeEventLoop::drain(owner);
            assert_eq!(DRAINED.load(std::sync::atomic::Ordering::SeqCst), 2);

            wake(owner);
            ForgeEventLoop::forget(owner);
            ForgeLimits::give(owner);
            let reused = ForgeLimits::take(0, Duration::ZERO);
            assert_eq!(reused, owner);
            ForgeEventLoop::register(reused, drain);
            assert!(!ForgeEventLoop::waiting(reused));
        }));
        ForgeEventLoop::forget(owner);
        ForgeLimits::give(owner);
        if let Err(payload) = checked {
            std::panic::resume_unwind(payload);
        }
    });
}

// ---- ForgeOwnerStorageTests

fn with_owners(count: usize, body: impl FnOnce(&[i32])) {
    let _gate = ForgeGate::enter();
    let mut owners = Vec::new();
    let checked = catch_unwind(AssertUnwindSafe(|| {
        for _ in 0..count {
            owners.push(ForgeLimits::take(4096, Duration::ZERO));
        }

        body(&owners);
    }));
    for &owner in owners.iter() {
        ForgeLimits::give(owner);
    }

    ASLRuntime::collect();
    if let Err(payload) = checked {
        std::panic::resume_unwind(payload);
    }
}

fn tick(owner: i32, caller: i32) {
    let mut context: ForgeContext = zeroed();
    context.countdown = 1;
    context.owner = caller;
    let mut callee: ForgeCallee = zeroed();
    callee.owner = owner;
    let mut frame = [0u64; ForgeStack::FIRST_PARAMETER as usize];
    frame[ForgeStack::CONTEXT_WORD] = &mut context as *mut ForgeContext as u64;
    frame[ForgeStack::CALLEE_WORD] = &mut callee as *mut ForgeCallee as u64;
    unsafe { ForgeLimits::tick(frame.as_mut_ptr()) };
}

#[test]
fn accounting_stays_independent_across_owner_pages() {
    fact("ForgeOwnerStorageTests.AccountingStaysIndependentAcrossOwnerPages", || {
        with_owners(600, |owners| {
            let mut pages: Vec<i32> = owners.iter().map(|owner| owner >> 8).collect();
            pages.sort();
            pages.dedup();
            assert!(pages.len() >= 3);
            for (i, &owner) in owners.iter().enumerate() {
                ForgeLimits::kept(owner, i as i64 + 1);
                ForgeLimits::spent(owner, 2 * i as i64);
            }

            for (i, &owner) in owners.iter().enumerate() {
                assert_eq!(ForgeLimits::live_of(owner), i as i64 + 1);
                assert_eq!(ForgeLimits::room_of(owner), 4096 - (3 * i as i64 + 1));
            }

            ForgeLimits::recount();
            for &owner in owners.iter() {
                assert_eq!(ForgeLimits::live_of(owner), 0);
                assert_eq!(ForgeLimits::room_of(owner), 4096);
            }
        });
    });
}

#[test]
fn cancellation_crosses_pages_for_both_the_caller_and_callee() {
    fact("ForgeOwnerStorageTests.CancellationCrossesPagesForBothTheCallerAndCallee", || {
        with_owners(300, |owners| {
            let caller = owners[0];
            let callee = *owners.iter().find(|&&owner| (owner >> 8) != (caller >> 8)).expect("an owner on another page");
            std::thread::spawn(move || ForgeLimits::cancel(caller)).join().unwrap();
            assert_eq!(limit_thrown(|| tick(callee, caller)), ASLLimit::Cancelled);
            tick(callee, caller);
            std::thread::spawn(move || ForgeLimits::cancel(callee)).join().unwrap();
            assert_eq!(limit_thrown(|| tick(callee, caller)), ASLLimit::Cancelled);
            tick(callee, caller);
        });
    });
}

#[test]
fn a_reused_owner_has_fresh_limits_accounting_and_cancellation() {
    fact("ForgeOwnerStorageTests.AReusedOwnerHasFreshLimitsAccountingAndCancellation", || {
        let _gate = ForgeGate::enter();
        let owner = ForgeLimits::take(4096, Duration::from_secs(1));
        ForgeLimits::kept(owner, 123);
        ForgeLimits::spent(owner, 456);
        ForgeLimits::cancel(owner);
        ForgeLimits::give(owner);
        let reused = ForgeLimits::take(1024, Duration::ZERO);
        let checked = catch_unwind(AssertUnwindSafe(|| {
            assert_eq!(reused, owner);
            assert_eq!(ForgeLimits::live_of(reused), 0);
            assert_eq!(ForgeLimits::room_of(reused), 1024);
            let mut context: ForgeContext = zeroed();
            unsafe { ForgeLimits::start(&mut context, reused) };
            assert_eq!(context.deadline, 0);
            tick(reused, reused);
        }));
        ForgeLimits::give(reused);
        ASLRuntime::collect();
        if let Err(payload) = checked {
            std::panic::resume_unwind(payload);
        }
    });
}

// ---- ForgeRegisterTests

#[test]
fn long_expression_uses_a_constant_size_frame_and_preserves_every_intermediate() {
    fact("ForgeRegisterTests.LongExpressionUsesAConstantSizeFrameAndPreservesEveryIntermediate", || {
        let mut function = BytecodeFunction::new(None, "registerChain");
        function.return_type = BytecodeType::Long;
        function.parameter_types.push(BytecodeType::Long);
        let block = function.add_block("entry");
        let mut value = BytecodeOperand::parameter(0);
        for i in 0..200 {
            let result = function.next_register();
            let (op, constant) = if i % 2 == 0 { (Op::Xor, 127) } else { (Op::Shl, 1) };
            add(&block, op, BytecodeType::Long, result, vec![value, BytecodeOperand::immediate(constant)]);
            value = BytecodeOperand::register(result);
        }

        ret(&block, BytecodeType::Long, value);
        let forge = compile(function);
        assert!(forge.frame_word_count() < 24, "frame uses {} words for 200 temporaries", forge.frame_word_count());
        for input in [0i64, 1, -1, i64::MIN, i64::MAX] {
            let mut expected = input;
            for i in 0..200 {
                expected = if i % 2 == 0 { expected ^ 127 } else { expected.wrapping_shl(1) };
            }

            assert_eq!(forge.run(&[input]), expected, "{input}");
        }
    });
}

#[test]
fn cross_block_values_and_addresses_keep_dedicated_words() {
    fact("ForgeRegisterTests.CrossBlockValuesAndAddressesKeepDedicatedWords", || {
        let mut function = BytecodeFunction::new(None, "liveAcrossBlocks");
        let first = function.add_block("entry");
        let next = function.add_block("next");
        let mut types: HashMap<i32, BytecodeType> = HashMap::new();
        let mut made = |function: &mut BytecodeFunction, block: &BlockRef, op: Op, r#type: BytecodeType, inputs: &[i32]| {
            let register = function.next_register();
            add(block, op, r#type.clone(), register, inputs.iter().map(|&i| BytecodeOperand::register(i)).collect());
            types.insert(register, r#type);
            register
        };
        let address = made(&mut function, &first, Op::ArrayAddr, BytecodeType::Int, &[]);
        let reference = made(&mut function, &first, Op::Load, BytecodeType::Pointer, &[]);
        let across = made(&mut function, &first, Op::Add, BytecodeType::Int, &[]);
        let local = made(&mut function, &first, Op::Add, BytecodeType::Int, &[]);
        let other = made(&mut function, &first, Op::Add, BytecodeType::Int, &[local]);
        let after = made(&mut function, &next, Op::Add, BytecodeType::Int, &[across]);
        let real = made(&mut function, &next, Op::Load, BytecodeType::of_kind(BytecodeTypeKind::F32), &[]);
        let function = FunctionRef::new(function);
        let ForgeRegisterWords { words, count, floats_at, floats } = ForgeRegisters::allocate(&function, &types);

        assert_ne!(words[local as usize], words[other as usize]); // simultaneous input and result
        assert_eq!(words[local as usize], words[after as usize]); // dead at the block boundary
        for pinned in [address, reference, across] {
            assert_eq!(words.iter().filter(|&&word| word == words[pinned as usize]).count(), 1, "{pinned}");
        }

        assert_eq!((words[real as usize], 1), (floats_at, floats)); // a float shares no word with a whole number
        assert_eq!(count, 6);
    });
}

// ---- ForgeInstructionTests

unsafe fn nothing(_: *mut ForgeInstruction, _: *mut u64) -> *mut ForgeInstruction {
    std::ptr::null_mut()
}

#[test]
fn targets_have_independent_storage_and_support_both_directions_self_and_null() {
    fact("ForgeInstructionTests.TargetsHaveIndependentStorageAndSupportBothDirectionsSelfAndNull", || {
        assert_eq!(std::mem::size_of::<ForgeInstruction>(), 48);
        let mut code = [ForgeInstruction::new(nothing); 5];
        let mut table = [0i64; 2];
        let base = code.as_mut_ptr();
        let table = table.as_mut_ptr();
        unsafe {
            let mut made = ForgeInstruction::new(nothing);
            made.a = 11;
            made.b = 22;
            made.c = 33;
            made.d = 44;
            made.table = table;
            *base.add(2) = made;
            let at = &mut *base.add(2);
            assert!(at.taken.is_null() && at.not_taken.is_null());

            at.taken = base.add(4);
            at.not_taken = base;
            assert_eq!(at.taken, base.add(4));
            assert_eq!(at.not_taken, base);
            assert_eq!(at.table, table);
            assert_eq!((at.a, at.b, at.c, at.d), (11, 22, 33, 44));

            at.taken = base.add(2);
            at.not_taken = base.add(2);
            assert!(at.taken == base.add(2) && at.not_taken == base.add(2));
            at.taken = std::ptr::null_mut();
            at.not_taken = std::ptr::null_mut();
            assert!(at.taken.is_null() && at.not_taken.is_null());
        }
    });
}

#[test]
fn finalized_code_preserves_loops_invoke_continuations_and_exception_targets() {
    theory("ForgeInstructionTests.FinalizedCodePreservesLoopsInvokeContinuationsAndExceptionTargets", vec![false, true], move |&image| {
        const SOURCE: &str = r#"function divide(n: int): int
{
    let answer = 0;
    for (let i = 0; i < 2; i++) answer += 20 / n;
    return answer;
}
function work(n: int): int
{
    try
    {
        const result = divide(n);
        if (result > 0) return result;
        return -result;
    }
    catch { return 777; }
}"#;
            let script = create(SOURCE, ASLOptions::new(), image);
            assert_eq!(call(&script, "work", &[int(2)]), "20");
            assert_eq!(call(&script, "work", &[int(-2)]), "20");
            assert_eq!(call(&script, "work", &[int(0)]), "777");
    });
}

// ---- ForgeStringJoinTests

#[test]
fn string_joins_allocate_only_the_two_results_per_iteration() {
    theory("ForgeStringJoinTests.StringJoinsAllocateOnlyTheTwoResultsPerIteration", vec![false, true], |&image| {
        const SOURCE: &str = r#"function work(n: int): int
{
    let total = 0;
    for (let i = 0; i < n; i++)
    {
        const a = "mob" + i + ":" + (i * 3) + "/" + "hp";
        const b = $"mob {i} hp {i % 100} at {i * 2},{i * 7}";
        total += a.length + b.length;
    }
    return total;
}"#;
        let script = create(SOURCE, named("string-join-allocation.asl"), image);
        // Warm the script, then measure the fixed cost of a call without the loop.
        call(&script, "work", &[int(2)]);
        let before = ForgeStats::allocations();
        assert_eq!(call(&script, "work", &[int(0)]), "0");
        let fixed = ForgeStats::allocations() - before;

        let count = 10_000;
        let before = ForgeStats::allocations();
        assert_eq!(call(&script, "work", &[int(count)]), "435930");
        assert_eq!(ForgeStats::allocations() - before, fixed + 2 * i64::from(count), "image={image}");
    });
}

#[test]
fn string_joins_preserve_order_across_the_operand_limit() {
    theory("ForgeStringJoinTests.StringJoinsPreserveOrderAcrossTheOperandLimit", vec![false, true], |&image| {
        // Seventy operands span three joins, each with a 32-bit integer mask.
        let tail: String = (0..34).map(|i| format!(" + part + (start + {i})")).collect();
        let source = format!(r#"function build(part: string, minimum: long, start: int): string
{{
    return part + minimum{tail};
}}
return build("😀", long.minValue, -1);"#);
        let script = create(&source, named("string-join-limit.asl"), image);
        let expected_tail: String = (0..33).map(|i| format!("😀{i}")).collect();
        assert_eq!(ran(&script), format!("😀-9223372036854775808😀-1{expected_tail}"), "image={image}");
    });
}

// ---- StructStorageTests

const TYPES: &str = r#"struct Leaf { public number: int; public text: string; }
struct Branch { public left: Leaf; public right: Leaf; }
class Holder { public branch: Branch; }
function count(n: int): int { const cells = new Branch[n]; return cells.length; }
"#;

#[test]
fn a_struct_array_uses_one_allocation_including_its_nested_fields() {
    theory("StructStorageTests.AStructArrayUsesOneAllocationIncludingItsNestedFields", vec![0, 1, 1000], move |&count| {
            let script = forged(TYPES, named("storage.asl"));
            let before = ForgeStats::allocations();
            assert_eq!(call(&script, "count", &[int(count)]), count.to_string());
            assert_eq!(ForgeStats::allocations() - before, 1, "{count}");
    });
}

#[test]
fn copies_boxing_and_ref_parameters_keep_value_semantics_while_collecting() {
    theory("StructStorageTests.CopiesBoxingAndRefParametersKeepValueSemanticsWhileCollecting", vec![false, true], move |&image| {
        let source = format!(
            "{TYPES}function churn(): int
{{
    let sum = 0;
    for (let i = 0; i < 100; i++) {{ const junk = new int[80]; junk[0] = i; sum += junk[0]; }}
    return sum;
}}
function bump(ref leaf: Leaf): void {{ churn(); leaf.number += 10; leaf.text += \"!\"; }}
function work(): string
{{
    const cells = new Branch[2];
    cells[0].left.number = 7;
    cells[0].left.text = \"kept \" + 7;
    cells[1] = cells[0];
    const boxed: any = cells[0];
    bump(ref cells[1].left);
    cells[0].left.number = 9;
    const holder = new Holder();
    holder.branch = cells[1];
    cells[1].left.number = 21;
    churn();
    return $\"{{cells[0].left.number}}|{{cells[1].left.number}}|{{holder.branch.left.number}}|{{holder.branch.left.text}}|{{boxed.left.number}}\";
}}"
        );
            let script = if image {
                let bytes = ASLX::compile(&source, Some(&named("values.asl"))).unwrap_or_else(|e| panic!("{e}")).bytes;
                Script(<dyn ASLScript>::load(&bytes, None).unwrap_or_else(|e| panic!("{e}")))
            } else {
                forged(&source, named("values.asl"))
            };
            let collections = ForgeStats::collections();
            let _forced = Forced::at(512);
            assert_eq!(call(&script, "work", &[]), "9|21|17|kept 7!|7", "image={image}");
            assert!(ForgeStats::collections() > collections, "image={image}");
    });
}

fn text_of(text: *mut u64) -> String {
    String::from_utf16_lossy(unsafe { ForgeStrings::span(text) })
}

#[test]
fn an_interior_root_keeps_its_array_and_nested_references_across_collections() {
    fact("StructStorageTests.AnInteriorRootKeepsItsArrayAndNestedReferencesAcrossCollections", || {
        let script = forged(TYPES, named("roots.asl"));
        let _gate = ForgeGate::enter();
        let compilation = script.compilation();
        let r#type = compilation.find_type("Branch", -1).expect("Branch");
        let info = ForgeArrays::info(compilation.types().aggregate(&r#type, &[]).as_type().clone());
        unsafe {
            for length in [40, 4000] {
                let array = ForgeStructs::make_array(std::ptr::null_mut(), length, info, ForgeTypes::id(&r#type));

                // One element after another, its four values and nothing else: a struct's pointer is to the word before them
                let branch = ForgeArrays::place(array, 17);
                assert_eq!(branch, array.add(1 + 17 * 4));
                let right = branch.add(2);
                let root = ForgeRoots::hold(right, 0);
                let checked = catch_unwind(AssertUnwindSafe(|| {
                    *right.add(1) = 42;
                    *right.add(2) = ForgeStrings::make(std::ptr::null_mut(), "held by an interior reference") as u64;
                    for _ in 0..4 {
                        Sweeper::collect(std::ptr::null_mut());
                        assert_eq!(*right.add(1), 42);
                        assert_eq!(text_of(*right.add(2) as *mut u64), "held by an interior reference");
                        assert_eq!(*array.add(1), length as u64);
                    }
                }));
                ForgeRoots::release(root);
                Sweeper::collect(std::ptr::null_mut());
                Sweeper::collect(std::ptr::null_mut());
                if let Err(payload) = checked {
                    std::panic::resume_unwind(payload);
                }
            }
        }
    });
}

#[test]
fn a_class_holds_the_values_of_its_structs_in_its_own_words() {
    fact("StructStorageTests.AClassHoldsTheValuesOfItsStructsInItsOwnWords", || {
        let script = forged(&format!("{TYPES}class After extends Holder {{ public last: int; }}"), named("nested.asl"));
        let _gate = ForgeGate::enter();
        let r#type = script.compilation().find_type("After", -1).expect("After");
        let before = ForgeStats::allocations();
        unsafe {
            let after = ForgeStructs::make(std::ptr::null_mut(), &r#type);
            assert_eq!(ForgeStats::allocations() - before, 1);

            // The header, the two leaves of two values each, and the field of the class that derives from it
            let info = &*ForgeTypes::infos().add(ForgeTypes::id(&r#type) as usize);
            assert_eq!(info.bytes, 5 * 8);
            assert_eq!(std::slice::from_raw_parts(info.reference_words, info.reference_count as usize), [2, 4]);
            assert_eq!((*info.plan).nested_count, 0);
            for word in 1..=5 {
                assert_eq!(*after.add(word), 0);
            }
        }
    });
}

// As C# lays them out: in order, each where a multiple of its own size is, and the whole a multiple of the largest
#[test]
fn a_structs_values_take_what_their_types_do() {
    let cases: Vec<(&str, i32, &[i32])> = vec![
        ("Vec", 12, &[0, 4, 8]),
        ("Flags", 3, &[0, 1, 2]),
        ("Mixed", 32, &[0, 4, 8, 16, 24]),
        ("Outer", 20, &[0, 1, 4, 16]),
        ("Owner", 32, &[0, 8, 24]),
    ];
    theory("StructStorageTests.AStructsValuesTakeWhatTheirTypesDo", cases, move |&(name, bytes, offsets)| {
        let script = forged(
            r#"struct Vec { x: float; y: float; z: float; }
struct Flags { a: bool; b: byte; c: bool; }
struct Mixed { on: bool; count: int; wide: double; text: string; last: byte; }
struct Outer { on: bool; flags: Flags; at: Vec; mark: char; }
class Owner { on: bool; at: Vec; count: int; }"#,
            named("layout.asl"),
        );
        let _gate = ForgeGate::enter();
        let layout = RuntimeLayout::of(&script.compilation().find_type(name, -1).expect(name));
        assert_eq!(layout.bytes(), bytes, "{name}");
        let places: Vec<i32> = layout.places().iter().map(|&place| ForgeCells::offset_of(place) - 8).collect();
        assert_eq!(places, offsets, "{name}");
    });
}

// Of a generic type a field's struct may be one kind or another: those stay objects of their own inside their owner
#[test]
fn a_generic_struct_stays_an_object_in_its_owner() {
    fact("StructStorageTests.AGenericStructStaysAnObjectInItsOwner", || {
        let script = forged(
            r#"struct Leaf { public number: int; public text: string; }
struct Pair<T> { public first: T; public second: T; }
class Holder { public pair: Pair<Leaf>; public own: Leaf; }
function work(): string
{
    const holder = new Holder();
    holder.pair.second.number = 3;
    holder.own = holder.pair.second;
    holder.own.text = "own";
    const cells = new Pair<Leaf>[3];
    cells[1] = holder.pair;
    cells[1].second.number++;
    return $"{holder.pair.second.number}|{cells[1].second.number}|{cells[2].second.number}|{holder.own.number}{holder.own.text}";
}"#,
            named("generic.asl"),
        );
        let _forced = Forced::at(512);
        assert_eq!(call(&script, "work", &[]), "3|4|0|3own");
    });
}

// ---- SweeperLargeAllocationTests

#[test]
fn headers_and_power_of_two_boundaries_use_bounded_room() {
    let rows = [
        (2048, 2048),
        (2056, 2176),
        (65528, 65536),
        (65536, 65536),
        (65544, 69632),
        (65552, 69632),
        (69632, 69632),
        (69640, 73728),
        (16777208, 16777216),
        (16777216, 16777216),
        (16777224, 16777224),
    ];
    theory("SweeperLargeAllocationTests.HeadersAndPowerOfTwoBoundariesUseBoundedRoom", rows.to_vec(), |&(bytes, expected)| {
        assert_eq!(Sweeper::large_room(bytes), expected, "{bytes}");
    });
}

#[test]
fn every_word_sized_request_fits_with_less_than_one_sixteenth_slack() {
    fact("SweeperLargeAllocationTests.EveryWordSizedRequestFitsWithLessThanOneSixteenthSlack", || {
        let mut previous = 0;
        let mut bytes = 2056i64;
        while bytes <= 16 << 20 {
            let room = Sweeper::large_room(bytes);
            assert!(room >= bytes && room >= previous, "{bytes}");
            assert!(room - bytes < bytes / 16, "{bytes}");
            assert_eq!(room & 7, 0, "{bytes}");
            previous = room;
            bytes += 8;
        }
    });
}

fn allocate(bytes: i64) -> *mut u64 {
    unsafe { Sweeper::allocate(std::ptr::null_mut(), bytes / 8, Sweeper::header(Sweeper::KIND_ARRAY, 1)) }
}

// The collector writes only the first header word. Every other requested byte starts zero.
fn assert_zero(block: *mut u64, bytes: i64) {
    let rest = unsafe { std::slice::from_raw_parts(block.add(1) as *const u8, bytes as usize - 8) };
    assert!(rest.iter().all(|&b| b == 0));
}

#[test]
fn cached_blocks_are_zeroed_when_requested_sizes_shrink_then_grow() {
    fact("SweeperLargeAllocationTests.CachedBlocksAreZeroedWhenRequestedSizesShrinkThenGrow", || {
        let _gate = ForgeGate::enter();
        unsafe { Sweeper::collect(std::ptr::null_mut()) };
        // An earlier test can have filled the bounded cache. Consume one existing room in that
        // case, guaranteeing space to return it; a fresh process uses the chunk array's bucket.
        let cached = Sweeper::largest_cached_large_room();
        let room = if cached > 0 { cached } else { 69632 };
        let smaller = room - 8;
        assert_eq!(Sweeper::large_room(smaller), room);
        let checked = catch_unwind(AssertUnwindSafe(|| unsafe {
            let first = allocate(room);
            std::ptr::write_bytes(first.add(1) as *mut u8, 0xA5, room as usize - 8);
            Sweeper::collect(std::ptr::null_mut());

            let second = allocate(smaller);
            assert_eq!(first, second);
            assert_zero(second, smaller);
            std::ptr::write_bytes(second.add(1) as *mut u8, 0x5A, smaller as usize - 8);
            Sweeper::collect(std::ptr::null_mut());

            let third = allocate(room);
            assert_eq!(first, third);
            assert_zero(third, room);
        }));
        unsafe { Sweeper::collect(std::ptr::null_mut()) };
        if let Err(payload) = checked {
            std::panic::resume_unwind(payload);
        }
    });
}

#[test]
fn limits_and_live_accounting_use_requested_bytes_rather_than_bucket_room() {
    fact("SweeperLargeAllocationTests.LimitsAndLiveAccountingUseRequestedBytesRatherThanBucketRoom", || {
        let _gate = ForgeGate::enter();
        const BYTES: i64 = 65552;
        let previous_limit = ForgeLimits::heap_limit();
        let mut root = -1;
        unsafe { Sweeper::collect(std::ptr::null_mut()) };
        let live = Sweeper::live();
        let allocated = Sweeper::allocated();
        let checked = catch_unwind(AssertUnwindSafe(|| {
            ForgeLimits::set_heap_limit(live + BYTES);
            let block = allocate(BYTES);
            root = ForgeRoots::hold(block, 0);
            assert_eq!(Sweeper::allocated() - allocated, BYTES);
            unsafe { Sweeper::collect(std::ptr::null_mut()) };
            assert_eq!(Sweeper::live(), live + BYTES);
            assert_eq!(limit_thrown(|| allocate(BYTES)), ASLLimit::Memory);
        }));
        ForgeLimits::set_heap_limit(previous_limit);
        if root >= 0 {
            ForgeRoots::release(root);
        }

        unsafe { Sweeper::collect(std::ptr::null_mut()) };
        if let Err(payload) = checked {
            std::panic::resume_unwind(payload);
        }
    });
}
