/// What runs one lowered instruction: given the instruction and the frame, it answers with the
/// instruction to run next (the one after it, a branch target), or null to stop.
///
/// The C# `delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>`. Every Forge handler (ForgeOps,
/// ForgeStringOps, ForgeLibrary...) has this type; a handler that may be absent is
/// `Option<ForgeHandler>` (the same size: a null function pointer is `None`).
///
/// A handler is known by its address (what pairs with it, its ticking form, what compiled code writes for it), so each
/// is `#[inline(never)]`: the compiler would otherwise give a small one an address in every part of the program
/// that names it. What another handler runs as a step of its own is an `#[inline(always)]` body beside it.
pub type ForgeHandler = unsafe fn(*mut ForgeInstruction, *mut u64) -> *mut ForgeInstruction;

/// One lowered instruction: the code that runs it, where it goes next, and its operands.
///
/// Laid out in native memory, one after another in the order the blocks run, so the instruction that
/// follows is the next one in memory and a jump is a pointer. The handler is a function pointer: the
/// loop calls it, and it answers with the instruction to run next — the one after it, a branch target,
/// or null to stop. Nothing is decoded while running: the operands are already where they are read
/// from, frame offsets of eight-byte words.
///
/// Every operand is a frame word: parameters, locals, registers and the function's constants alike, so
/// a handler never asks what kind of operand it has. Constants are copied into the frame once, when a
/// call starts, which is what lets one handler serve a register, a local and a literal.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ForgeInstruction {
    /// What runs it; answers with the next instruction, or null at a return.
    pub handler: ForgeHandler,

    /// Where a branch goes when taken (or the only target of an unconditional one).
    pub taken: *mut ForgeInstruction,

    /// Where a conditional branch goes when not taken.
    pub not_taken: *mut ForgeInstruction,

    /// The destination word (or the tested one, for a branch on a flag).
    pub a: i32,

    /// The first source word.
    pub b: i32,

    /// The second source word.
    pub c: i32,

    /// The third source word, for a fused pair of operations.
    pub d: i32,

    /// A switch's table (native memory, freed with the function), or null.
    pub table: *mut i64,

    /// The other half of a real carried in the place of [`table`](ForgeInstruction::table), where a pointer is 32 bits.
    #[cfg(target_pointer_width = "32")]
    pub real_high: u32,
}

impl ForgeInstruction {
    /// In the place of the table, a real the instruction carries: its bits.
    #[inline(always)]
    pub fn real(&self) -> u64 {
        #[cfg(target_pointer_width = "32")]
        return (self.real_high as u64) << 32 | self.table as usize as u64;
        #[cfg(not(target_pointer_width = "32"))]
        return self.table as u64;
    }

    /// Sets [`real`](ForgeInstruction::real).
    pub fn set_real(&mut self, bits: u64) {
        self.table = bits as usize as *mut i64;
        #[cfg(target_pointer_width = "32")]
        {
            self.real_high = (bits >> 32) as u32;
        }
    }

    /// What a handler that only goes on ends with: the next instruction run at once, with no return to the loop between
    /// them. A jump of its own at the end of each handler is one the processor learns, where the loop's single one
    /// is shared by every instruction there is. The optimiser makes it a jump and no call; should it not, only
    /// what runs between two loop edges is on the stack, since those (a tick) always return to the loop.
    #[inline(always)]
    pub unsafe fn next(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if cfg!(debug_assertions) {
            return ip;
        }

        ((*ip).handler)(ip, f)
    }

    /// An instruction run by this handler, every operand 0 and every target null (the C#
    /// `new ForgeInstruction { Handler = handler }`).
    pub fn new(handler: ForgeHandler) -> ForgeInstruction {
        ForgeInstruction {
            handler,
            taken: std::ptr::null_mut(),
            not_taken: std::ptr::null_mut(),
            a: 0,
            b: 0,
            c: 0,
            d: 0,
            table: std::ptr::null_mut(),
            #[cfg(target_pointer_width = "32")]
            real_high: 0,
        }
    }
}
