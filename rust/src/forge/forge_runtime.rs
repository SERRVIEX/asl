//! # How Forge is built (read this first: `forge_library*` and `forge_json_objects` build on it)
//!
//! Forge is native memory in the C# too, and it stays native memory here: it is unsafe Rust over
//! raw pointers, one to one with the C# `unsafe` code, not a redesign over `Rc`.
//!
//! * **A value is a word**: `u64`. A number is its bits (an int sign-extended to 64 bits, a real its
//!   `f64` bits, a float the bits of the double it widens to), a flag 0 or 1, a reference the address of
//!   a heap block as `u64` (`*mut u64`), null 0. `ulong*` is `*mut u64`, `long*` is `*mut i64`.
//! * **A heap block** is made by [`Sweeper::allocate`](crate::forge::sweeper::Sweeper::allocate): its
//!   header word (`Sweeper::header(kind, info)`: an object's class id, an array's element info, a
//!   string's code-point count...), then its words. Strings are UTF-16 units (`&[u16]`, see
//!   `ForgeStrings`), arrays `[header][length][elements]`, boxes `[header][value]`, delegates
//!   `[header][target][callee]`, host objects `[header][slot]` (`ForgeForeign`).
//! * **A handler** is [`ForgeHandler`](crate::forge::forge_instruction::ForgeHandler),
//!   `unsafe fn(*mut ForgeInstruction, *mut u64) -> *mut ForgeInstruction`: the instruction (`ip`) and the
//!   frame (`f`); it reads `f[ip.b]`, writes `f[ip.a]` and answers `ip.add(1)`, a branch target, or null.
//!   A fault is `ForgeExceptions::raise(ip, f, "System.X", message)`.
//! * **What is held between two allocations** is pushed on `ForgeTemporaries::hold` and released after.
//! * **A C# static class** is a unit struct with associated functions (`Sweeper::allocate`,
//!   `ForgeStrings::make`); its static fields live in one [`ForgeGlobal`] per class (the C# statics are
//!   one per process and guarded by `ForgeGate`), its `[ThreadStatic]` ones in `thread_local!` cells.
//! * **Generic handlers over struct type arguments** (`ForgeOps.Int<AddI, Whole>`) are generic Rust
//!   functions over traits with associated functions (`ForgeOps::int::<AddI, Whole>`), monomorphized
//!   the same way.
//! * **A limit** (time, memory, the host's cancel) is the C# `ASLLimitException` thrown straight out of
//!   the handlers: here a panic carrying the `ASLLimitException` (`std::panic::resume_unwind`, so no panic hook prints it), caught where
//!   the C# catches it (`ForgeCalls::run`) with `catch_unwind`. Nothing else in Forge panics on purpose.
//! * **Classes of the other modules** (`TypeSymbol`, `MethodSymbol`, `BytecodeFunction`...) are held as
//!   `Rc<T>`; a C# dictionary keyed by one of them is keyed by its address ([`bridge::key`]). Where the C#
//!   tests a class hierarchy (`type is ArrayType array`), the test goes through [`bridge`], one place to
//!   change if those modules shape their hierarchies differently.

use std::cell::{Cell, UnsafeCell};

use crate::forge::forge_instruction::ForgeInstruction;

/// One C# static class's static fields, made the first time they are needed.
///
/// Forge's statics are one per process, as in the C#, and touched by one thread at a time (`ForgeGate`):
/// [`get`](ForgeGlobal::get) hands out a raw pointer, read and written through as `(*s).field`, so no
/// long-lived `&mut` is ever made while a call reenters the same class.
pub struct ForgeGlobal<T> {
    cell: UnsafeCell<Option<T>>,
    make: fn() -> T,

    // Made once even when two threads ask first at the same time (two scripts, each on its own thread)
    made: std::sync::Once,
}

unsafe impl<T> Sync for ForgeGlobal<T> {}

