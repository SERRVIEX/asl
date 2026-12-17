use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_ops::{IElement, IFitInt, IFitReal};
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_struct_storage::ForgeStructPlan;
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::semantics::symbol::TypeSymbol;

/// Structs and addresses, as the interpreter has them: a struct value has storage of its own,
/// copied field by field when assigned; an address is where a word lives (a frame slot, a field, a
/// static), for `ref` and `out` parameters.
///
/// A plain struct ([`RuntimeLayout::is_plain`]) is its values where it is kept: in its owner's words, an array's, a
/// static's or the frame's, or an allocation of its own. Code holds a pointer to the word before the first of them, and
/// its address is that same pointer. Nothing there says what it is, so every instruction that has to know is told. Any
/// other struct is an object, with a header, behind the word that holds it (ForgeStructStorage). A copy is of the words,
/// and of the structs behind them into the copy's own: a value all the way down, so changing a struct inside the copy
/// leaves the original's alone.
///
/// A pointer into an object or an array keeps all of it alive (Sweeper::mark_held); one into a frame or the statics is
/// nothing to the collector.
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
        Self::make_of(f, ForgeTypes::id(r#type))
    }

    /// The same, of the class with this id.
    pub unsafe fn make_of(f: *mut u64, id: i32) -> *mut u64 {
        let plan = Self::plan_of(id);
        let made = Sweeper::allocate(f, (*plan).words, Sweeper::header(Sweeper::KIND_OBJECT, id as u64));
        Self::embed(made, plan, made);
        made
    }

    /// Where the words of a class's objects are.
    #[inline(always)]
    unsafe fn plan_of(id: i32) -> *mut ForgeStructPlan {
        (*ForgeTypes::infos().add(id as u32 as usize)).plan
    }

    // The structs inside an object: each one's pointer, owner and header
    #[inline(always)]
    unsafe fn embed(block: *mut u64, plan: *const ForgeStructPlan, owner: *mut u64) {
        for nested in ForgeStructPlan::nested(plan) {
            let child = block.add(nested.offset as usize);
            *block.add(nested.field as usize) = child as u64;
            *child.sub(1) = owner as u64;
            *child = nested.header;
        }
    }

    // A new object of a class with struct fields (D: its id), the nested ones made with it
    #[inline(never)]
    pub unsafe fn new_deep(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = Self::make_of(f, (*ip).d) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // An array of structs: B its length, D the struct's id; all elements share one allocation.
    #[inline(never)]
    pub unsafe fn new_struct_array(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let length = w!(f, (*ip).b) as i64;
        if length < 0 || length > i32::MAX as i64 {
            return ForgeExceptions::raise(ip, f, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        w!(f, (*ip).a) = Self::make_array(f, length, (*ip).c as u32 as u64, (*ip).d) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn make_array(f: *mut u64, length: i64, info: u64, element: i32) -> *mut u64 {
        if info & Sweeper::ARRAY_OF_STRUCTS != 0 {
            let inline = Sweeper::allocate(f, 2 + ForgeArrays::words_for(info, length), Sweeper::header(Sweeper::KIND_ARRAY, info));
            *inline.add(1) = length as u64;
            return inline;
        }

        let plan = Self::plan_of(element);
        let header = Sweeper::header(Sweeper::KIND_OBJECT, element as u32 as u64) | Sweeper::EMBEDDED_BIT;
        // Header + length, a pointer per element, then owner pointer + storage per element.
        let words = length.checked_mul(2 + (*plan).words).and_then(|w| w.checked_add(2)).expect("a struct array too large");
        let array = Sweeper::allocate(f, words, Sweeper::header(Sweeper::KIND_ARRAY, info));
        *array.add(1) = length as u64;
        let mut value = array.wrapping_add(3 + length as usize);
        for i in 0..length as usize {
            *value.sub(1) = array as u64;
            *value = header;
            Self::embed(value, plan, array);
            *array.add(2 + i) = value as u64;
            value = value.wrapping_add(1 + (*plan).words as usize);
            if !f.is_null() {
                ForgeLimits::tick(f);
            }
        }

        array
    }

    // A struct with a header (D) assigned where an address points (B), of whatever class it turns out to be: into the
    // struct already there when it is one of that class, or a copy put there (a static's first, a generic's)
    #[inline(never)]
    pub unsafe fn store_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        Self::put(f, w!(f, (*ip).b) as *mut u64, from);
        ForgeInstruction::next(ip.add(1), f)
    }

    // A plain struct (D, of the class C) assigned where an address points (B) at the word of one behind it: a static
    // declared a type parameter
    #[inline(never)]
    pub unsafe fn store_plain_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        let at = w!(f, (*ip).b) as *mut u64;
        let existing = *at as *mut u64;
        if !existing.is_null() && *existing as u32 == (*ip).c as u32 {
            Self::r#move(existing, from, (*ForgeTypes::infos().add((*ip).c as usize)).bytes as usize);
        } else {
            *at = Self::boxed(f, from, (*ip).c) as u64;
        }

        ForgeInstruction::next(ip.add(1), f)
    }

    // The same into a local (C: its word)
    #[inline(never)]
    pub unsafe fn store_local(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        Self::put(f, f.offset((*ip).c as isize), from);
        ForgeInstruction::next(ip.add(1), f)
    }

    pub unsafe fn put(f: *mut u64, at: *mut u64, from: *mut u64) {
        let existing = *at as *mut u64;
        if !existing.is_null() && *existing as u32 == *from as u32 {
            Self::copy_deep(f, existing, from);
        } else {
            *at = Self::copied(f, from) as u64;
        }
    }

    // A plain struct (D) assigned to another (B), C bytes. From nothing, nothing is copied
    #[inline(never)]
    pub unsafe fn move_words(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        let into = w!(f, (*ip).b) as *mut u64;
        if into.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        Self::r#move(into, from, (*ip).c as usize);
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct (D) assigned into one (B), both with a header, of whatever class it turns out to be
    #[inline(never)]
    pub unsafe fn store_into(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).d) as *mut u64;
        let into = w!(f, (*ip).b) as *mut u64;
        if from.is_null() {
            return ip.add(1);
        }

        if into.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        Self::copy_deep(f, into, from);
        ForgeInstruction::next(ip.add(1), f)
    }

    /// The values of a plain struct copied over another's: both pointers to the word before the first.
    #[inline(always)]
    pub(crate) unsafe fn r#move(into: *mut u64, from: *mut u64, bytes: usize) {
        let words = bytes / 8;
        for at in 1..=words {
            into.add(at).write_unaligned(from.add(at).read_unaligned());
        }

        let (into, from) = (into.add(1) as *mut u8, from.add(1) as *const u8);
        let mut at = words * 8;
        if bytes & 4 != 0 {
            (into.add(at) as *mut u32).write_unaligned((from.add(at) as *const u32).read_unaligned());
            at += 4;
        }

        while at < bytes {
            *into.add(at) = *from.add(at);
            at += 1;
        }
    }

    // A struct kept a word a value in the frame (from word C on) assigned from a pointer to one (B): Table the places of
    // its D values. With A 1, from what may be nothing (a static read before it is first set): then not at all
    #[inline(never)]
    pub unsafe fn load_words(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).b) as *mut u64;
        if from.is_null() {
            return if (*ip).a != 0 {
                ip.add(1)
            } else {
                ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied from nothing")
            };
        }

        let places = (*ip).table as *const i32;
        let into = f.offset((*ip).c as isize + 1);
        for i in 0..(*ip).d as usize {
            *into.add(i) = ForgeCells::read(from, *places.add(i));
        }

        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct (B) assigned from one kept a word a value in the frame (from word D on): Table the places of its C values
    #[inline(never)]
    pub unsafe fn save_words(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let into = w!(f, (*ip).b) as *mut u64;
        if into.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", "a struct was copied into nothing");
        }

        let places = (*ip).table as *const i32;
        let from = f.offset((*ip).d as isize + 1);
        for i in 0..(*ip).c as usize {
            ForgeCells::write(into, *places.add(i), *from.add(i));
        }

        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct kept in the frame (from word A on, C words) assigned from another one kept there (from word B)
    #[inline(never)]
    pub unsafe fn copy_words(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::r#move(f.offset((*ip).a as isize), f.offset((*ip).b as isize), (*ip).c as usize * 8);
        ForgeInstruction::next(ip.add(1), f)
    }

    // The struct in an object's own words (A), from the object (B): it is C bytes on from it
    #[inline(never)]
    pub unsafe fn embedded(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).table as usize as i32)),
            );
        }

        w!(f, (*ip).a) = (target as *mut u8).offset((*ip).c as isize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct kept in the frame, from word C on: its B words zeroed, and A its pointer, so anything that takes the
    // struct reads it where it is. Never collected: the frame's own reference words cover its references
    #[inline(never)]
    pub unsafe fn frame_struct(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = f.offset((*ip).c as isize);
        std::ptr::write_bytes(block.add(1), 0, (*ip).b as usize);
        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same for a struct nothing takes the address of (its words are only read and written where they are, and copied):
    // there is nothing to it but them, which compiled code keeps in registers
    #[inline(never)]
    pub unsafe fn frame_struct_local(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        std::ptr::write_bytes(f.offset((*ip).c as isize).add(1), 0, (*ip).b as usize);
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct put into an `any` (A, from the struct B points at, of the class C, 0 for one whose header says): a copy of
    // its own on the heap, the structs inside it copied too, so changing the struct afterwards does not change what the `any` holds. It is an object of the
    // struct's class, so members, JSON and getType() read it as they read any object
    #[inline(never)]
    pub unsafe fn r#box(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let from = w!(f, (*ip).b) as *mut u64;
        if from.is_null() {
            w!(f, (*ip).a) = 0;
            return ip.add(1);
        }

        let class = if (*ip).c != 0 { (*ip).c } else { *from as i32 };
        w!(f, (*ip).a) = Self::boxed(f, from, class) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A struct read out of an `any` (A, from B): the object its box made, when it is one of the struct's class (C). A
    // store copies its words where it goes, so the box keeps its own
    #[inline(never)]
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

    // Addresses: of a slot of this frame (C), of an object's field (B the object, C its word), of a static (Table), and of a
    // plain struct's field that takes less than a word (B the struct, C the bytes into it), which says so
    #[inline(never)]
    pub unsafe fn address_of_slot(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = f.offset((*ip).c as isize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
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

    #[inline(never)]
    pub unsafe fn address_of_cell(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u8;
        if target.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).d)),
            );
        }

        w!(f, (*ip).a) = target.offset((*ip).c as isize) as u64 | ForgeCells::NARROW;
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same of a field declared a type parameter: a plain struct there is an address already, behind the word
    #[inline(never)]
    pub unsafe fn address_of_open_field(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        if target.is_null() {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.NullReferenceException",
                &format!("'{}' was read through a null", ForgeExceptions::name_of((*ip).d)),
            );
        }

        let at = target.offset((*ip).c as isize);

        // Whether the word of the object points at a plain struct of its own
        let is_plain = ForgeStructPlan::nested(Self::plan_of(*target as i32)).iter().any(|n| n.field == (*ip).c as i64 && n.plain != 0);
        w!(f, (*ip).a) = if is_plain { *at } else { at as u64 };
        ForgeInstruction::next(ip.add(1), f)
    }

    // An element of an array of plain structs (A): B the array, C the index, D the bytes of each
    #[inline(never)]
    pub unsafe fn element_struct(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return Self::no_element(ip, f, array, index);
        }

        w!(f, (*ip).a) = (array.add(1) as *mut u8).add(index as usize * (*ip).d as usize) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    unsafe fn no_element(ip: *mut ForgeInstruction, f: *mut u64, array: *mut u64, index: i64) -> *mut ForgeInstruction {
        if array.is_null() {
            ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null")
        } else {
            ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(index, *array.add(1) as i64, "an array"))
        }
    }

    // The address of an element of an array of eight-byte elements (references, longs, doubles) or of structs: B the
    // array, C the index
    #[inline(never)]
    pub unsafe fn address_of_element(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let index = w!(f, (*ip).c) as i64;
        if array.is_null() || index as u64 >= *array.add(1) {
            return Self::no_element(ip, f, array, index);
        }

        w!(f, (*ip).a) = if *array & Sweeper::ARRAY_OF_STRUCTS != 0 { ForgeArrays::place(array, index) } else { array.add(2 + index as usize) } as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn address_of_static(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = (*ip).table as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Loads and stores through an address (B), at the slot rules' widths
    #[inline(never)]
    pub unsafe fn load_at<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = w!(f, (*ip).b) as *mut i64;
        w!(f, (*ip).a) = TFit::fit(*at);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn load_at_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let at = w!(f, (*ip).b) as *mut u64;
        w!(f, (*ip).a) = TFit::fit(f64::from_bits(*at));
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_at_word<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *(w!(f, (*ip).b) as *mut u64) = TFit::fit(w!(f, (*ip).d) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_at_word_real<TFit: IFitReal>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        *(w!(f, (*ip).b) as *mut u64) = TFit::fit(f64::from_bits(w!(f, (*ip).d)));
        ForgeInstruction::next(ip.add(1), f)
    }

    // The same of what may take less than a word where the address points, which then says so
    #[inline(never)]
    pub unsafe fn load_at_cell<TElement: IElement, TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = TFit::fit(Self::cell_at::<TElement>(w!(f, (*ip).b)) as i64);
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn store_at_cell<TElement: IElement>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::put_at::<TElement>(w!(f, (*ip).b), w!(f, (*ip).d));
        ForgeInstruction::next(ip.add(1), f)
    }

    /// What an address points at, as code works with it.
    #[inline(always)]
    pub(crate) unsafe fn cell_at<TElement: IElement>(address: u64) -> u64 {
        if address & ForgeCells::NARROW != 0 {
            TElement::load((address & !ForgeCells::NARROW) as *mut u8, 0)
        } else {
            *(address as *const u64)
        }
    }

    /// A value put where an address points.
    #[inline(always)]
    pub(crate) unsafe fn put_at<TElement: IElement>(address: u64, value: u64) {
        if address & ForgeCells::NARROW != 0 {
            TElement::store((address & !ForgeCells::NARROW) as *mut u8, 0, value);
            return;
        }

        // A whole word holds what the value is once narrowed
        let mut narrowed = 0u64;
        let at = &raw mut narrowed as *mut u8;
        TElement::store(at, 0, value);
        *(address as *mut u64) = TElement::load(at, 0);
    }

    /// A struct's copy of its own on the heap, the structs inside it copied too: its class is the one its header says.
    pub unsafe fn copied(f: *mut u64, from: *mut u64) -> *mut u64 {
        Self::boxed(f, from, *from as i32)
    }

    /// The same of any struct of a class, one with no header too.
    pub unsafe fn boxed(f: *mut u64, from: *mut u64, id: i32) -> *mut u64 {
        ForgeTemporaries::hold(from);
        let made = Self::make_of(f, id);
        let plan = Self::plan_of(id);
        if (*plan).nested_count == 0 {
            Self::r#move(made, from, (*ForgeTypes::infos().add(id as usize)).bytes as usize);
        } else {
            Self::copy_loose(f, made, from, Self::plan_of(*from as i32));
        }

        ForgeTemporaries::release(1);
        made
    }

    /// The words of one struct copied into another, both with headers, each struct's behind it into the one already there.
    pub unsafe fn copy_deep(f: *mut u64, into: *mut u64, from: *mut u64) {
        let plan = Self::plan_of(*from as i32);
        if (*plan).nested_count == 0 {
            Self::r#move(into, from, (*ForgeTypes::infos().add(*from as u32 as usize)).bytes as usize);
        } else {
            Self::copy_loose(f, into, from, plan);
        }
    }

    /// What an object's field holds, as anything that can be held by itself: a struct in the object's own words as a copy
    /// of its own, anything else the word.
    pub(crate) unsafe fn read_field(f: *mut u64, target: *mut u64, layout: &RuntimeLayout, index: usize) -> u64 {
        let place = layout.places()[index];
        match &layout.struct_fields()[index] {
            Some(held) if layout.inline()[index] => Self::boxed(f, ForgeCells::inside(target, place), ForgeTypes::id(held)) as u64,
            _ => ForgeCells::read(target, place),
        }
    }

    /// A word put into an object's field; a struct (one with a header) copied over the one there.
    pub(crate) unsafe fn write_field(f: *mut u64, target: *mut u64, layout: &RuntimeLayout, index: usize, word: u64) {
        let place = layout.places()[index];
        match &layout.struct_fields()[index] {
            None => ForgeCells::write(target, place, word),
            Some(_) if word == 0 => {}
            Some(held) if layout.inline()[index] => Self::r#move(ForgeCells::inside(target, place), word as *mut u64, RuntimeLayout::of(held).bytes() as usize),
            Some(_) => Self::put(f, target.add(ForgeCells::offset_of(place) as usize / 8), word as *mut u64),
        }
    }

    /// An element of an array of structs as a copy of its own.
    pub(crate) unsafe fn read_element(f: *mut u64, array: *mut u64, index: i64) -> *mut u64 {
        if *array & Sweeper::ARRAY_OF_STRUCTS != 0 {
            Self::boxed(f, ForgeArrays::place(array, index), ForgeArrays::struct_of(*array))
        } else {
            Self::copied(f, *array.add(2 + index as usize) as *mut u64)
        }
    }

    /// A struct (one with a header) copied over an element of an array of structs.
    pub(crate) unsafe fn write_element(f: *mut u64, array: *mut u64, index: i64, from: *mut u64) {
        if from.is_null() {
            return;
        }

        if *array & Sweeper::ARRAY_OF_STRUCTS != 0 {
            Self::r#move(ForgeArrays::place(array, index), from, ForgeArrays::stride_of(*array) as usize);
        } else {
            Self::put(f, array.add(2 + index as usize), from);
        }
    }

    // With a generic struct somewhere inside: what is there may be of another class than what it is given, and is then a
    // copy of its own
    unsafe fn copy_loose(f: *mut u64, into: *mut u64, from: *mut u64, plan: *const ForgeStructPlan) {
        ForgeTemporaries::hold(into);
        let nested = ForgeStructPlan::nested(plan);
        let fields = ForgeCells::words_of((*ForgeTypes::infos().add(*from as u32 as usize)).bytes) as i64;
        let mut inside = 0;
        for at in 1..=fields {
            while inside < nested.len() && nested[inside].field < at {
                inside += 1;
            }

            let word = at as usize;
            if inside >= nested.len() || nested[inside].field != at {
                *into.add(word) = *from.add(word);
            } else if *from.add(word) != 0 {
                Self::put(f, into.add(word), *from.add(word) as *mut u64);
            }
        }

        ForgeTemporaries::release(1);
    }
}
