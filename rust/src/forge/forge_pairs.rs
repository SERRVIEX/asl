use std::collections::HashMap;

use crate::forge::forge_instruction::{ForgeHandler, ForgeInstruction};
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::forge_string_ops::ForgeStringOps;

/// What a handler goes on to when its work is done.
pub trait INext {
    unsafe fn go(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction;
}

/// Whatever the next instruction is.
pub struct Any;
impl INext for Any {
    #[inline(always)]
    unsafe fn go(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeInstruction::next(ip, f)
    }
}

/// A handler that goes on straight to the one known to come after it, by the two of them: one step of the
/// interpreter for what scripts do one after the other all the time (`list[i]`, `i < self.count`).
///
/// Both instructions stay where they are, each with its own operands: a jump to the second still finds it, and a
/// fault in it is still its own. The pairs are those counted the most in screens being drawn and in loops.
pub struct ForgePairs;

type Pairs = HashMap<(usize, usize), ForgeHandler>;

static PAIRS: ForgeGlobal<Pairs> = ForgeGlobal::new(ForgePairs::make);

macro_rules! steps {
    ($($name:ident = $handler:expr;)*) => {
        $(
            struct $name;
            impl INext for $name {
                #[inline(always)]
                unsafe fn go(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
                    $handler(ip, f)
                }
            }
        )*
    };
}

steps! {
    Element = ForgeOps::load_element_then::<LongElement, Whole, Any>;
    IntItem = ForgeOps::load_element_then::<IntElement, Whole, Any>;
    StoreItem = ForgeOps::store_element_then::<LongElement, Any>;
    Field = ForgeOps::load_field_then::<Whole, Any>;
    StoreField = ForgeOps::store_field_then::<Whole, Any>;
    StoreCount = ForgeOps::store_field_then::<Int32Wide, Any>;
    Length = ForgeOps::array_length_then::<Whole, Any>;
    Copy = ForgeOps::copy_then::<Whole, Any>;
    CopyFlag = ForgeOps::copy_then::<ByteWide, Any>;
    AddConstant = ForgeOps::int_k_then::<AddI, Whole, Any>;
    SubtractConstant = ForgeOps::int_k_then::<SubI, Whole, Any>;
    BranchIf = ForgeOps::branch_if_body;
    Less = ForgeOps::branch_int_body::<LtI>;
    LessOrEqual = ForgeOps::branch_int_body::<LeI>;
    Greater = ForgeOps::branch_int_body::<GtI>;
    AtLeast = ForgeOps::branch_int_body::<GeI>;
    LessThan = ForgeOps::branch_int_k_body::<LtI>;
    Is = ForgeOps::branch_int_k_body::<EqI>;
    IsNot = ForgeOps::branch_int_k_body::<NeI>;
    Back = ForgeOps::jump_tick_body;
    AgainBelow = ForgeOps::branch_int_tick_body::<LtI>;
    AgainBelowConstant = ForgeOps::branch_int_k_tick_body::<LtI>;
    AgainUpTo = ForgeOps::branch_int_tick_body::<LeI>;
    Return = ForgeOps::return_body;
    Leave = ForgeOps::return_nothing_body;
}

/// A list's item handed back, or stored in another: three in a row.
struct ElementThen<N>(std::marker::PhantomData<N>);
impl<N: INext> INext for ElementThen<N> {
    #[inline(always)]
    unsafe fn go(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeOps::load_element_then::<LongElement, Whole, N>(ip, f)
    }
}

// Each first handler, going on to a step
fn field<N: INext>() -> ForgeHandler {
    ForgeOps::load_field_then::<Whole, N>
}

fn element<N: INext>() -> ForgeHandler {
    ForgeOps::load_element_then::<LongElement, Whole, N>
}

fn store_item<N: INext>() -> ForgeHandler {
    ForgeOps::store_element_then::<LongElement, N>
}

fn length<N: INext>() -> ForgeHandler {
    ForgeOps::array_length_then::<Whole, N>
}

fn copy<N: INext>() -> ForgeHandler {
    ForgeOps::copy_then::<Whole, N>
}

fn copy_flag<N: INext>() -> ForgeHandler {
    ForgeOps::copy_then::<ByteWide, N>
}

fn store_field<N: INext>() -> ForgeHandler {
    ForgeOps::store_field_then::<Whole, N>
}

fn store_count<N: INext>() -> ForgeHandler {
    ForgeOps::store_field_then::<Int32Wide, N>
}

fn add_whole<N: INext>() -> ForgeHandler {
    ForgeOps::int_k_then::<AddI, Whole, N>
}

fn add_int<N: INext>() -> ForgeHandler {
    ForgeOps::int_k_then::<AddI, Int32Wide, N>
}

impl ForgePairs {
    /// The handler that runs the first and goes on to the second, or None when they are no pair.
    pub fn of(first: ForgeHandler, second: ForgeHandler) -> Option<ForgeHandler> {
        unsafe { (*PAIRS.get()).get(&(first as usize, second as usize)).copied() }
    }

