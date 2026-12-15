use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_runtime::{ForgeCallSite, ForgeCallee, ForgeCompiledCode, ForgeContext, ForgeGlobal, ForgeStack};
use crate::forge::forge_script::ForgeScript;
use crate::forge::sweeper::Sweeper;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::scripting::asl_script::ASLScript;

/// What host code compiled ahead of time from a Forge script calls into, and how it is attached.
///
/// The host code a build generates (`ASLScript.AOT`) is Forge's own lowered code written out: each function one
/// method, a branch a `goto`, arithmetic, compares, array and field reads and writes, calls between
/// compiled functions as plain host code, with the operands as constants. What it does not write out — strings,
/// objects by name, exceptions, casts, tasks, the host — it runs with the very handler Forge would, on the same heap,
/// so a compiled script and a lowered one cannot disagree.
///
/// Compiled functions are attached to a script that was compiled from the same source
/// ([`attach_all`](ForgeCompiled::attach_all)): Forge lowers it as it always does, the lowering is checked against the one the
/// that code was written from, and from then on every call to it runs that code. A function that no longer matches
/// is left to Forge.
pub struct ForgeCompiled;

/// The C# class's static fields.
pub struct ForgeCompiledStatics {
    /// The fault a frameless function met, waiting for the first caller with a frame to raise
    /// it (its class); null when there is none.
    pub fault_type: Option<String>,

    /// The waiting fault's message.
    pub fault_message: Option<String>,

    /// A function that only throws, reached by a frameless function: what the first caller with a
    /// frame runs (in a frame of its own) to get the exception it throws. Null when there is none.
    pub pending_throw: *mut ForgeCallee,

    /// The words `pending_throw` is called with.
    pub pending_arguments: Option<Vec<u64>>,

    /// How deep recursive frameless functions are, for the same limit Forge keeps.
    pub depth: i32,
}

static STATICS: ForgeGlobal<ForgeCompiledStatics> = ForgeGlobal::new(|| ForgeCompiledStatics {
    fault_type: None,
    fault_message: None,
    pending_throw: std::ptr::null_mut(),
    pending_arguments: None,
    depth: 0,
});

impl ForgeCompiled {
    // What FaultType says while a throw waits to be made
    const PENDING: &'static str = "\u{0001}pending throw";

    /// The static fields (`FaultType`, `FaultMessage`, `PendingThrow`, `PendingArguments`, `Depth`).
    pub fn state() -> *mut ForgeCompiledStatics {
        STATICS.get()
    }

    /// The size of one instruction, for the generated code's arithmetic on them.
    pub fn instruction_size() -> i32 {
        std::mem::size_of::<ForgeInstruction>() as i32
    }

    /// Attaches a script's compiled functions, all of them or none.
    ///
    /// `script` the script, made by `ASLScript.Forge` from the source that code was generated from; `functions` each
    /// function's place in the script's bytecode; `fingerprints` the lowering each was written from; `bodies` the
    /// compiled functions.
    ///
    /// Whether they were attached: false, and nothing attached, when any one no longer matches
    /// (compiled functions call each other directly, so one stale one would be wrong for all).
    pub fn attach_all(script: &dyn ASLScript, functions: &[i32], fingerprints: &[u64], bodies: &[ForgeCompiledCode]) -> bool {
        let Some(forge) = script.as_any().downcast_ref::<ForgeScript>() else {
            return false;
        };

        if functions.len() != fingerprints.len() || functions.len() != bodies.len() {
            return false;
        }

        let mut callees = vec![std::ptr::null_mut::<ForgeCallee>(); functions.len()];
        for i in 0..functions.len() {
            if functions[i] as u32 >= script.module().functions.len() as u32 {
                return false;
            }

            let function = script.module().functions[functions[i] as usize].clone();
            let mut reason = None;
            let callee = forge.lowered().prepare(&function, &mut reason);
            if callee.is_null() || unsafe { Self::fingerprint(callee, forge.lowered().count_of(&function)) } != fingerprints[i] {
                return false;
            }

            callees[i] = callee;
        }

        for i in 0..callees.len() {
            unsafe { (*callees[i]).compiled = Some(bodies[i]) };
        }

        true
    }

    /// A function's instructions in a script, for compiled code that reads what they carry
    /// (a static's address).
    pub fn code_of(script: &dyn ASLScript, function: i32) -> *mut ForgeInstruction {
        let callee = Self::callee_of(script, function) as *mut ForgeCallee;
        if callee.is_null() {
            std::ptr::null_mut()
        } else {
            unsafe { (*callee).code }
        }
    }

    /// A function's descriptor in a script: what a virtual call's table holds for it.
    pub fn callee_of(script: &dyn ASLScript, function: i32) -> *mut u8 {
        match script.as_any().downcast_ref::<ForgeScript>() {
            Some(forge) => {
                let mut reason = None;
                forge.lowered().prepare(&script.module().functions[function as usize], &mut reason) as *mut u8
            }
            None => std::ptr::null_mut(),
        }
    }

