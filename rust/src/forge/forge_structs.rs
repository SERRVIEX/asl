use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_ops::{IFitInt, IFitReal};
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_runtime::bridge;
use crate::forge::forge_struct_storage::ForgeStructStorage;
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::semantics::symbol::TypeSymbol;

/// Structs and addresses, as the interpreter has them: a struct value has storage of its own,
/// copied field by field when assigned; an address is where a word lives (a frame slot, a field, a
/// static), for `ref` and `out` parameters and a struct method's `self`.
///
/// A class's struct fields and a struct array's elements are embedded in their owner's allocation.
/// Eligible locals live in the frame; other struct values have their own heap allocation. A copy is of the
/// words, and of the structs inside it into the copy's own (CopyDeep): a value all the way down, so
/// changing a struct inside the copy leaves the original's alone.
///
/// An address is never a reference the collector follows: it points into a frame, an object or a
/// static block, not at the start of anything the heap made.
pub struct ForgeStructs;

// A frame word (`f[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

impl ForgeStructs {
    /// A new object and its nested struct fields in one allocation.
    pub unsafe fn make(f: *mut u64, r#type: &TypeSymbol) -> *mut u64 {
        let layout = ForgeStructStorage::of(r#type);
        let made = Sweeper::allocate(f, layout.words, Sweeper::header(Sweeper::KIND_OBJECT, ForgeTypes::id(r#type) as u64));
        layout.initialize(made, made, false);
        made
    }

    /// The words of one object copied into another of the same class.
    pub unsafe fn copy(into: *mut u64, from: *mut u64) {
        let fields = (*ForgeTypes::infos().add((*from & 0xFFFFFFFF) as usize)).fields;
        for i in 1..=fields as usize {
            *into.add(i) = *from.add(i);
        }
    }

    // A new object of a class with struct fields (D: its id), the nested ones made with it
    pub unsafe fn new_deep(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = Self::make(f, &ForgeTypes::type_of((*ip).d)) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // An array of structs: B its length, D the struct's id; all elements share one allocation.
    pub unsafe fn new_struct_array(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let length = w!(f, (*ip).b) as i64;
        if length < 0 || length > i32::MAX as i64 {
            return ForgeExceptions::raise(ip, f, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        let element = ForgeTypes::type_of((*ip).d);
        w!(f, (*ip).a) = Self::make_array(f, length, (*ip).c as u32 as u64, &element) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn make_array(f: *mut u64, length: i64, info: u64, element: &TypeSymbol) -> *mut u64 {
        let layout = ForgeStructStorage::of(element);
        // Header + length, an ABI-compatible pointer per element, then owner pointer + storage per element.
        let words = length.checked_mul(2 + layout.words).and_then(|w| w.checked_add(2)).expect("a struct array too large");
        let array = Sweeper::allocate(f, words, Sweeper::header(Sweeper::KIND_ARRAY, info));
        *array.add(1) = length as u64;
        let mut next = array.add(2 + length as usize);
        for i in 0..length as usize {
            let value = next.add(1);
            layout.initialize(value, array, true);
            *array.add(2 + i) = value as u64;
            next = next.add(1 + layout.words as usize);
            if !f.is_null() {
                ForgeLimits::tick(f);
            }
        }

        array
    }

    // A struct assigned to where an address points (C: the word, when it is a slot of this frame; else
    // B holds the address): into the struct already there when it is of the same class, or a copy put there
    pub unsafe fn store_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        let at = if (*ip).c >= 0 { f.offset((*ip).c as isize) } else { w!(f, (*ip).b) as *mut u64 };
        if at.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        // A value all the way down: the structs inside it copied into the ones already there, not shared (one shared,
        // `copy.inner.v = 5` changed the struct it was copied from)
        let existing = *at as *mut u64;
        if !existing.is_null() && Sweeper::kind_of(*existing) == Sweeper::KIND_OBJECT && (*existing & 0xFFFFFFFF) == (*from & 0xFFFFFFFF) {
            Self::copy_deep(existing, from);
            return ip.add(1);
        }

        ForgeTemporaries::hold(from);
        let copy = Self::make(f, &ForgeTypes::type_of((*from & 0xFFFFFFFF) as i32));
        ForgeTemporaries::release(1);
        Self::copy_deep(copy, from);
        *at = copy as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct assigned into a struct object itself (B): its words copied in
    pub unsafe fn store_into(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        let into = w!(f, (*ip).b) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        if into.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        Self::copy_deep(into, from);
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct local kept in the frame: its block at word C (a header like an object's, then its B fields,
    // zeroed), never collected (the frame's own reference words cover its references); A gets its address,
    // so anything that takes the struct by address reads it where it is. D is its class.
    pub unsafe fn frame_struct(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = f.offset((*ip).c as isize);
        *block = Sweeper::IMMORTAL_BIT | Sweeper::header(Sweeper::KIND_OBJECT, (*ip).d as u64);
        for i in 1..=(*ip).b.max(0) as usize {
            *block.add(i) = 0;
        }

        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same for a struct local nothing takes the address of (only its fields are read and written,
    // one by one): compiled code keeps such fields in registers, so it is told apart from FrameStruct
    pub unsafe fn frame_struct_local(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = f.offset((*ip).c as isize);
        *block = Sweeper::IMMORTAL_BIT | Sweeper::header(Sweeper::KIND_OBJECT, (*ip).d as u64);
        for i in 1..=(*ip).b.max(0) as usize {
            *block.add(i) = 0;
        }

        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct put into an `any` (A, from the struct B points at): a copy of its own on the heap, the structs inside it
    // copied too, so changing the struct afterwards does not change what the `any` holds. It is an object of the
    // struct's class, so members, JSON and getType() read it as they read any object
    pub unsafe fn r#box(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).b) as *mut u64;
        if from.is_null() {
            w!(f, (*ip).a) = 0;
            return ip.add(1);
        }

        w!(f, (*ip).a) = Self::copied(f, from) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct read out of an `any` (A, from B): the object its box made, when it is one of the struct's class (C). A
    // store copies its words where it goes, so the box keeps its own
    pub unsafe fn unbox(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = w!(f, (*ip).b) as *mut u64;
        if block.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "unboxed a null");
        }

        if Sweeper::kind_of(*block) != Sweeper::KIND_OBJECT || (*block & 0xFFFFFFFF) as i32 != (*ip).c {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("{} is not a '{}'", ForgeDynamic::describe(block), ForgeTypes::type_of((*ip).c).name()),
            );
        }

        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct in the frame handed back: a copy of it on the heap (A, from the struct B points at), since
    // the frame is gone once the function returns
    pub unsafe fn materialize(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut from = w!(f, (*ip).b) as *mut u64;
        if from.is_null() || (*from & Sweeper::IMMORTAL_BIT) == 0 {
            w!(f, (*ip).a) = from as u64;
            return ip.add(1);
        }

        let copy = Self::make(f, &ForgeTypes::type_of((*from & 0xFFFFFFFF) as i32));
        from = w!(f, (*ip).b) as *mut u64;
        Self::copy_deep(copy, from);
        w!(f, (*ip).a) = copy as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Addresses: of a slot of this frame (C), of an object's field (B the object, C its word), of a static (Table)
    pub unsafe fn address_of_slot(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = f.offset((*ip).c as isize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn address_of_field(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).d)),
            );
        }

        w!(f, (*ip).a) = target.offset((*ip).c as isize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // An element of an array of eight-byte elements (references, structs, longs, doubles): B the array, C the index
    pub unsafe fn address_of_element(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return if array.is_null() {
                ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null")
            } else {
                ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(index, *array.add(1) as i64, "an array"))
            };
        }

        w!(f, (*ip).a) = array.add(2 + index as usize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn address_of_static(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = (*ip).table as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Loads and stores through an address (B), at the slot rules' widths
    pub unsafe fn load_at<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = w!(f, (*ip).b) as *mut i64;
        w!(f, (*ip).a) = TFit::fit(*at);
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn load_at_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = w!(f, (*ip).b) as *mut u64;
        w!(f, (*ip).a) = TFit::fit(f64::from_bits(*at));
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn store_at_word<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *(w!(f, (*ip).b) as *mut u64) = TFit::fit(w!(f, (*ip).d) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn store_at_word_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *(w!(f, (*ip).b) as *mut u64) = TFit::fit(f64::from_bits(w!(f, (*ip).d)));
        ForgeInstruction::next(ip.add(1), f)
    }

    /// A struct's copy of its own on the heap, the structs inside it copied too (what something live keeps
    /// `from` alive while it is made).
    pub unsafe fn copied(f: *mut u64, from: *mut u64) -> *mut u64 {
        let made = Self::make(f, &ForgeTypes::type_of((*from & 0xFFFFFFFF) as i32));
        Self::copy_deep(made, from);
        made
    }

    // The words of one struct copied into another of its class (made with its own nested structs), each nested struct's
    // words copied into the one already there: nothing is allocated, so nothing moves while it copies
    pub unsafe fn copy_deep(into: *mut u64, from: *mut u64) {
        let layout = bridge::layout(&ForgeTypes::type_of((*from & 0xFFFFFFFF) as i32));
        for i in 0..layout.shapes().len() {
            if layout.struct_fields()[i].is_some() && *into.add(1 + i) != 0 && *from.add(1 + i) != 0 {
                Self::copy_deep(*into.add(1 + i) as *mut u64, *from.add(1 + i) as *mut u64);
            } else {
                *into.add(1 + i) = *from.add(1 + i);
            }
        }
    }
}