    fn make() -> Pairs {
        let mut pairs = Pairs::new();
        let mut add = |first: ForgeHandler, second: ForgeHandler, both: ForgeHandler| {
            pairs.insert((first as usize, second as usize), both);
        };
        macro_rules! after {
            ($first:expr, $then:ident: $($second:expr => $next:ty),* $(,)?) => {
                $( add($first, $second, $then::<$next>()); )*
            };
        }

        after!(ForgeOps::load_field::<Whole>, field:
            ForgeOps::load_element::<LongElement, Whole> => Element,
            ForgeOps::load_element::<IntElement, Whole> => IntItem,
            ForgeOps::store_element::<LongElement> => StoreItem,
            ForgeOps::load_field::<Whole> => Field,
            ForgeOps::array_length::<Whole> => Length,
            ForgeOps::copy::<Whole> => Copy,
            ForgeOps::int_k::<AddI, Whole> => AddConstant,
            ForgeOps::int_k::<SubI, Whole> => SubtractConstant,
            ForgeOps::branch_if => BranchIf,
            ForgeOps::branch_int::<LtI> => Less,
            ForgeOps::branch_int::<LeI> => LessOrEqual,
            ForgeOps::branch_int::<GtI> => Greater,
            ForgeOps::branch_int::<GeI> => AtLeast,
            ForgeOps::branch_int_k::<LtI> => LessThan,
            ForgeOps::branch_int_k::<EqI> => Is,
            ForgeOps::branch_int_k::<NeI> => IsNot,
            ForgeOps::r#return => Return,
        );
        after!(ForgeOps::load_element::<LongElement, Whole>, element:
            ForgeOps::store_element::<LongElement> => StoreItem,
            ForgeOps::load_field::<Whole> => Field,
            ForgeOps::copy::<Whole> => Copy,
            ForgeOps::r#return => Return,
        );
        after!(ForgeOps::store_element::<LongElement>, store_item:
            ForgeOps::int_k::<AddI, Whole> => AddConstant,
            ForgeOps::jump_tick => Back,
            ForgeOps::load_field::<Whole> => Field,
        );
        after!(ForgeOps::array_length::<Whole>, length:
            ForgeOps::branch_int::<LtI> => Less,
            ForgeOps::branch_int::<LeI> => LessOrEqual,
            ForgeOps::branch_int::<GeI> => AtLeast,
        );
        after!(ForgeOps::copy::<Whole>, copy:
            ForgeOps::copy::<Whole> => Copy,
            ForgeOps::copy::<ByteWide> => CopyFlag,
            ForgeOps::store_field::<Whole> => StoreField,
            ForgeOps::load_field::<Whole> => Field,
            ForgeOps::jump_tick => Back,
            ForgeOps::r#return => Return,
        );
        after!(ForgeOps::copy::<ByteWide>, copy_flag: ForgeOps::branch_if => BranchIf);
        after!(ForgeOps::store_field::<Whole>, store_field:
            ForgeOps::copy::<Whole> => Copy,
            ForgeOps::load_field::<Whole> => Field,
            ForgeOps::return_nothing => Leave,
        );
        after!(ForgeOps::store_field::<Int32Wide>, store_count:
            ForgeOps::load_field::<Whole> => Field,
            ForgeOps::return_nothing => Leave,
        );

        // What adds one to a count, or goes a step on in a loop
        macro_rules! counting {
            ($($fit:ty, $then:ident);*) => { $(
                after!(ForgeOps::int_k::<AddI, $fit>, $then:
                    ForgeOps::jump_tick => Back,
                    ForgeOps::branch_int_tick::<LtI> => AgainBelow,
                    ForgeOps::branch_int_tick::<LeI> => AgainUpTo,
                    ForgeOps::branch_int_k_tick::<LtI> => AgainBelowConstant,
                    ForgeOps::store_field::<Int32Wide> => StoreCount,
                    ForgeOps::store_element::<LongElement> => StoreItem,
                    ForgeOps::load_element::<LongElement, Whole> => Element,
                );
            )* };
        }
        counting!(Whole, add_whole; Int32Wide, add_int);
        add(ForgeStringOps::equal, ForgeOps::branch_if, ForgeStringOps::equal_then::<BranchIf>);
        add(ForgeStringOps::not_equal, ForgeOps::branch_if, ForgeStringOps::not_equal_then::<BranchIf>);
        pairs
    }

    /// The handler that runs a field's load, the load of an item of it and what comes third, or None.
    pub fn item_of(first: ForgeHandler, second: ForgeHandler, third: ForgeHandler) -> Option<ForgeHandler> {
        if !std::ptr::fn_addr_eq(first, ForgeOps::load_field::<Whole> as ForgeHandler)
            || !std::ptr::fn_addr_eq(second, ForgeOps::load_element::<LongElement, Whole> as ForgeHandler)
        {
            return None;
        }
        if std::ptr::fn_addr_eq(third, ForgeOps::r#return as ForgeHandler) {
            return Some(ForgeOps::load_field_then::<Whole, ElementThen<Return>>);
        }
        if std::ptr::fn_addr_eq(third, ForgeOps::load_field::<Whole> as ForgeHandler) {
            return Some(ForgeOps::load_field_then::<Whole, ElementThen<Field>>);
        }
        None
    }
}
