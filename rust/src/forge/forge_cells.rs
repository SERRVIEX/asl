use crate::forge::forge_ops::{ByteElement, IElement, IntElement, SingleElement};

/// What a value takes where it is kept in memory. Code works with a number as a whole word (a float as a double), and so
/// does everything that is not a plain struct.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ForgeCell {
    /// A whole word: a long, a double, a reference, or any field of a class.
    Word,

    /// A byte or a flag.
    Byte,

    /// An int or a char.
    Int,

    /// A float.
    Single,
}

/// Where a field is in what it belongs to: how many bytes from the object's header, or from the word before a plain
/// struct's first value, and what it takes there. One number, kept as a field's place by everything that looks fields up.
pub struct ForgeCells;

const CELL_BITS: i32 = 2;

impl ForgeCells {
    /// Set on the address of a value that takes less than a word: what reads through an address of an int may be given a
    /// local's, a whole word, or a struct's field.
    pub const NARROW: u64 = 1 << 62;

    pub const fn place(offset: i32, cell: ForgeCell) -> i32 {
        (offset << CELL_BITS) | cell as i32
    }

    #[inline(always)]
    pub const fn offset_of(place: i32) -> i32 {
        place >> CELL_BITS
    }

    #[inline(always)]
    pub const fn cell_of(place: i32) -> ForgeCell {
        match place & ((1 << CELL_BITS) - 1) {
            1 => ForgeCell::Byte,
            2 => ForgeCell::Int,
            3 => ForgeCell::Single,
            _ => ForgeCell::Word,
        }
    }

    /// The bytes a value takes, what its address is a multiple of too.
    pub const fn size_of(cell: ForgeCell) -> i32 {
        match cell {
            ForgeCell::Byte => 1,
            ForgeCell::Int | ForgeCell::Single => 4,
            ForgeCell::Word => 8,
        }
    }

    /// A value as code works with it.
    #[inline(always)]
    pub unsafe fn read(holder: *mut u64, place: i32) -> u64 {
        let at = (holder as *mut u8).offset(Self::offset_of(place) as isize);
        match Self::cell_of(place) {
            ForgeCell::Byte => ByteElement::load(at, 0),
            ForgeCell::Int => IntElement::load(at, 0),
            ForgeCell::Single => SingleElement::load(at, 0),
            ForgeCell::Word => *(at as *mut u64),
        }
    }

    #[inline(always)]
    pub unsafe fn write(holder: *mut u64, place: i32, word: u64) {
        let at = (holder as *mut u8).offset(Self::offset_of(place) as isize);
        match Self::cell_of(place) {
            ForgeCell::Byte => ByteElement::store(at, 0, word),
            ForgeCell::Int => IntElement::store(at, 0, word),
            ForgeCell::Single => SingleElement::store(at, 0, word),
            ForgeCell::Word => *(at as *mut u64) = word,
        }
    }

    /// The plain struct at a place, as code holds one: the word before its first value.
    #[inline(always)]
    pub unsafe fn inside(holder: *mut u64, place: i32) -> *mut u64 {
        (holder as *mut u8).offset(Self::offset_of(place) as isize - 8) as *mut u64
    }

    /// The whole words some bytes take.
    pub const fn words_of(bytes: i32) -> i32 {
        (bytes + 7) / 8
    }
}
