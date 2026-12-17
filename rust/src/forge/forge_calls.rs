//! The C# exceptions that leave a call into Forge — a limit (`ASLLimitException`), what a drained microtask's loop
//! throws (`ASLException`), a stack the host has no room on (`InsufficientExecutionStackException`) — unwind as Rust
//! panics carrying them (`std::panic::resume_unwind`, so no panic hook prints it, an `ASLException` as an `ASLExceptionUnwinding`), as they unwind through the host's own frames in the C#. The host's
//! entry points (`ForgeScript`, `ForgeInstance`, `ForgeScriptContext`) catch them with [`ForgeCalls::catching`] and
//! answer with a `Result`.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use crate::forge::forge_event_loop::ForgeEventLoop;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_gate::ForgeGate;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::{ForgeCallee, ForgeContext, ForgeStack};
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_structs::ForgeStructs;
use crate::scripting::asl_exception::{ASLException, ASLExceptionUnwinding, ASLLimitException};

/// Calls into Forge from the host: from a host program, or from a host function a script called.
///
/// The frame goes where the stack is free: at the bottom when no script is running, or right after
/// the frame waiting on the host when one is (a host function calling back into the script), so a call
/// from the host nests like a call from script and the collector walks one stack either way.
pub struct ForgeCalls;

/// What a call from the host with no room left on its stack panics with (the C# `InsufficientExecutionStackException`).
#[derive(Debug, Clone)]
pub struct InsufficientExecutionStack(pub String);

impl ForgeCalls {
    /// Runs a function with its arguments' words; what it threw, or null.
    pub fn invoke(callee: *mut ForgeCallee, arguments: &[u64], result: &mut u64) -> *mut u64 {
        let outermost = ForgeStack::calling().is_null();
        let _gate = ForgeGate::enter();
        let thrown = unsafe { Self::run(callee, arguments, result, outermost) };

        // A struct comes out as a copy of its own, which says what it is
        unsafe {
            if (*callee).returns_struct != 0 && thrown.is_null() && *result != 0 {
                *result = ForgeStructs::boxed(ForgeStack::calling(), *result as *mut u64, (*callee).returns_struct) as u64;
            }
        }

        // The call is over: what it queued (a promise's reactions, an async function going on) runs
        // now, before the host hears back. What the call gave back is held while they run, since they
        // can collect.
        let owner = unsafe { (*callee).owner };
        if outermost && ForgeEventLoop::waiting(owner) {
            let mut held = 0;
            if !thrown.is_null() {
                ForgeTemporaries::hold(thrown);
                held += 1;
            }

            if unsafe { (*callee).returns } == ForgeCallee::RETURNS_REFERENCE && *result != 0 {
                ForgeTemporaries::hold(*result as *mut u64);
                held += 1;
            }

            let drained = catch_unwind(AssertUnwindSafe(|| ForgeEventLoop::drain(owner)));
            ForgeTemporaries::release(held);
            if let Err(payload) = drained {
                resume_unwind(payload);
            }
        }

        thrown
    }

    /// A delegate's callee and its arguments' words: a carried target goes first.
    pub unsafe fn through(made: *mut u64, arguments: &[u64], words: &mut Vec<u64>) -> *mut ForgeCallee {
        let callee = *made.add(2) as *mut ForgeCallee;
        let carried = *made.add(1) != 0;
        words.clear();
        if carried {
            words.push(*made.add(1));
        }

        words.extend_from_slice(arguments);
        callee
    }

    /// Runs what calls into Forge, answering with what a call threw at the host: a limit, or a script's exception
    /// (what the C# host code catches as `ASLException`). Anything else goes on unwinding.
    pub fn catching<T>(work: impl FnOnce() -> T) -> Result<T, ASLException> {
        match catch_unwind(AssertUnwindSafe(work)) {
            Ok(done) => Ok(done),
            Err(payload) => {
                let payload = match payload.downcast::<ASLExceptionUnwinding>() {
                    Ok(exception) => return Err(exception.0),
                    Err(payload) => payload,
                };

                match payload.downcast::<ASLLimitException>() {
                    Ok(limit) => Err((*limit).into()),
                    Err(payload) => resume_unwind(payload),
                }
            }
        }
    }

    unsafe fn run(callee: *mut ForgeCallee, arguments: &[u64], result: &mut u64, outermost: bool) -> *mut u64 {
        *result = 0;
        let f = ForgeStack::free();
        let context = ForgeStack::context();

        // What the host held before the run (the arguments it made) stays held after a stop: only what the frames
        // held since is let go of
        let kept = ForgeTemporaries::all().len();
        if outermost {
            (*context).depth = 0;
            ForgeLimits::start(context, (*callee).owner);
        }

        // A call from the host with nothing running has the whole host stack; one from a host function the script
        // called is nested in it, and asks
        (*context).depth += 1;
        if (*context).depth > ForgeStack::MOST_DEPTH
            || f.offset((*callee).frame_words as isize) > (*context).end
            || (!outermost && !ForgeStack::sufficient_execution_stack())
        {
            (*context).depth -= 1;
            if !outermost {
                return ForgeExceptions::make(ForgeStack::calling(), "System.StackOverflowException", "calls nested too deep");
            }

            std::panic::resume_unwind(Box::new(InsufficientExecutionStack("calls nested too deep".to_string())));
        }

        ForgeStack::enter(callee, f);
        *f.add(ForgeStack::CONTEXT_WORD) = context as u64;
        for i in 0..(*callee).parameters as usize {
            *f.add(ForgeStack::FIRST_PARAMETER as usize + i) = if i < arguments.len() { arguments[i] } else { 0 };
        }

        let ran = catch_unwind(AssertUnwindSafe(|| ForgeStack::run(callee, f)));
        if let Err(payload) = ran {
            if outermost && payload.is::<ASLLimitException>() {
                // Stopped by a limit, from however deep: what the frames in between were holding is let go
                // here, where the run began, so the next call starts clean
                Self::abandon(context, kept);
            }

            resume_unwind(payload);
        }

        (*context).depth -= 1;
        *result = *f;
        *f.add(1) as *mut u64
    }

    // Forge's state after a stop: no frames, nothing held since the run began, no host call open
    unsafe fn abandon(context: *mut ForgeContext, kept: usize) {
        (*context).depth = 0;
        ForgeTemporaries::truncate(kept);
        ForgeStack::set_calling(std::ptr::null_mut());
    }
}
