// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use sha2::{Digest, Sha256};

use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_ops::{ByteElement, IntElement};
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_handlers::{ForgeHandlers, HandlerKind};
use crate::forge::forge_instruction::ForgeHandler;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallSite, ForgeStack};
use crate::forge::forge_string_ops::ForgeStringOps;
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::sweeper::Sweeper;
use crate::runtime::integer_conversion::IntegerConversion;

pub use crate::forge::forge_instruction::ForgeInstruction;
pub use crate::forge::forge_runtime::{ForgeCallee, ForgeCompiledCode, ForgeContext};

/// Functions compiled ahead of time into the host program, and what their code calls into.
///
/// A build writes Forge's lowering of the scripts it ships out as host code ([`ForgeAOT`](crate::aot::ForgeAOT)): a
/// function each, its frame, heap and calls exactly Forge's. Each is registered under the hash of the lowering it was
/// written from. Whatever script Forge lowers afterwards (the shipped ones, an addon that arrived at run time), a
/// function whose hash is registered runs the compiled code and any other runs its instructions; both call each other
/// the same way.
///
/// What the code does not write out itself it runs with the instruction's own handler ([`step`](ForgeCompiled::step)),
/// so a compiled function and an interpreted one cannot disagree.
///
/// A function is written twice: its code, whose arguments and result are passed as any host function's are, and an entry
/// that takes them from a frame, for the interpreter and the host. Compiled code calls the first ([`ForgeCallee::direct`]).
/// One that no collection can find anything in (it allocates nothing, and holds no reference while it calls) keeps
/// nothing in Forge's frame, which is then made only when it faults ([`frame`](ForgeCompiled::frame)).
pub struct ForgeCompiled;

/// A compiled function's entry from a frame, and its code.
#[derive(Clone, Copy)]
pub struct ForgeBody {
    pub entry: ForgeCompiledCode,
    pub direct: unsafe fn(),
}

static BODIES: RwLock<Option<HashMap<u128, ForgeBody>>> = RwLock::new(None);
static ANY: AtomicBool = AtomicBool::new(false);

/// Called with each function just lowered, while its handlers are still one an instruction.
pub(crate) type Gather = Box<dyn FnMut(&ForgeModule, *mut ForgeCallee, usize)>;

thread_local! {
    static ATTACHED: Cell<usize> = const { Cell::new(0) };
    static INTERPRETED: Cell<usize> = const { Cell::new(0) };
    static GATHER: RefCell<Option<Gather>> = const { RefCell::new(None) };
}

