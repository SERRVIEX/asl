use std::cell::RefCell;
use std::collections::HashMap;

use crate::forge::forge_array_fields::ForgeArrayFields;
use crate::forge::forge_bitwise::ForgeBitwise;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_host_calls::ForgeHostCalls;
use crate::forge::forge_instruction::{ForgeHandler, ForgeInstruction};
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_ops::*;
use crate::forge::forge_runtime::ForgeCallSite;
use crate::forge::forge_string_ops::ForgeStringOps;
use crate::forge::forge_structs::ForgeStructs;

/// What an instruction's handler does, as far as code compiled ahead of time writes it out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(i64)]
pub enum HandlerKind {
    /// Only its own code says: run with the whole frame up to date.
    #[default]
    Other,

    /// Run by its own code, what it reads and writes known.
    Handled,

    /// A call of a method the runtime also has: as `Handled`, run only when the receiver's class has one of its own;
    /// otherwise the next instruction is the runtime's.
    Override,

    /// One that only works a value out (`first`: its function in `ForgeCompiled`; `second`: the operands it takes): it
    /// cannot fault, allocate or call.
    Plain,

    /// Calls the function in its table.
    Math,
    Int, IntK, IntChecked, Real, RealK,
    RealLeft, RealRight, IntLeft, IntRight, AndNeg, AndNot,
    CompareInt, CompareIntK, CompareReal, CompareRealK,
    BranchInt, BranchIntK, BranchReal, BranchRealK, BranchIf, Jump, Tick, SwitchDense, SwitchSparse,
    Copy, CopyReal, Negate, NegateReal, IntToReal, IntToSingle, RealToInt, ToBool, NotBool, Complement,
    NewArray, LoadElement, StoreElement, ArrayLength, LoadArrayField, LoadArrayFieldReal, LoadArrayCell, LoadArrayInside, LoadArrayInsideReal,
    Call, CallReal, CallDelegate, CallDelegateReal,
    NewObject, LoadField, LoadFieldReal, LoadCell, StoreField, StoreFieldReal, StoreCell,
    LoadStatic, LoadStaticReal, StoreStatic, StoreStaticReal,
    LoadAt, LoadAtReal, LoadAtCell, StoreAtWord, StoreAtWordReal, StoreAtCell, AddressOfSlot,
    AddressOfStatic, ElementStruct, FrameStruct, FrameStructLocal, Embedded, LoadWords, SaveWords, CopyWords, MoveWords,
    Landing, ThrowOut, ThrowTo, Rethrow, Unreachable, Return, ReturnNothing,
}

/// A handler described: its kind, its operations, the width its result is kept at, and whether it counts a tick of
/// the script's time first.
///
/// For a [`Handled`](HandlerKind::Handled) one `first` says what it reads, a letter each: the operands `a` to `d`, `n`
/// the next instruction's A, `p` the pieces of a text, `s` a call site's arguments, `h` a host call's; `second` what it
/// writes; `fit` is `skip` when it may go past the next instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Handler {
    pub kind: HandlerKind,
    pub first: &'static str,
    pub second: &'static str,
    pub fit: &'static str,
    pub ticks: bool,
}

/// Every handler compiled code writes out itself, by its address. The generator reads an instruction's meaning here and
/// the runtime checks a loaded function against the same table, so the two cannot differ.
///
/// The host's compiler makes one function of two that came out the same (a field loaded as a whole word and as a
/// double), in one build and not in another. Such handlers are described the same ([`plain`](ForgeHandlers::plain)),
/// so code written by one build is found by any other.
pub struct ForgeHandlers {
    known: HashMap<usize, Handler>,

    /// Addresses two different descriptions were given for: none, or the table has missed a pair that is the same.
    conflicts: Vec<(Handler, Handler)>,
}

thread_local! {
    static KNOWN: RefCell<ForgeHandlers> = RefCell::new(ForgeHandlers::make());
}

impl ForgeHandlers {
    /// What a handler does.
    pub fn of(handler: ForgeHandler) -> Handler {
        KNOWN.with(|known| known.borrow().known.get(&(handler as usize)).copied().unwrap_or_default())
    }

