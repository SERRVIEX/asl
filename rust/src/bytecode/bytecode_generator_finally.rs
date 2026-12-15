use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::{BlockRef, BytecodeOperand};
use super::bytecode_type::BytecodeType;
use crate::semantics::bound_tree::BoundBlock;
use crate::semantics::symbol::LocalSymbol;

/// What one finally generates (C#'s `System.Action`): its block, or the close a `foreach` over an
/// iterator runs when it is left.
#[derive(Clone)]
pub(crate) enum FinallyAction {
    /// A `finally` block.
    Block(BoundBlock),

    /// Closing a `foreach`'s iterator: in the local it is kept in (a field of the machine), or in its slot.
    CloseIterator { kept: Option<LocalSymbol>, iterator_type: BytecodeType, iterator_slot: BytecodeOperand },
}

/// One finally: its block, how many loops and switches were open at its try (a break past them leaves
/// it), and how many handlers were pushed outside it (where what it throws goes).
#[derive(Clone)]
pub(crate) struct FinallyFrame {
    pub(crate) generate: FinallyAction,
    pub(crate) breaks: usize,
    pub(crate) continues: usize,
    pub(crate) unwind_depth: i32,
}

impl FinallyFrame {
    pub(crate) fn new(generate: FinallyAction, breaks: usize, continues: usize, unwind_depth: i32) -> FinallyFrame {
        FinallyFrame { generate, breaks, continues, unwind_depth }
    }
}

/// Leaving a `try` early: its `finally` runs on the way out.
///
/// A `return`, `break`, `continue` or `yield break` inside a `try` (or its `catch`) leaves
/// it without reaching the end of the body, where the finally is generated for the normal path. So it generates every
/// finally it leaves, innermost first, before it jumps — the same copying the normal and the exceptional paths do.
/// Each copy runs outside its own try: what it throws goes to the try around it.
impl<'a> BytecodeGenerator<'a> {
    pub(crate) fn enter_finally(&mut self, block: Option<&BoundBlock>, unwind_depth: i32) {
        if let Some(block) = block {
            self.finallies.push(FinallyFrame::new(
                FinallyAction::Block(block.clone()),
                self.break_targets.len(),
                self.continue_targets.len(),
                unwind_depth,
            ));
        }
    }

    pub(crate) fn exit_finally(&mut self, block: Option<&BoundBlock>) {
        if block.is_some() {
            self.finallies.pop();
        }
    }

    /// Generates the finally blocks from `keep` inward, innermost first: what leaving them runs.
    pub(crate) fn leave_through(&mut self, keep: i32) {
        if keep < 0 || keep as usize >= self.finallies.len() {
            return;
        }

        let keep = keep as usize;
        let all: Vec<FinallyFrame> = self.finallies.clone();
        let mut i = all.len() as isize - 1;
        while i >= keep as isize && self.builder.live() {
            // While one is generated, it and the ones inside it are not around it
            self.finallies.truncate(i as usize);
            let cut: Vec<BlockRef> = self.builder.cut_unwind(all[i as usize].unwind_depth);
            self.generate_finally(&all[i as usize].generate);
            self.builder.restore_unwind(cut);
            i -= 1;
        }

        self.finallies.clear();
        self.finallies.extend(all);
    }

    /// The finally blocks a `break` leaves: those of the tries inside the loop or switch it ends.
    pub(crate) fn leave_for_break(&mut self) {
        let breaks = self.break_targets.len();
        let keep = self.finallies.iter().position(|f| f.breaks >= breaks).map_or(-1, |i| i as i32);
        self.leave_through(keep);
    }

    /// The finally blocks a `continue` leaves: those of the tries inside the loop it goes on with.
    pub(crate) fn leave_for_continue(&mut self) {
        let continues = self.continue_targets.len();
        let keep = self.finallies.iter().position(|f| f.continues >= continues).map_or(-1, |i| i as i32);
        self.leave_through(keep);
    }

    // What `FinallyFrame.Generate()` runs
    pub(crate) fn generate_finally(&mut self, action: &FinallyAction) {
        match action {
            FinallyAction::Block(block) => self.generate_block(Some(block)),
            FinallyAction::CloseIterator { kept, iterator_type, iterator_slot } => {
                self.close_iterator(kept.as_ref(), iterator_type, iterator_slot);
            }
        }
    }
}
