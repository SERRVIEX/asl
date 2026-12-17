use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_ops::IFitInt;

/// Common mask operations selected from executed instruction counts. These handlers preserve the
/// intermediate's width; they do not introduce a different integer or shift evaluation order.
pub struct ForgeBitwise;

// A frame word (`frame[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

impl ForgeBitwise {
    #[inline(never)]
    pub unsafe fn and_neg<TFit: IFitInt>(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        let negative = TFit::fit((w!(frame, (*ip).b) as i64).wrapping_neg());
        w!(frame, (*ip).a) = TFit::fit((w!(frame, (*ip).c) & negative) as i64);
        ForgeInstruction::next(ip.add(1), frame)
    }

    #[inline(never)]
    pub unsafe fn and_not<TFit: IFitInt>(ip: *mut ForgeInstruction, frame: *mut u64) -> *mut ForgeInstruction {
        let complement = TFit::fit(!(w!(frame, (*ip).b) as i64));
        w!(frame, (*ip).a) = TFit::fit((w!(frame, (*ip).c) & complement) as i64);
        ForgeInstruction::next(ip.add(1), frame)
    }
}
