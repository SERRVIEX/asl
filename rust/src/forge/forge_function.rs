use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallee, ForgeStack};
use crate::forge::forge_strings::ForgeStrings;

/// A function lowered for Forge, ready to be called from the host.
///
/// Made by [`ForgeModule::compile`] (or `ForgeCompiler::compile` for one that calls
/// nothing). Its code, and the code of everything it calls, is native memory its module owns; it runs
/// on the thread's native stack, its frame first and each callee's right after its caller's.
///
/// A frame is word 0 for the result, word 1 the exception it throws out (if any), word 2 the run's shared
/// context, word 3 the function (for the collector), word 4 the exception a catch in it caught, then the
/// parameters, the locals, the registers, the constants, and one word results
/// nobody reads go to.
pub struct ForgeFunction {
    module: Rc<ForgeModule>,
    callee: *mut ForgeCallee,
    numbers_only: bool,
    takes_numbers: bool,
    instruction_count: i32,
    frame_word_count: i32,
    listing: String,
    failure: RefCell<Option<(String, String)>>,
    owns_module: Cell<bool>,
}

impl ForgeFunction {
    /// How many lowered instructions it has (its own, not its callees').
    pub fn instruction_count(&self) -> i32 {
        self.instruction_count
    }

    /// Eight-byte words reserved for each invocation, including locals and GC roots.
    pub fn frame_word_count(&self) -> i32 {
        self.frame_word_count
    }

    /// The lowered instructions, one a line: handler, frame words, branch targets.
    pub fn listing(&self) -> &str {
        &self.listing
    }

    /// Sets the listing (the C# `init`).
    pub fn set_listing(&mut self, value: String) {
        self.listing = value;
    }

    /// The exception the last run ended with, uncaught: its class and message (null when it
    /// returned). A message starting [`ForgeExceptions::UNSUPPORTED`] is something Forge
    /// does not run yet, not the program's own failure.
    pub fn failure(&self) -> Option<(String, String)> {
        self.failure.borrow().clone()
    }

    /// Whether disposing it disposes its module (it was lowered on its own).
    pub(crate) fn owns_module(&self) -> bool {
        self.owns_module.get()
    }

    /// Says whether disposing it disposes its module.
    pub(crate) fn set_owns_module(&self, value: bool) {
        self.owns_module.set(value);
    }

    pub(crate) fn new(module: Rc<ForgeModule>, callee: *mut ForgeCallee, instructions: i32, numbers_only: bool, takes_numbers: bool) -> ForgeFunction {
        ForgeFunction {
            takes_numbers,
            module,
            callee,
            numbers_only,
            instruction_count: instructions,
            frame_word_count: unsafe { (*callee).frame_words },
            listing: String::new(),
            failure: RefCell::new(None),
            owns_module: Cell::new(false),
        }
    }

    /// Runs it.
    ///
    /// `arguments` its arguments: integers as they are, reals as their bits. What it returned: an integer, or a
    /// real's bits.
    ///
    /// # Panics
    /// It ended with an exception nothing caught (the C# `InvalidOperationException`).
    pub fn run(&self, arguments: &[i64]) -> i64 {
        let mut result = 0;
        if self.try_run(arguments, &mut result) {
            return result;
        }

        let failure = self.failure();
        panic!(
            "{}: {}",
            failure.as_ref().map(|f| f.0.as_str()).unwrap_or(""),
            failure.as_ref().map(|f| f.1.as_str()).unwrap_or("")
        );
    }

    /// Runs it, unless it faults.
    ///
    /// `arguments` its arguments: integers as they are, reals as their bits; `result` what it returned: an
    /// integer, or a real's bits. False when it ended with an exception nothing caught ([`failure`](ForgeFunction::failure)), or takes or
    /// returns something other than numbers.
    pub fn try_run(&self, arguments: &[i64], result: &mut i64) -> bool {
        *result = 0;
        self.numbers_only && unsafe { (*self.callee).frame_words } <= ForgeStack::WORDS && self.run_with(arguments, result)
    }

    /// Runs a function that returns a string, and reads the string out.
    ///
    /// `arguments` its arguments: integers as they are, reals as their bits; `text` what it returned (null for
    /// none). False when it faulted.
    pub fn try_run_to_text(&self, arguments: &[i64], text: &mut Option<String>) -> bool {
        *text = None;
        if !self.takes_numbers || unsafe { (*self.callee).frame_words } > ForgeStack::WORDS {
            return false;
        }

        let mut result = 0;
        if !self.run_with(arguments, &mut result) {
            return false;
        }

        let made = result as *mut u64;
        *text = if made.is_null() { None } else { Some(String::from_utf16_lossy(unsafe { ForgeStrings::span(made) })) };
        true
    }

    pub fn dispose(&self) {
        if self.owns_module() {
            self.module.dispose();
        }
    }

    // The C#'s private Run(arguments, out result)
    fn run_with(&self, arguments: &[i64], result: &mut i64) -> bool {
        let words: Vec<u64> = arguments.iter().map(|&a| a as u64).collect();
        let mut produced = 0u64;
        let thrown = ForgeCalls::invoke(self.callee, &words, &mut produced);
        *result = produced as i64;
        if !thrown.is_null() {
            *self.failure.borrow_mut() = Some(unsafe { ForgeExceptions::describe(thrown) });
            return false;
        }

        *self.failure.borrow_mut() = None;
        true
    }
}