    /// The function a virtual call runs for an object of this class (null for none).
    #[inline(always)]
    pub unsafe fn target(ip: *mut ForgeInstruction, r#type: i64) -> *mut u8 {
        let site = (*ip).table as *mut ForgeCallSite;
        if (r#type as u64) < (*site).target_count as u64 {
            *(*site).targets.add(r#type as usize) as *mut u8
        } else {
            std::ptr::null_mut()
        }
    }

    /// A virtual call's frame, set up for the callee its table gave (as [`enter`](ForgeCompiled::enter) does
    /// for a direct one); null when the stack is too deep.
    #[inline(always)]
    pub unsafe fn enter_with(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u8, code: &mut *mut ForgeInstruction) -> *mut u64 {
        let site = (*ip).table as *mut ForgeCallSite;
        let callee = target as *mut ForgeCallee;
        Self::frame_for(site, callee, f, code)
    }

    /// A function's constants in a script (a string constant's address differs per run).
    pub fn constants_of(script: &dyn ASLScript, function: i32) -> *mut u64 {
        let callee = Self::callee_of(script, function) as *mut ForgeCallee;
        if callee.is_null() {
            std::ptr::null_mut()
        } else {
            unsafe { (*callee).constants }
        }
    }

    /// A frameless function's fault: recorded, for its caller to raise.
    pub fn fault(r#type: &str, message: &str) {
        unsafe {
            let s = STATICS.get();
            (*s).fault_type = Some(r#type.to_string());
            (*s).fault_message = Some(message.to_string());
        }
    }

    /// A recursive frameless function going one deeper: false (and a fault recorded) past the
    /// limit Forge keeps, or when the native stack is running out.
    #[inline(always)]
    pub fn deeper() -> bool {
        unsafe {
            let s = STATICS.get();
            (*s).depth += 1;
            if (*s).depth > ForgeStack::MOST_DEPTH || !ForgeStack::sufficient_execution_stack() {
                (*s).depth -= 1;
                Self::fault("System.StackOverflowException", "calls nested too deep");
                return false;
            }
        }

        true
    }

    /// A frameless function reaching a call to a function that only throws (a throw helper, as
    /// the library's collections keep their bounds checks small with): the call waits, as a fault does,
    /// for the first caller with a frame to make it.
    pub fn throw_later(callee: *mut u8, arguments: Vec<u64>) {
        unsafe {
            let s = STATICS.get();
            (*s).pending_throw = callee as *mut ForgeCallee;
            (*s).pending_arguments = Some(arguments);
            (*s).fault_type = Some(Self::PENDING.to_string());
            (*s).fault_message = None;
        }
    }

    /// The waiting fault raised at a frame's instruction: to its catch, or out of the frame.
    pub unsafe fn raise_fault(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let s = STATICS.get();
        if !(*s).pending_throw.is_null() && (*s).fault_type.as_deref() == Some(Self::PENDING) {
            return ForgeExceptions::throw(ip, f, Self::make_pending(f));
        }

        let r#type = (*s).fault_type.take().unwrap_or_else(|| "System.Exception".to_string());
        let message = (*s).fault_message.clone().unwrap_or_default();
        ForgeExceptions::raise(ip, f, &r#type, &message)
    }

    /// The waiting fault raised in a frame with nowhere to catch it: the frame ends with it.
    pub unsafe fn raise_out(f: *mut u64) {
        let s = STATICS.get();
        if !(*s).pending_throw.is_null() && (*s).fault_type.as_deref() == Some(Self::PENDING) {
            *f.add(1) = Self::make_pending(f) as u64;
            return;
        }

        let r#type = (*s).fault_type.take().unwrap_or_else(|| "System.Exception".to_string());
        let message = (*s).fault_message.clone().unwrap_or_default();
        *f.add(1) = ForgeExceptions::make(f, &r#type, &message) as u64;
    }

    /// The words "index 7 is outside an array of 3", as Forge says them.
    pub fn outside(index: i64, length: i64) -> String {
        ForgeExceptions::outside(index, length, "an array")
    }

    /// Runs one instruction with Forge's own handler; the instruction to go on with.
    #[inline(always)]
    pub unsafe fn step(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ((*ip).handler)(ip, f)
    }

    /// A new object: its words (header counted) and its class's id.
    #[inline(always)]
    pub unsafe fn allocate(f: *mut u64, words: i32, class_id: i32) -> u64 {
        Sweeper::allocate(f, words as i64, Sweeper::header(Sweeper::KIND_OBJECT, class_id as u64)) as u64
    }

    /// A direct call's frame, set up as Forge's call sets it up (its arguments copied in), and the
    /// callee's code; null when the stack is too deep (the call is then left to Forge, which raises).
    #[inline(always)]
    pub unsafe fn enter(ip: *mut ForgeInstruction, f: *mut u64, code: &mut *mut ForgeInstruction) -> *mut u64 {
        let site = (*ip).table as *mut ForgeCallSite;
        let callee = (*site).callee;
        Self::frame_for(site, callee, f, code)
    }

    /// A direct call's frame gone: one call less deep.
    #[inline(always)]
    pub unsafe fn leave(f: *mut u64) {
        (*(*f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext)).depth -= 1;
    }

    /// What a call threw, thrown on from the calling instruction; where to go on.
    pub unsafe fn thrown(ip: *mut ForgeInstruction, f: *mut u64, g: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::throw(ip, f, *g.add(1) as *mut u64)
    }

    /// A quotient as Forge divides (the divisor already known not to be zero).
    #[inline(always)]
    pub fn div(a: i64, b: i64) -> i64 {
        if a == i64::MIN && b == -1 {
            a
        } else {
            a / b
        }
    }

    /// A remainder as Forge takes one (the divisor already known not to be zero).
    #[inline(always)]
    pub fn rem(a: i64, b: i64) -> i64 {
        if a == i64::MIN && b == -1 {
            0
        } else {
            a % b
        }
    }

    /// A real to an integer, truncated and wrapped; nothing for NaN or infinity.
    #[inline(always)]
    pub fn real_to_int(real: f64) -> i64 {
        IntegerConversion::from_real(real)
    }

    /// What a function's lowering looks like, as far as compiled code depends on it: how many
    /// instructions, their operand words, and where each one goes.
    pub(crate) unsafe fn fingerprint(callee: *mut ForgeCallee, count: i32) -> u64 {
        let mut hash: u64 = 14695981039346656037;
        let mut mix = |value: i64| {
            hash = (hash ^ value as u64).wrapping_mul(1099511628211);
        };

        let code = (*callee).code;
        mix(count as i64);
        mix((*callee).frame_words as i64);
        for i in 0..count as usize {
            let ip = code.add(i);
            mix((*ip).a as i64);
            mix((*ip).b as i64);
            mix((*ip).c as i64);
            mix(if (*ip).taken.is_null() { -1 } else { (*ip).taken.offset_from(code) as i64 });
            mix(if (*ip).not_taken.is_null() { -1 } else { (*ip).not_taken.offset_from(code) as i64 });
        }

        for i in 0..(*callee).constant_count {
            mix(((*callee).constants_at + i) as i64);
        }

        hash
    }

    // The waiting throw made: the function run in a frame after this one, and what it threw
    unsafe fn make_pending(f: *mut u64) -> *mut u64 {
        let s = STATICS.get();
        let callee = (*s).pending_throw;
        let arguments = (*s).pending_arguments.take().unwrap_or_default();
        (*s).pending_throw = std::ptr::null_mut();
        (*s).fault_type = None;
        let g = f.add((*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).frame_words as usize);
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        (*context).depth += 1;
        if (*context).depth > ForgeStack::MOST_DEPTH
            || g.add((*callee).frame_words as usize) > (*context).end
            || !ForgeStack::sufficient_execution_stack()
        {
            (*context).depth -= 1;
            return ForgeExceptions::make(f, "System.StackOverflowException", "calls nested too deep");
        }

        ForgeStack::enter(callee, g);
        *g.add(ForgeStack::CONTEXT_WORD) = context as u64;
        let mut i = 0;
        while i < arguments.len() && (i as i32) < (*callee).parameters {
            *g.add(ForgeStack::FIRST_PARAMETER as usize + i) = arguments[i];
            i += 1;
        }

        ForgeStack::run(callee, g);
        (*context).depth -= 1;
        if *g.add(1) != 0 {
            *g.add(1) as *mut u64
        } else {
            ForgeExceptions::make(f, "System.InvalidOperationException", "a function that only throws returned")
        }
    }

    // What Enter and EnterWith share in the C#, written out twice there: the callee's frame after the caller's
    #[inline(always)]
    unsafe fn frame_for(site: *mut ForgeCallSite, callee: *mut ForgeCallee, f: *mut u64, code: &mut *mut ForgeInstruction) -> *mut u64 {
        let g = f.add((*site).caller_frame_words as usize);
        let context = *f.add(ForgeStack::CONTEXT_WORD) as *mut ForgeContext;
        *code = (*callee).code;
        (*context).depth += 1;
        if (*context).depth > ForgeStack::MOST_DEPTH
            || g.add((*callee).frame_words as usize) > (*context).end
            || !ForgeStack::sufficient_execution_stack()
        {
            (*context).depth -= 1;
            return std::ptr::null_mut();
        }

        ForgeStack::enter(callee, g);
        *g.add(ForgeStack::CONTEXT_WORD) = context as u64;
        let arguments = ForgeCallSite::arguments(site);
        for i in 0..(*site).argument_count as usize {
            *g.add(ForgeStack::FIRST_PARAMETER as usize + i) = *f.add(*arguments.add(i) as usize);
        }

        g
    }
}