impl<T> ForgeGlobal<T> {
    /// The statics, made by `make` on first use.
    pub const fn new(make: fn() -> T) -> ForgeGlobal<T> {
        ForgeGlobal { cell: UnsafeCell::new(None), make, made: std::sync::Once::new() }
    }

    /// Where the statics are.
    #[inline]
    pub fn get(&self) -> *mut T {
        unsafe {
            let slot = self.cell.get();
            if !self.made.is_completed() {
                self.made.call_once(|| *slot = Some((self.make)()));
            }

            match &mut *slot {
                Some(made) => made as *mut T,
                None => std::hint::unreachable_unchecked(),
            }
        }
    }
}

/// The code compiled ahead of time for a function (`ForgeCompiled`): given its instructions and its frame.
pub type ForgeCompiledCode = unsafe fn(*mut ForgeInstruction, *mut u64);

/// What a call needs to know about the function it calls: its code and the shape of its frame.
///
/// Native memory, made before the function's body is lowered, so a function that calls itself (or one
/// that calls back into it) can point at it while it is still being filled in.
#[repr(C)]
pub struct ForgeCallee {
    pub code: *mut ForgeInstruction,
    pub constants: *mut u64,
    pub frame_words: i32,
    pub parameters: i32,
    pub locals_at: i32,
    pub locals: i32,
    pub constants_at: i32,
    pub constant_count: i32,

    /// The frame words that only ever hold a float, one after another.
    pub floats_at: i32,
    pub floats: i32,

    /// The frame words that hold references: what the collector follows, and what a call clears
    /// first (past the parameters) so it never follows what an earlier frame left there.
    pub reference_words: *mut i32,
    pub reference_count: i32,

    /// The first of [`reference_words`](ForgeCallee::reference_words) (they are in order) past the
    /// parameters: from it on, what a call clears.
    pub cleared_references_from: i32,

    /// The module it belongs to (ForgeModule.Id): whose classes a fault in it is made of.
    pub module: i32,

    /// What it gives back: nothing, a number, a real or a reference (the Returns constants).
    pub returns: i32,

    /// The class of the plain struct it gives back, whose pointer alone does not say it; 0 for anything else.
    pub returns_struct: i32,

    /// Its code compiled ahead of time to host code (`ForgeCompiled`), run in place of the
    /// instructions when set; given the instructions and the frame.
    pub compiled: Option<ForgeCompiledCode>,

    /// The same code with its arguments and result passed as a host function's are (`ForgeCompiled`), what compiled code
    /// calls: `unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64, i64...) -> i64`, or null.
    pub direct: *const (),

    /// The script (owner, ForgeLimits) whose module this function was lowered in: what it
    /// allocates counts against that one.
    pub owner: i32,

    /// Its number among every function of the process: what a call site is written to call (ForgeAOT).
    pub number: u32,
}

impl ForgeCallee {
    pub const RETURNS_NOTHING: i32 = 0;
    pub const RETURNS_NUMBER: i32 = 1;
    pub const RETURNS_REAL: i32 = 2;
    pub const RETURNS_REFERENCE: i32 = 3;
}

/// One call: whom it calls, where the caller's frame ends, and which words are the arguments.
///
/// The argument word numbers follow the header in the same block ([`arguments`](ForgeCallSite::arguments)).
#[repr(C)]
pub struct ForgeCallSite {
    /// The callee of a direct call; null for a virtual one, which looks it up in `targets`.
    pub callee: *mut ForgeCallee,

    /// A virtual call's callee for each receiver type id; null where the type has none.
    pub targets: *mut *mut ForgeCallee,
    pub target_count: i32,
    pub caller_frame_words: i32,
    pub argument_count: i32,

    /// The method's name (ForgeExceptions.Name), for "was called on a null".
    pub name: i32,
}

impl ForgeCallSite {
    #[inline]
    pub unsafe fn arguments(site: *mut ForgeCallSite) -> *mut i32 {
        site.add(1) as *mut i32
    }
}