    /// Describes one of the library's own: its operands B, C and D are words, A its result. Said where a call is
    /// lowered to one, so every handler the library has or gains is known by the time its function is looked at.
    pub fn library(handler: ForgeHandler) {
        KNOWN.with(|known| {
            known.borrow_mut().known.entry(handler as usize).or_insert(Handler { kind: HandlerKind::Handled, first: "bcd", second: "a", ..Handler::default() });
        });
    }

    /// The addresses described in two ways (a test's: there are none).
    pub fn conflicts() -> Vec<(Handler, Handler)> {
        KNOWN.with(|known| known.borrow().conflicts.clone())
    }

    /// The frame words an instruction run with its handler reads.
    pub unsafe fn reads(ip: *mut ForgeInstruction, handler: &Handler) -> Vec<i32> {
        let mut words = Vec::new();
        for operand in handler.first.chars() {
            match operand {
                'a' => words.push((*ip).a),
                'b' => words.push((*ip).b),
                'c' => words.push((*ip).c),
                'd' => words.push((*ip).d),
                'n' => words.push((*ip.add(1)).a),
                'h' => words.extend(ForgeHostCalls::words_of((*ip).d)),
                'p' => {
                    let pieces = std::slice::from_raw_parts((*ip).table as *const i32, (*ip).b as usize);
                    words.extend(pieces.iter().map(|&piece| if piece < 0 { !piece } else { piece }));
                }
                's' => {
                    let site = (*ip).table as *mut ForgeCallSite;
                    words.extend_from_slice(std::slice::from_raw_parts(ForgeCallSite::arguments(site), (*site).argument_count as usize));
                }
                _ => {}
            }
        }

        words
    }

    // The one description of handlers whose code is the same
    fn plain(mut handler: Handler) -> Handler {
        use HandlerKind::*;

        // A double's bits are moved as any word is
        if handler.fit == "Double64" {
            let moved = match handler.kind {
                CopyReal => Some(Copy),
                LoadArrayFieldReal => Some(LoadArrayField),
                LoadArrayInsideReal => Some(LoadArrayInside),
                LoadFieldReal => Some(LoadField),
                StoreFieldReal => Some(StoreField),
                LoadStaticReal => Some(LoadStatic),
                StoreStaticReal => Some(StoreStatic),
                LoadAtReal => Some(LoadAt),
                StoreAtWordReal => Some(StoreAtWord),
                CallReal => Some(Call),
                CallDelegateReal => Some(CallDelegate),
                _ => None,
            };
            if let Some(kind) = moved {
                handler.kind = kind;
                handler.fit = "Whole";
                if kind == LoadArrayInside {
                    handler.first = "LongElement";
                }
            }
        }

        match handler.kind {
            // The second way round is the first one for an operation that does not mind
            RealRight if matches!(handler.second, "AddR" | "MulR") => handler.kind = RealLeft,
            IntRight if matches!(handler.second, "AddI" | "MulI" | "AndI" | "OrI" | "XorI") => handler.kind = IntLeft,

            // 0 or 1 at any width, the arguments read from the call's site
            ToBool | NotBool => handler.fit = "Whole",
            Call | CallReal => handler.first = "",
            IntToSingle => handler.fit = "Double64",
            // What is left of dividing by an int is one
            IntK if handler.first == "RemI" && handler.fit == "Whole" => handler.fit = "Int32Wide",
            NewArray if handler.first == "SingleElement" => handler.first = "IntElement",
            LoadElement if handler.first == "ByteElement" || (handler.first == "IntElement" && handler.fit == "Int32Wide") => handler.fit = "Whole",
            _ => {}
        }

        let last = if matches!(handler.kind, IntLeft | IntRight) { handler.second } else { handler.first };
        if matches!(handler.kind, Int | IntK | IntLeft | IntRight) && handler.fit == "Whole" && matches!(last, "Shl32" | "Shr32" | "Ushr32") {
            handler.fit = "Int32Wide";
        }

        handler
    }

    fn add(&mut self, handler: ForgeHandler, kind: HandlerKind, first: &'static str, second: &'static str, fit: &'static str, ticks: bool) {
        let described = Self::plain(Handler { kind, first, second, fit, ticks });
        match self.known.get(&(handler as usize)) {
            Some(&known) if known != described => self.conflicts.push((known, described)),
            _ => {
                self.known.insert(handler as usize, described);
            }
        }
    }