impl ForgeCompiled {
    /// How many compiled functions the program has.
    pub fn registered() -> usize {
        BODIES.read().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, HashMap::len)
    }

    /// How many functions lowered so far on this thread run compiled.
    pub fn attached() -> usize {
        ATTACHED.get()
    }

    /// How many functions lowered on this thread since anything was registered had no compiled code.
    pub fn interpreted() -> usize {
        INTERPRETED.get()
    }

    /// Adds compiled functions: each the two halves of its lowering's hash, its entry and its code.
    pub fn register(functions: &[(u64, u64, ForgeBody)]) {
        let mut bodies = BODIES.write().unwrap_or_else(|e| e.into_inner());
        let bodies = bodies.get_or_insert_with(HashMap::new);
        for &(high, low, body) in functions {
            bodies.insert((high as u128) << 64 | low as u128, body);
        }

        ANY.store(!bodies.is_empty(), Ordering::Release);
    }

    /// Whether a function lowered now may be given compiled code: its instructions then need room for their handlers.
    pub(crate) fn any() -> bool {
        ANY.load(Ordering::Acquire)
    }

    /// Has each function lowered from here on this thread handed over (the generator's), or stops that.
    pub(crate) fn gather(gather: Option<Gather>) {
        GATHER.with(|held| *held.borrow_mut() = gather);
    }

    /// Gives a function just lowered its compiled code, when the program has it; whether it did.
    ///
    /// Forge's handlers run on into each other, where compiled code runs one at a time: a compiled function's
    /// instructions all stop, and their own handlers are kept behind them.
    pub(crate) unsafe fn attach(module: &ForgeModule, callee: *mut ForgeCallee, count: usize, room: bool) -> bool {
        GATHER.with(|held| {
            if let Some(gather) = held.borrow_mut().as_mut() {
                gather(module, callee, count);
            }
        });
        if !room || count == 0 {
            return false;
        }

        let hash = Self::hash(module, callee, count);
        let body = BODIES.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|bodies| bodies.get(&hash).copied());
        let Some(body) = body else {
            INTERPRETED.set(INTERPRETED.get() + 1);
            return false;
        };

        let code = (*callee).code;
        let handlers = code.add(count) as *mut ForgeHandler;
        for i in 0..count {
            handlers.add(i).write((*code.add(i)).handler);
            (*code.add(i)).handler = Self::stop;
        }

        (*callee).compiled = Some(body.entry);
        if cfg!(not(feature = "profile")) {
            (*callee).direct = body.direct as *const ();
        }
        ATTACHED.set(ATTACHED.get() + 1);
        true
    }

    unsafe fn stop(ip: *mut ForgeInstruction, _f: *mut u64) -> *mut ForgeInstruction {
        ip
    }

    /// The hash of everything compiled code takes from a lowering: what each instruction does, its operands, where it
    /// goes, and the frame. What differs from one load to the next (addresses, class ids) is left out: the code reads
    /// those from the instructions as it runs.
    ///
    /// Half of a SHA-256: an addon cannot be made to match a function that was not written from it.
    pub(crate) unsafe fn hash(module: &ForgeModule, callee: *mut ForgeCallee, count: usize) -> u128 {
        let mut said: Vec<u8> = Vec::with_capacity(count * 64);
        fn mix(said: &mut Vec<u8>, value: i64) {
            said.extend_from_slice(&value.to_le_bytes());
        }
        fn name(said: &mut Vec<u8>, text: &str) {
            mix(said, text.len() as i64);
            said.extend_from_slice(text.as_bytes());
        }

        let code = (*callee).code;
        let place = |target: *mut ForgeInstruction| if target.is_null() { -1 } else { target.offset_from(code) as i64 };
        let said = &mut said;
        for value in [
            count as i32,
            (*callee).frame_words,
            (*callee).parameters,
            (*callee).locals_at,
            (*callee).locals,
            (*callee).constants_at,
            (*callee).constant_count,
            (*callee).floats_at,
            (*callee).floats,
        ] {
            mix(said, value as i64);
        }

        for i in 0..(*callee).constant_count as usize {
            let constant = *(*callee).constants.add(i);
            let owned = module.owns(constant);
            mix(said, owned as i64);
            mix(said, if owned { 0 } else { constant as i64 });
        }

        mix(said, (*callee).reference_count as i64);
        mix(said, (*callee).cleared_references_from as i64);
        for i in 0..(*callee).reference_count as usize {
            mix(said, *(*callee).reference_words.add(i) as i64);
        }

        for i in 0..count {
            let ip = code.add(i);
            let handler = ForgeHandlers::of((*ip).handler);
            mix(said, handler.kind as i64);
            mix(said, place((*ip).taken));
            mix(said, place((*ip).not_taken));
            if handler.kind == HandlerKind::Other {
                continue;
            }

            name(said, handler.first);
            name(said, handler.second);
            name(said, handler.fit);
            mix(said, handler.ticks as i64);
            if matches!(handler.kind, HandlerKind::Handled | HandlerKind::Override) {
                // Only the words it touches: the rest is the handler's own business
                for word in ForgeHandlers::reads(ip, &handler) {
                    mix(said, word as i64);
                }
                mix(said, if handler.second.contains('a') { (*ip).a as i64 } else { -1 });
                continue;
            }

            mix(said, (*ip).a as i64);
            mix(said, (*ip).b as i64);
            mix(said, (*ip).c as i64);
            use HandlerKind::*;
            match handler.kind {
                // D is a class's id, another one each run: read from the instruction
                NewObject | NewArray => {}
                LoadArrayInside | LoadArrayInsideReal => {
                    mix(said, (*ip).d as i64);
                    mix(said, (*ip).table as i64);
                }

                // Where the values are, rather than where that is written down
                LoadWords | SaveWords => {
                    mix(said, (*ip).d as i64);
                    for &place in Self::places(ip, handler.kind) {
                        mix(said, place as i64);
                    }
                }
                RealK | CompareRealK | BranchRealK => mix(said, (*ip).real() as i64),
                Math => {
                    mix(said, (*ip).d as i64);
                    name(said, ForgeLibrary::math_name((*ip).table));
                }
                SwitchDense | SwitchSparse => {
                    for (value, target) in Self::cases(code, ip, handler.kind) {
                        mix(said, value);
                        mix(said, target as i64);
                    }
                }
                Call | CallReal | CallDelegate | CallDelegateReal => {
                    let site = (*ip).table as *mut ForgeCallSite;

                    // A call of the function itself is compiled as one
                    mix(said, if (*site).callee.is_null() { 0 } else { 1 + ((*site).callee == callee) as i64 });
                    mix(said, (*site).argument_count as i64);
                    for k in 0..(*site).argument_count as usize {
                        mix(said, *ForgeCallSite::arguments(site).add(k) as i64);
                    }
                }
                _ => mix(said, (*ip).d as i64),
            }
        }

        let made = Sha256::digest(&said[..]);
        u128::from_be_bytes(made[..16].try_into().expect("16 bytes"))
    }

    /// A switch's cases and the instruction each goes to, as its table says them.
    pub(crate) unsafe fn cases(code: *mut ForgeInstruction, ip: *mut ForgeInstruction, kind: HandlerKind) -> Vec<(i64, usize)> {
        let table = (*ip).table;
        let place = |target: i64| (target as usize as *mut ForgeInstruction).offset_from(code) as usize;
        let mut cases = Vec::new();
        if kind == HandlerKind::SwitchDense {
            for at in 0..*table.add(1) {
                let target = *table.add(2 + at as usize);
                if target as usize as *mut ForgeInstruction != (*ip).not_taken {
                    cases.push((*table + at, place(target)));
                }
            }
        } else {
            for at in 0..*table as usize {
                cases.push((*table.add(1 + at * 2), place(*table.add(2 + at * 2))));
            }
        }

        cases
    }

    /// Whether a call of a method the runtime also has (its instruction's site) is for its handler: the receiver's class
    /// has one of its own, or there is no receiver.
    #[inline(always)]
    pub unsafe fn overrides(ip: *mut ForgeInstruction, receiver: i64) -> bool {
        if receiver == 0 {
            return true;
        }

        let header = *(receiver as *mut u64);
        let site = (*ip).table as *mut ForgeCallSite;
        Sweeper::kind_of(header) == Sweeper::KIND_OBJECT
            && (header as u32 as u64) < (*site).target_count as u64
            && !(*(*site).targets.add(header as u32 as usize)).is_null()
    }

    /// Two strings the same text (or both null).
    pub unsafe fn same_text(left: i64, right: i64) -> i64 {
        ForgeStringOps::same(left as *mut u64, right as *mut u64) as i64
    }

    /// Two strings not the same text.
    pub unsafe fn other_text(left: i64, right: i64) -> i64 {
        !ForgeStringOps::same(left as *mut u64, right as *mut u64) as i64
    }

    /// Two references equal: strings by their text, boxes by their value.
    pub unsafe fn same_value(left: i64, right: i64) -> i64 {
        ForgeStringOps::same_value(left as *mut u64, right as *mut u64) as i64
    }

    /// The hash of a reference: a string's of its text, a box's of its value.
    pub unsafe fn hash_of(value: i64) -> i64 {
        ForgeStringOps::hash_of(value as *mut u64)
    }

    /// The hash of a whole number.
    #[inline(always)]
    pub fn hash_of_number(value: i64) -> i64 {
        (value as i32 ^ (value >> 32) as i32) as i64
    }

    /// Runs one instruction of a compiled function (of `count`) with Forge's own handler; the one to go on with, null at
    /// the end.
    #[inline(always)]
    pub unsafe fn step(c: *mut ForgeInstruction, count: usize, i: usize, f: *mut u64) -> *mut ForgeInstruction {
        let handler = *(c.add(count) as *const ForgeHandler).add(i);
        handler(c.add(i), f)
    }

    /// [`step`](ForgeCompiled::step) where it raises a fault.
    #[cold]
    #[inline(never)]
    pub unsafe fn fault(c: *mut ForgeInstruction, count: usize, i: usize, f: *mut u64) -> *mut ForgeInstruction {
        Self::step(c, count, i, f)
    }

    /// Runs the rest of a compiled function an instruction at a time, from one its code does not go on from.
    #[cold]
    #[inline(never)]
    pub unsafe fn resume(c: *mut ForgeInstruction, count: usize, mut ip: *mut ForgeInstruction, f: *mut u64) {
        while !ip.is_null() {
            ip = Self::step(c, count, ip.offset_from(c) as usize, f);
        }
    }

    /// Runs a call an instruction makes with its own handler: what is called has no compiled code, or is nothing to call.
    #[inline(never)]
    pub unsafe fn call(c: *mut ForgeInstruction, count: usize, i: usize, f: *mut u64) -> *mut ForgeInstruction {
        Self::step(c, count, i, f)
    }

    /// A function's instructions.
    #[inline(always)]
    pub unsafe fn code(t: *mut ForgeCallee) -> *mut ForgeInstruction {
        (*t).code
    }

    /// A function's constants: the addresses among them differ from one load to the next.
    #[inline(always)]
    pub unsafe fn constants(t: *mut ForgeCallee) -> *mut u64 {
        (*t).constants
    }

    /// Counts a loop's turns against the script's time.
    #[inline(never)]
    pub unsafe fn charge(x: *mut ForgeContext, t: *mut ForgeCallee, ticks: i32) {
        ForgeLimits::charge_in(x, t, ticks);
    }

    /// Counts one turn.
    #[inline(always)]
    pub unsafe fn tick(x: *mut ForgeContext, t: *mut ForgeCallee) {
        ForgeLimits::tick_in(x, t);
    }

    /// Begins a function that calls others and keeps nothing in its frame; false when the calls are too deep, thrown.
    #[inline(always)]
    pub unsafe fn begin(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) -> bool {
        if here() < (*x).room_to && !Self::deeper(x, t, f, 0) {
            return false;
        }

        ForgeLimits::tick_in(x, t);
        true
    }

    /// Begins a function with a frame of this many words: its own words, the rest for its code to write.
    #[inline(always)]
    pub unsafe fn enter(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, words: usize) -> bool {
        if (f.wrapping_add(words) > (*x).end || here() < (*x).room_to) && !Self::deeper(x, t, f, words) {
            return false;
        }

        ForgeLimits::tick_in(x, t);
        *f.add(1) = 0;
        *f.add(ForgeStack::CONTEXT_WORD) = x as u64;
        *f.add(ForgeStack::CALLEE_WORD) = t as u64;
        *f.add(ForgeStack::EXCEPTION_WORD) = 0;
        true
    }

    // Whether there is room for a call after all. The host is asked how much of its stack is left, and not again until
    // calls have gone a part of that further down
    #[cold]
    #[inline(never)]
    unsafe fn deeper(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64, words: usize) -> bool {
        if f.wrapping_add(words) <= (*x).end && ForgeStack::sufficient_execution_stack() {
            (*x).room_to = here().saturating_sub(16 * 1024);
            return true;
        }

        // Thrown in a frame with nothing in it, which there is always room for
        let mut exception_word = ForgeStack::EXCEPTION_WORD as i32;
        let mut empty = ForgeCallee { frame_words: ForgeStack::FIRST_PARAMETER, reference_words: &mut exception_word, reference_count: 1, ..*t };
        let empty: *mut ForgeCallee = &mut empty;
        std::ptr::write_bytes(f, 0, ForgeStack::FIRST_PARAMETER as usize);
        *f.add(ForgeStack::CONTEXT_WORD) = x as u64;
        *f.add(ForgeStack::CALLEE_WORD) = empty as u64;
        (*x).threw = ForgeExceptions::make(f, "System.StackOverflowException", "calls nested too deep");
        false
    }

    /// The frame of a function that keeps nothing in one, for a handler to run in.
    #[cold]
    #[inline(never)]
    pub unsafe fn frame(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64) {
        ForgeStack::enter(t, f);
        *f.add(ForgeStack::CONTEXT_WORD) = x as u64;
        for i in 0..(*t).reference_count as usize {
            *f.add(*(*t).reference_words.add(i) as usize) = 0;
        }
    }

    /// Leaves a function from its frame: what it gave back, or what it threw.
    #[inline(always)]
    pub unsafe fn out(x: *mut ForgeContext, f: *mut u64) -> i64 {
        (*x).threw = *f.add(1) as *mut u64;
        *f as i64
    }

    /// Leaves a function's entry: what its code gave back or threw, put in the frame.
    #[inline(always)]
    pub unsafe fn left(x: *mut ForgeContext, f: *mut u64, result: i64) {
        *f = result as u64;
        *f.add(1) = (*x).threw as u64;
        (*x).threw = std::ptr::null_mut();
    }

    /// Whether what was just called threw.
    #[inline(always)]
    pub unsafe fn threw(x: *mut ForgeContext) -> bool {
        !(*x).threw.is_null()
    }

    /// What was called threw, and this frame catches it.
    #[inline(always)]
    pub unsafe fn caught(x: *mut ForgeContext, f: *mut u64) {
        *f.add(ForgeStack::EXCEPTION_WORD) = (*x).threw as u64;
        (*x).threw = std::ptr::null_mut();
    }

    /// A new object: its words (header counted) and its class's id.
    #[inline(always)]
    pub unsafe fn allocate(f: *mut u64, words: i64, class_id: i32) -> i64 {
        Sweeper::allocate(f, words, Sweeper::header(Sweeper::KIND_OBJECT, class_id as u64)) as i64
    }

    /// A new array of a length already known to be one; `info` says what it holds.
    #[inline(always)]
    pub unsafe fn allocate_array(f: *mut u64, length: i64, size: i64, info: i32) -> i64 {
        let block = Sweeper::allocate(f, 2 + ((length * size) + 7) / 8, Sweeper::header(Sweeper::KIND_ARRAY, info as u32 as u64));
        *block.add(1) = length as u64;
        block as i64
    }

    /// Where the values of the struct an instruction copies to or from the frame are in memory.
    pub(crate) unsafe fn places<'a>(ip: *mut ForgeInstruction, kind: HandlerKind) -> &'a [i32] {
        let count = if kind == HandlerKind::LoadWords { (*ip).d } else { (*ip).c };
        std::slice::from_raw_parts((*ip).table as *const i32, count as usize)
    }

    /// What an address points at: a whole word, or, when it says so, what takes less.
    #[inline(always)]
    pub unsafe fn single_at(address: i64) -> f32 {
        if address as u64 & ForgeCells::NARROW != 0 {
            *((address as u64 & !ForgeCells::NARROW) as *const f32)
        } else {
            *(address as *const f64) as f32
        }
    }

    /// The same of an int.
    #[inline(always)]
    pub unsafe fn int_at(address: i64) -> i64 {
        ForgeStructs::cell_at::<IntElement>(address as u64) as i64
    }

    /// The same of a byte.
    #[inline(always)]
    pub unsafe fn byte_at(address: i64) -> i64 {
        ForgeStructs::cell_at::<ByteElement>(address as u64) as i64
    }

    /// A float put where an address points.
    #[inline(always)]
    pub unsafe fn put_single_at(address: i64, value: f32) {
        if address as u64 & ForgeCells::NARROW != 0 {
            *((address as u64 & !ForgeCells::NARROW) as *mut f32) = value;
        } else {
            *(address as *mut f64) = value as f64;
        }
    }

    /// An int put there.
    #[inline(always)]
    pub unsafe fn put_int_at(address: i64, value: i64) {
        ForgeStructs::put_at::<IntElement>(address as u64, value as u64);
    }

    /// A byte put there.
    #[inline(always)]
    pub unsafe fn put_byte_at(address: i64, value: i64) {
        ForgeStructs::put_at::<ByteElement>(address as u64, value as u64);
    }

    /// A struct's bytes copied into another of its class.
    #[inline(never)]
    pub unsafe fn move_bytes(into: i64, from: i64, bytes: usize) {
        ForgeStructs::r#move(into as *mut u64, from as *mut u64, bytes);
    }

    /// A real as an integer, as Forge converts one.
    #[inline(always)]
    pub fn real_to_int(real: f64) -> i64 {
        IntegerConversion::from_real(real)
    }

    /// The function a direct call runs.
    #[inline(always)]
    pub unsafe fn callee(ip: *mut ForgeInstruction) -> *mut ForgeCallee {
        (*((*ip).table as *mut ForgeCallSite)).callee
    }

    /// The function a virtual call runs for this object, or null when there is none (the handler says why).
    #[inline(always)]
    pub unsafe fn target(ip: *mut ForgeInstruction, receiver: *mut u64) -> *mut ForgeCallee {
        if receiver.is_null() {
            return std::ptr::null_mut();
        }

        let site = (*ip).table as *mut ForgeCallSite;
        let r#type = *receiver & 0xFFFF_FFFF;
        if r#type < (*site).target_count as u64 { *(*site).targets.add(r#type as usize) } else { std::ptr::null_mut() }
    }

    /// The function a delegate runs, or null when it is none.
    #[inline(always)]
    pub unsafe fn delegated(made: *mut u64) -> *mut ForgeCallee {
        if !made.is_null() && Sweeper::kind_of(*made) == Sweeper::KIND_DELEGATE { *made.add(2) as *mut ForgeCallee } else { std::ptr::null_mut() }
    }

    /// The code to call a function with, or null when it has none (or there is no function).
    #[inline(always)]
    pub unsafe fn direct(callee: *mut ForgeCallee) -> *const () {
        if callee.is_null() { std::ptr::null() } else { (*callee).direct }
    }
}

// Where the host's stack is now, near enough
#[inline(always)]
fn here() -> usize {
    let at = std::mem::MaybeUninit::<u8>::uninit();
    at.as_ptr() as usize
}