/// What every frame of one run shares: where the stack ends, and how deep the calls are.
///
/// Reached through frame word 2, which each call copies from its caller's: a load, where a thread
/// static is a call into the runtime on some platforms.
#[repr(C)]
pub struct ForgeContext {
    pub end: *mut u64,
    pub depth: i32,

    /// Ticks left before the clock and the host's cancel are looked at (ForgeLimits).
    pub countdown: i32,

    /// When the call from the host that is running must stop by (a Stopwatch timestamp), or 0.
    pub deadline: i64,

    /// The owner whose call from the host is running: whose time limit the deadline is.
    pub owner: i32,

    /// What a function compiled code called threw, until its caller takes it: null when it returned.
    pub threw: *mut u64,

    /// How far down the host's stack is known to have room for compiled code to call (ForgeCompiled): looked at again
    /// below it.
    pub room_to: usize,
}

thread_local! {
    static BASE: Cell<*mut u64> = const { Cell::new(std::ptr::null_mut()) };
    static CONTEXT: Cell<*mut ForgeContext> = const { Cell::new(std::ptr::null_mut()) };
    static CALLING: Cell<*mut u64> = const { Cell::new(std::ptr::null_mut()) };

    // Where this thread's native stack was first seen by Forge, and how far below it calls may go: the
    // host's RuntimeHelpers.TryEnsureSufficientExecutionStack, which Rust has not
    static STACK_TOP: Cell<usize> = const { Cell::new(0) };

    // The lowest address of this thread's stack, as the platform says it (0 when it does not; MAX before it is asked)
    static STACK_LOW: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Where the thread's stack ends, from the platform (what .NET's `TryEnsureSufficientExecutionStack` reads).