    fn make() -> ForgeHandlers {
        use HandlerKind::*;
        let mut known = ForgeHandlers { known: HashMap::new(), conflicts: Vec::new() };

        macro_rules! add {
            ($handler:expr, $kind:expr) => { known.add($handler, $kind, "", "", "", false) };
            ($handler:expr, $kind:expr, $first:expr) => { known.add($handler, $kind, $first, "", "", false) };
            ($handler:expr, $kind:expr, $first:expr, $second:expr) => { known.add($handler, $kind, $first, $second, "", false) };
            ($handler:expr, $kind:expr, $first:expr, $second:expr, $fit:expr) => { known.add($handler, $kind, $first, $second, $fit, false) };
        }

        macro_rules! int_fits {
            ($of:ident, $kind:ident: $($op:ident)*) => { $( int_fits!(@ $of, $kind, $op: Whole Int32Wide ByteWide); )* };
            (@ $of:ident, $kind:ident, $op:ident: $($fit:ident)*) => { $(
                add!(ForgeOps::$of::<$op, $fit>, $kind, stringify!($op), "", stringify!($fit));
                add!(ForgeOps::int_k::<$op, $fit>, IntK, stringify!($op), "", stringify!($fit));
            )* };
        }
        int_fits!(int, Int: AddI SubI MulI AndI OrI XorI ShlI ShrI UshrI Shl32 Shr32 Ushr32);
        int_fits!(int_checked, IntChecked: DivI RemI);

        macro_rules! real_fits {
            ($($op:ident)*) => { $(
                add!(ForgeOps::real::<$op, Double64>, Real, stringify!($op), "", "Double64");
                add!(ForgeOps::real::<$op, Single32>, Real, stringify!($op), "", "Single32");
                add!(ForgeOps::real_k::<$op, Double64>, RealK, stringify!($op), "", "Double64");
                add!(ForgeOps::real_k::<$op, Single32>, RealK, stringify!($op), "", "Single32");
                real_fits!(@ $op: AddR SubR MulR DivR RemR);
            )* };
            (@ $first:ident: $($second:ident)*) => { $(
                add!(ForgeOps::real_left::<$first, $second, Double64>, RealLeft, stringify!($first), stringify!($second), "Double64");
                add!(ForgeOps::real_left::<$first, $second, Single32>, RealLeft, stringify!($first), stringify!($second), "Single32");
                add!(ForgeOps::real_right::<$first, $second, Double64>, RealRight, stringify!($first), stringify!($second), "Double64");
                add!(ForgeOps::real_right::<$first, $second, Single32>, RealRight, stringify!($first), stringify!($second), "Single32");
            )* };
        }
        real_fits!(AddR SubR MulR DivR RemR);

        macro_rules! int_pairs {
            ($($first:ident $second:ident;)*) => { $( int_pairs!(@ $first $second: Whole Int32Wide ByteWide); )* };
            (@ $first:ident $second:ident: $($fit:ident)*) => { $(
                add!(ForgeOps::int_left::<$first, $second, $fit>, IntLeft, stringify!($first), stringify!($second), stringify!($fit));
                add!(ForgeOps::int_right::<$first, $second, $fit>, IntRight, stringify!($first), stringify!($second), stringify!($fit));
            )* };
        }
        int_pairs! {
            AddI AddI; AddI SubI; AddI MulI; SubI AddI; SubI SubI; SubI MulI; MulI AddI; MulI SubI; MulI MulI;
            OrI OrI; OrI ShlI; OrI Shl32; OrI ShrI; OrI Shr32; OrI UshrI; OrI Ushr32;
            ShrI XorI; Shr32 XorI; UshrI XorI; Ushr32 XorI;
        }

        macro_rules! tests {
            ($compare:ident $compare_k:ident $branch:ident $branch_tick:ident $branch_k:ident $branch_k_tick:ident,
                $compares:ident, $compares_k:ident, $branches:ident, $branches_k:ident: $($test:ident)*) => { $(
                add!(ForgeOps::$compare::<$test, Whole>, $compares, stringify!($test));
                add!(ForgeOps::$compare::<$test, Int32Wide>, $compares, stringify!($test));
                add!(ForgeOps::$compare::<$test, ByteWide>, $compares, stringify!($test));
                add!(ForgeOps::$compare_k::<$test, Whole>, $compares_k, stringify!($test));
                add!(ForgeOps::$compare_k::<$test, Int32Wide>, $compares_k, stringify!($test));
                add!(ForgeOps::$compare_k::<$test, ByteWide>, $compares_k, stringify!($test));
                add!(ForgeOps::$branch::<$test>, $branches, stringify!($test));
                known.add(ForgeOps::$branch_tick::<$test>, $branches, stringify!($test), "", "", true);
                add!(ForgeOps::$branch_k::<$test>, $branches_k, stringify!($test));
                known.add(ForgeOps::$branch_k_tick::<$test>, $branches_k, stringify!($test), "", "", true);
            )* };
        }
        tests!(compare_int compare_int_k branch_int branch_int_tick branch_int_k branch_int_k_tick,
            CompareInt, CompareIntK, BranchInt, BranchIntK: LtI LeI GtI GeI EqI NeI);
        tests!(compare_real compare_real_k branch_real branch_real_tick branch_real_k branch_real_k_tick,
            CompareReal, CompareRealK, BranchReal, BranchRealK: LtR LeR GtR GeR EqR NeR);

        macro_rules! fits {
            ($($fit:ident)*) => { $( fits!(@ $fit, stringify!($fit)); )* };
            (@ $fit:ident, $name:expr) => {
                add!(ForgeOps::copy::<$fit>, Copy, "", "", $name);
                add!(ForgeOps::negate::<$fit>, Negate, "", "", $name);
                add!(ForgeOps::real_to_int::<$fit>, RealToInt, "", "", $name);
                add!(ForgeOps::to_bool::<$fit>, ToBool, "", "", $name);
                add!(ForgeOps::not_bool::<$fit>, NotBool, "", "", $name);
                add!(ForgeOps::complement::<$fit>, Complement, "", "", $name);
                add!(ForgeBitwise::and_neg::<$fit>, AndNeg, "", "", $name);
                add!(ForgeBitwise::and_not::<$fit>, AndNot, "", "", $name);
                add!(ForgeOps::array_length::<$fit>, ArrayLength, "", "", $name);
                add!(ForgeArrayFields::load::<$fit>, LoadArrayField, "", "", $name);
                add!(ForgeOps::load_field::<$fit>, LoadField, "", "", $name);
                add!(ForgeOps::store_field::<$fit>, StoreField, "", "", $name);
                add!(ForgeOps::load_static::<$fit>, LoadStatic, "", "", $name);
                add!(ForgeOps::store_static::<$fit>, StoreStatic, "", "", $name);
                add!(ForgeStructs::load_at::<$fit>, LoadAt, "", "", $name);
                add!(ForgeStructs::store_at_word::<$fit>, StoreAtWord, "", "", $name);
                add!(ForgeOps::call_delegate::<$fit>, CallDelegate, "", "", $name);
                add!(ForgeOps::call_override::<$fit>, Override, "sa", "a", "skip");
                add!(ForgeDynamic::get_unboxed::<$fit>, Handled, "bn", "an", "skip");
                add!(ForgeCasts::unbox::<$fit>, Handled, "b", "a");
                add!(ForgeOps::call::<$fit, NoArguments>, Call, "", "", $name);
                add!(ForgeOps::call::<$fit, OneArgument>, Call, "", "", $name);
                add!(ForgeOps::call::<$fit, TwoArguments>, Call, "", "", $name);
                add!(ForgeOps::call::<$fit, ThreeArguments>, Call, "", "", $name);
                add!(ForgeOps::call::<$fit, SiteArguments>, Call, "", "", $name);
            };
        }
        fits!(Whole Int32Wide ByteWide CharWide);

        macro_rules! fits_real {
            ($($fit:ident)*) => { $( fits_real!(@ $fit, stringify!($fit)); )* };
            (@ $fit:ident, $name:expr) => {
                add!(ForgeOps::copy_real::<$fit>, CopyReal, "", "", $name);
                add!(ForgeOps::negate_real::<$fit>, NegateReal, "", "", $name);
                add!(ForgeOps::int_to_real::<$fit>, IntToReal, "", "", $name);
                add!(ForgeOps::int_to_single::<$fit>, IntToSingle, "", "", $name);
                add!(ForgeArrayFields::load_real::<$fit>, LoadArrayFieldReal, "", "", $name);
                add!(ForgeArrayFields::load_inside_real::<$fit>, LoadArrayInsideReal, "", "", $name);
                add!(ForgeOps::load_field_real::<$fit>, LoadFieldReal, "", "", $name);
                add!(ForgeOps::store_field_real::<$fit>, StoreFieldReal, "", "", $name);
                add!(ForgeOps::load_static_real::<$fit>, LoadStaticReal, "", "", $name);
                add!(ForgeOps::store_static_real::<$fit>, StoreStaticReal, "", "", $name);
                add!(ForgeStructs::load_at_real::<$fit>, LoadAtReal, "", "", $name);
                add!(ForgeStructs::store_at_word_real::<$fit>, StoreAtWordReal, "", "", $name);
                add!(ForgeOps::call_delegate_real::<$fit>, CallDelegateReal, "", "", $name);
                add!(ForgeOps::call_real::<$fit, NoArguments>, CallReal, "", "", $name);
                add!(ForgeOps::call_real::<$fit, OneArgument>, CallReal, "", "", $name);
                add!(ForgeOps::call_real::<$fit, TwoArguments>, CallReal, "", "", $name);
                add!(ForgeOps::call_real::<$fit, ThreeArguments>, CallReal, "", "", $name);
                add!(ForgeOps::call_real::<$fit, SiteArguments>, CallReal, "", "", $name);
            };
        }
        fits_real!(Double64 Single32);

        macro_rules! elements {
            ($($element:ident)*) => { $(
                add!(ForgeOps::new_array::<$element>, NewArray, stringify!($element));
                add!(ForgeOps::store_element::<$element>, StoreElement, stringify!($element));
                add!(ForgeOps::load_element::<$element, Whole>, LoadElement, stringify!($element), "", "Whole");
                add!(ForgeOps::load_element::<$element, Int32Wide>, LoadElement, stringify!($element), "", "Int32Wide");
                add!(ForgeOps::load_element::<$element, ByteWide>, LoadElement, stringify!($element), "", "ByteWide");
            )* };
        }
        elements!(ByteElement IntElement LongElement SingleElement);

        // What takes less than a word in a plain struct
        macro_rules! cells {
            ($($element:ident $fit:ident)*) => { $(
                add!(ForgeOps::load_cell::<$element, $fit>, LoadCell, stringify!($element), "", stringify!($fit));
                add!(ForgeArrayFields::load_cell::<$element, $fit>, LoadArrayCell, stringify!($element), "", stringify!($fit));
                add!(ForgeArrayFields::load_inside::<$element, $fit>, LoadArrayInside, stringify!($element), "", stringify!($fit));
                add!(ForgeStructs::load_at_cell::<$element, $fit>, LoadAtCell, stringify!($element), "", stringify!($fit));
            )* };
        }
        cells!(ByteElement Whole IntElement Whole IntElement ByteWide SingleElement Whole);

        macro_rules! stored_cells {
            ($($element:ident)*) => { $(
                add!(ForgeOps::store_cell::<$element>, StoreCell, stringify!($element));
                add!(ForgeStructs::store_at_cell::<$element>, StoreAtCell, stringify!($element));
            )* };
        }
        stored_cells!(ByteElement IntElement SingleElement);

        macro_rules! inside_words {
            ($($fit:ident)*) => { $( add!(ForgeArrayFields::load_inside::<LongElement, $fit>, LoadArrayInside, "LongElement", "", stringify!($fit)); )* };
        }
        inside_words!(Whole Int32Wide ByteWide);

        add!(ForgeOps::branch_if, BranchIf);
        known.add(ForgeOps::branch_if_tick, BranchIf, "", "", "", true);
        add!(ForgeOps::jump, Jump);
        known.add(ForgeOps::jump_tick, Jump, "", "", "", true);
        known.add(ForgeOps::tick, Tick, "", "", "", true);
        add!(ForgeOps::switch_dense, SwitchDense);
        add!(ForgeOps::switch_sparse, SwitchSparse);
        add!(ForgeOps::text_override, Override, "sa", "a", "skip");
        add!(ForgeStringOps::equal, Plain, "same_text", "bc");
        add!(ForgeStringOps::not_equal, Plain, "other_text", "bc");
        add!(ForgeStringOps::reference_equals, Plain, "same_value", "bc");
        add!(ForgeStringOps::reference_hash, Plain, "hash_of", "b");
        add!(ForgeStringOps::number_hash, Plain, "hash_of_number", "b");
        add!(ForgeOps::new_delegate, Handled, "b", "a");
        add!(ForgeOps::adapt_delegate, Handled, "b", "a");
        add!(ForgeHostCalls::call, Handled, "h", "a");
        add!(ForgeStringOps::concat_many, Handled, "p", "a");
        add!(ForgeStringOps::identity, Copy, "", "", "Whole");
        add!(ForgeStringOps::number_equals, CompareInt, "EqI");
        add!(ForgeDynamic::binary, Handled, "bc", "a");
        add!(ForgeDynamic::set, Handled, "bc");
        add!(ForgeDynamic::set_item, Handled, "bcd");
        add!(ForgeDynamic::set_back, Handled, "bc");
        add!(ForgeDynamic::set_item_back, Handled, "bcd");
        add!(ForgeDynamicCalls::close_iterator, Handled, "b");
        add!(ForgeCasts::is, Handled, "b", "a");
        add!(ForgeCasts::r#as, Handled, "b", "a");
        add!(ForgeCasts::cast, Handled, "b", "a");
        add!(ForgeCasts::is_primitive, Handled, "b", "a");
        add!(ForgeCasts::as_primitive, Handled, "b", "a");
        add!(ForgeCasts::cast_primitive, Handled, "b", "a");
        add!(ForgeCasts::cast_array, Handled, "b", "a");
        add!(ForgeCasts::r#box, Handled, "b", "a");
        add!(ForgeStructs::r#box, Handled, "b", "a");
        add!(ForgeStructs::unbox, Handled, "b", "a");
        add!(ForgeStructs::new_deep, Handled, "", "a");
        add!(ForgeStructs::new_struct_array, Handled, "b", "a");
        add!(ForgeStructs::store_at, Handled, "bd");
        add!(ForgeStructs::store_local, Handled, "d", "c");
        add!(ForgeStructs::store_into, Handled, "bd");
        add!(ForgeStructs::address_of_field, Handled, "b", "a");
        add!(ForgeStructs::address_of_cell, Handled, "b", "a");
        add!(ForgeStructs::address_of_element, Handled, "bc", "a");
        add!(ForgeStructs::address_of_open_field, Handled, "b", "a");
        add!(ForgeStructs::store_plain_at, Handled, "bd");
        for (handler, r#type, operands) in ForgeLibrary::math_handlers() {
            add!(handler, Math, r#type, operands);
        }
        add!(ForgeOps::new_object, NewObject);
        add!(ForgeStructs::address_of_slot, AddressOfSlot);
        add!(ForgeStructs::address_of_static, AddressOfStatic);
        add!(ForgeStructs::element_struct, ElementStruct);
        add!(ForgeStructs::frame_struct, FrameStruct);
        add!(ForgeStructs::frame_struct_local, FrameStructLocal);
        add!(ForgeStructs::embedded, Embedded);
        add!(ForgeStructs::load_words, LoadWords);
        add!(ForgeStructs::save_words, SaveWords);
        add!(ForgeStructs::copy_words, CopyWords);
        add!(ForgeStructs::move_words, MoveWords);
        add!(ForgeOps::landing, Landing);
        add!(ForgeOps::throw_out, ThrowOut);
        add!(ForgeOps::throw_to, ThrowTo);
        add!(ForgeOps::rethrow, Rethrow);
        add!(ForgeOps::unreachable, Unreachable);
        add!(ForgeOps::r#return, Return);
        add!(ForgeOps::return_nothing, ReturnNothing);
        known
    }
}