mod native_stack {
    #[cfg(windows)]
    pub fn low() -> Option<usize> {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
        }
        let (mut low, mut high) = (0usize, 0usize);
        unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
        // The guard pages at the bottom are not room
        (low != 0).then_some(low + 64 * 1024)
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn low() -> Option<usize> {
        // pthread_attr_t is at most 64 bytes on the targets Rust supports
        extern "C" {
            fn pthread_self() -> usize;
            fn pthread_getattr_np(thread: usize, attr: *mut [u64; 16]) -> i32;
            fn pthread_attr_getstack(attr: *const [u64; 16], addr: *mut *mut u8, size: *mut usize) -> i32;
            fn pthread_attr_destroy(attr: *mut [u64; 16]) -> i32;
        }
        unsafe {
            let mut attr = [0u64; 16];
            if pthread_getattr_np(pthread_self(), &mut attr) != 0 {
                return None;
            }
            let mut addr: *mut u8 = std::ptr::null_mut();
            let mut size = 0usize;
            let got = pthread_attr_getstack(&attr, &mut addr, &mut size);
            pthread_attr_destroy(&mut attr);
            (got == 0 && !addr.is_null()).then_some(addr as usize + 64 * 1024)
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn low() -> Option<usize> {
        extern "C" {
            fn pthread_self() -> usize;
            fn pthread_get_stackaddr_np(thread: usize) -> *mut u8;
            fn pthread_get_stacksize_np(thread: usize) -> usize;
        }
        unsafe {
            let me = pthread_self();
            let top = pthread_get_stackaddr_np(me) as usize;
            let size = pthread_get_stacksize_np(me);
            (top > size).then_some(top - size + 64 * 1024)
        }
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")))]
    pub fn low() -> Option<usize> {
        None
    }
}

/// The stack frames live on: one native block per thread, a callee's frame right after its caller's.
pub struct ForgeStack;

impl ForgeStack {
    /// Words in a thread's stack: 8 MB.
    pub const WORDS: i32 = 1 << 20;

    /// Words kept past `ForgeContext::end`, for the frame a function without one is given when it faults.
    pub const SPARE: usize = 1024;

    /// How deep calls may nest before the call is handed to the interpreter (the host's stack is
    /// also checked as calls go deeper, ForgeOps.Enter).
    pub const MOST_DEPTH: i32 = 100000;

    /// The frame word that holds the run's [`ForgeContext`].
    pub const CONTEXT_WORD: usize = 2;

    /// The frame word that holds the function's [`ForgeCallee`], for the collector.
    pub const CALLEE_WORD: usize = 3;

    /// The frame word that holds the exception a catch in this frame caught (a landing pad
    /// reads it, a rethrow throws it on).
    pub const EXCEPTION_WORD: usize = 4;

    /// The first parameter's word.
    pub const FIRST_PARAMETER: i32 = 5;

    // How much of the host's stack Forge's nested calls may use below where it first ran on a thread, where the
    // platform does not say where the stack ends
    const HOST_STACK_BUDGET: usize = 768 * 1024;

    // How much of the thread's stack is kept free below the deepest call (.NET keeps 128 KB on 64-bit; a debug
    // build's frames are larger)
    const STACK_MARGIN: usize = if cfg!(debug_assertions) { 512 * 1024 } else { 192 * 1024 };

    /// The frame that called out to the host (a host function) and is waiting for it, or null when no
    /// script is running: what the host allocating on Sweeper walks the stack from, and what a call back
    /// into a script starts after.
    #[inline]
    pub fn calling() -> *mut u64 {
        CALLING.with(|c| c.get())
    }

    /// Sets [`calling`](ForgeStack::calling).
    #[inline]
    pub fn set_calling(value: *mut u64) {
        CALLING.with(|c| c.set(value));
    }

    /// Where a call made from the host puts its frame: after the frame waiting on the host, else at the bottom.
    pub fn free() -> *mut u64 {
        let calling = ForgeStack::calling();
        if calling.is_null() {
            ForgeStack::base()
        } else {
            unsafe {
                let callee = *calling.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee;
                calling.add((*callee).frame_words as usize)
            }
        }
    }

    /// This thread's stack, made the first time it is needed.
    pub fn base() -> *mut u64 {
        let base = BASE.with(|b| b.get());
        if !base.is_null() {
            return base;
        }

        unsafe {
            let words = std::alloc::Layout::from_size_align(ForgeStack::WORDS as usize * 8, 64).unwrap();
            let made = std::alloc::alloc_zeroed(words) as *mut u64;
            let shape = std::alloc::Layout::from_size_align(std::mem::size_of::<ForgeContext>(), 64).unwrap();
            let context = std::alloc::alloc_zeroed(shape) as *mut ForgeContext;
            (*context).end = made.add(ForgeStack::WORDS as usize - ForgeStack::SPARE);
            (*context).room_to = usize::MAX;
            BASE.with(|b| b.set(made));
            CONTEXT.with(|c| c.set(context));
            made
        }
    }

    /// This thread's context (after [`base`](ForgeStack::base)).
    #[inline]
    pub fn context() -> *mut ForgeContext {
        CONTEXT.with(|c| c.get())
    }

    /// Whether the host's own stack has room for a call deeper (the C# host's
    /// `RuntimeHelpers.TryEnsureSufficientExecutionStack`): Forge's calls nest on it, a handler calling the
    /// callee's code.
    ///
    /// Where the platform says where the thread's stack ends (Windows, Linux, Android, macOS, iOS), the room
    /// left to it is what is asked, as .NET asks; elsewhere, how far below where Forge first ran on the thread.
    #[inline]
    pub fn sufficient_execution_stack() -> bool {
        let here = 0u8;
        let at = &here as *const u8 as usize;
        let low = STACK_LOW.with(|low| {
            if low.get() == usize::MAX {
                low.set(native_stack::low().unwrap_or(0));
            }
            low.get()
        });
        if low != 0 {
            return at > low && at - low > ForgeStack::STACK_MARGIN;
        }

        STACK_TOP.with(|top| {
            if top.get() == 0 || at > top.get() {
                top.set(at);
            }

            top.get() - at < ForgeStack::HOST_STACK_BUDGET
        })
    }

    /// Sets up a frame for a function: result and fault words, zeroed locals, constants.
    ///
    /// Registers are not cleared: the bytecode writes every one before it reads it.
    #[inline(always)]
    pub unsafe fn enter(callee: *mut ForgeCallee, frame: *mut u64) {
        *frame = 0;
        *frame.add(1) = 0;
        *frame.add(ForgeStack::CALLEE_WORD) = callee as u64;
        *frame.add(ForgeStack::EXCEPTION_WORD) = 0;

        // Each bound read once: the frame's stores could alias the callee as far as the host's compiler
        // knows, so a bound in the loop's test is read again every time round
        let locals = frame.add((*callee).locals_at as usize);
        let mut count = (*callee).locals;
        for i in 0..count as usize {
            *locals.add(i) = 0;
        }

        // Registers are written before they are read, but the collector reads every reference word
        let words = (*callee).reference_words;
        count = (*callee).reference_count;
        for i in (*callee).cleared_references_from..count {
            *frame.add(*words.add(i as usize) as usize) = 0;
        }

        let constants = frame.add((*callee).constants_at as usize);
        let from = (*callee).constants;
        count = (*callee).constant_count;
        for i in 0..count as usize {
            *constants.add(i) = *from.add(i);
        }
    }

    /// Runs a function's code in a frame already set up.
    #[inline(always)]
    pub unsafe fn run(callee: *mut ForgeCallee, frame: *mut u64) {
        #[cfg(feature = "profile")]
        {
            crate::forge::forge_profile::ForgeProfile::enter(callee);
            Self::go(callee, frame);
            crate::forge::forge_profile::ForgeProfile::leave();
        }
        #[cfg(not(feature = "profile"))]
        Self::go(callee, frame);
    }

    #[inline(always)]
    unsafe fn go(callee: *mut ForgeCallee, frame: *mut u64) {
        if let Some(compiled) = (*callee).compiled {
            compiled((*callee).code, frame);
            return;
        }

        let mut ip = (*callee).code;
        while !ip.is_null() {
            ip = ((*ip).handler)(ip, frame);
        }
    }
}

/// Where Forge meets the other modules' class hierarchies: every C# `x is SomeType y` test on a type or a
/// symbol, and every `Members.OfType<T>()`, goes through here.
///
/// The semantics module shapes `ASLType` as an enum of its C# subclasses (`ASLType::Array(ArrayType)`...)
/// and `Symbol` as an enum of its symbol classes, each held as `Rc`; if it shapes them otherwise, these
/// are the functions to change.
pub mod bridge {
    use std::rc::Rc;

    use crate::semantics::r#type::{AggregateType, ASLType, ArrayType, LiteralType, NullableType, PrimitiveType, UnionType};
    use crate::semantics::symbol::{EnumMemberSymbol, FieldSymbol, MethodSymbol, Symbol, TypeSymbol};

    /// What a dictionary keyed by a class's reference (C# reference equality) keys it by: its address.
    #[inline]
    pub fn key<T: ?Sized>(value: &Rc<T>) -> usize {
        Rc::as_ptr(value) as *const u8 as usize
    }

    /// `type is PrimitiveType p`.
    pub fn primitive(t: &ASLType) -> Option<PrimitiveType> {
        t.as_primitive()
    }

    /// `type is AggregateType a`.
    pub fn aggregate(t: &ASLType) -> Option<AggregateType> {
        t.as_aggregate()
    }

    /// `type is ArrayType a`.
    pub fn array(t: &ASLType) -> Option<ArrayType> {
        t.as_array()
    }

    /// `type is NullableType n`.
    pub fn nullable(t: &ASLType) -> Option<NullableType> {
        t.as_nullable()
    }

    /// `type is LiteralType l`.
    pub fn literal(t: &ASLType) -> Option<LiteralType> {
        t.as_literal()
    }

    /// `type is UnionType u`.
    pub fn union(t: &ASLType) -> Option<UnionType> {
        t.as_union()
    }

    /// A symbol that is a type (`ip.Symbol is TypeSymbol type`).
    pub fn type_symbol(s: Option<&Symbol>) -> Option<TypeSymbol> {
        s.and_then(|s| s.as_type()).cloned()
    }

    /// A symbol that is a method.
    pub fn method_symbol(s: Option<&Symbol>) -> Option<MethodSymbol> {
        s.and_then(|s| s.as_method()).cloned()
    }

    /// A symbol that is a field.
    pub fn field_symbol(s: Option<&Symbol>) -> Option<FieldSymbol> {
        s.and_then(|s| s.as_field()).cloned()
    }

    /// `type.Members.OfType<FieldSymbol>()`, in order.
    pub fn fields(type_: &TypeSymbol) -> Vec<FieldSymbol> {
        type_.members_ref().iter().filter_map(|m| m.as_field().cloned()).collect()
    }

    /// `type.Members.OfType<MethodSymbol>()`, in order.
    pub fn methods(type_: &TypeSymbol) -> Vec<MethodSymbol> {
        type_.members_ref().iter().filter_map(|m| m.as_method().cloned()).collect()
    }

    /// `type.Members.OfType<EnumMemberSymbol>()`, in order.
    pub fn enum_members(type_: &TypeSymbol) -> Vec<EnumMemberSymbol> {
        type_.members_ref().iter().filter_map(|m| m.as_enum_member().cloned()).collect()
    }

    /// A class's layout (`RuntimeLayout.Of(type)`): the one place Forge hands a class to the runtime's layouts.
    pub fn layout(t: &TypeSymbol) -> Rc<crate::runtime::runtime_layout::RuntimeLayout> {
        crate::runtime::runtime_layout::RuntimeLayout::of(t)
    }

    /// The word a field starts at in a class's objects (`RuntimeLayout.WordOf(type, field)`).
    pub fn field_word(t: &TypeSymbol, field: &FieldSymbol) -> i32 {
        crate::runtime::runtime_layout::RuntimeLayout::word_of(Some(t), field)
    }

    /// A class's field by name, through its bases (the first found, the most derived).
    pub fn field_named(t: &TypeSymbol, name: &str) -> Option<FieldSymbol> {
        let mut at = Some(t.clone());
        while let Some(t) = at {
            if let Some(f) = t.members_ref().iter().filter_map(|m| m.as_field()).find(|f| f.name() == name && !f.is_static()) {
                return Some(f.clone());
            }

            at = t.base_symbol();
        }

        None
    }

    /// A class's fields with where each sits in its objects, in index order (`RuntimeLayout.Indices`), bases first.
    pub fn indexed_fields(t: &TypeSymbol) -> Vec<(FieldSymbol, i32)> {
        let mut chain = Vec::new();
        let mut at = Some(t.clone());
        while let Some(t) = at {
            at = t.base_symbol();
            chain.push(t);
        }

        let mut found: Vec<(FieldSymbol, i32)> = Vec::new();
        for level in chain.iter().rev() {
            for field in level.members_ref().iter().filter_map(|m| m.as_field()) {
                if field.is_static() || found.iter().any(|(f, _)| f == field) {
                    continue;
                }

                let index = crate::runtime::runtime_layout::RuntimeLayout::index_of(Some(t), field);
                if index >= 0 {
                    found.push((field.clone(), index));
                }
            }
        }

        found.sort_by_key(|(_, index)| *index);
        found
    }

    /// The type a member is declared in (`member.Container is TypeSymbol owner`).
    pub fn container_type(container: Option<Symbol>) -> Option<TypeSymbol> {
        container.and_then(|c| c.as_type().cloned())
    }
}
