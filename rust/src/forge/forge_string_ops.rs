use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_pairs::{Any, INext};
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_strings::{is_surrogate_pair, ForgeStrings, ForgeTemporaries};
use crate::forge::sweeper::Sweeper;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::semantics::r#type::TypeKind;

/// The string instructions and intrinsics, each as the interpreter answers it (InterpreterStep, Intrinsics).
///
/// Operands as everywhere: A the destination word, B, C and D the sources (receiver, then arguments).
/// A fault (a null where the interpreter faults, an index outside a string) marks the frame and stops.
pub struct ForgeStringOps;

// A frame word (`f[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

// Where a span of units first holds another, ordinally (the C# `IndexOf(span, StringComparison.Ordinal)`)
fn find(text: &[u16], part: &[u16]) -> Option<usize> {
    if part.is_empty() {
        return Some(0);
    }

    if part.len() > text.len() {
        return None;
    }

    (0..=text.len() - part.len()).find(|&i| &text[i..i + part.len()] == part)
}

// A UTF-16 unit that is whitespace (the C# `char.IsWhiteSpace`)
fn is_white(unit: u16) -> bool {
    char::from_u32(unit as u32).is_some_and(char::is_whitespace)
}

// A UTF-16 unit cased one to one, as the invariant culture cases a span (a surrogate, or a letter whose case is not one
// unit, stays as it is)
fn cased(unit: u16, upper: bool) -> u16 {
    let Some(letter) = char::from_u32(unit as u32) else {
        return unit;
    };

    let mut mapped = [letter; 2];
    let mut count = 0;
    if upper {
        for c in letter.to_uppercase() {
            if count < 2 {
                mapped[count] = c;
            }

            count += 1;
        }
    } else {
        for c in letter.to_lowercase() {
            if count < 2 {
                mapped[count] = c;
            }

            count += 1;
        }
    }

    if count == 1 && (mapped[0] as u32) < 0x10000 {
        mapped[0] as u32 as u16
    } else {
        unit
    }
}

// The C# `long.GetHashCode()` (and `ulong`'s): its two halves xored
fn hash_of_long(value: u64) -> i32 {
    (value as i32) ^ ((value >> 32) as i32)
}

// Copies a piece of a text: most are a few letters, not worth a call
#[inline(always)]
unsafe fn put(to: *mut u16, piece: &[u16]) {
    let (from, count) = (piece.as_ptr(), piece.len());
    if count > 8 {
        std::ptr::copy_nonoverlapping(from, to, count);
    } else if count >= 4 {
        let last = (from.add(count - 4) as *const u64).read_unaligned();
        (to as *mut u64).write_unaligned((from as *const u64).read_unaligned());
        (to.add(count - 4) as *mut u64).write_unaligned(last);
    } else {
        for i in 0..count {
            *to.add(i) = *from.add(i);
        }
    }
}

impl ForgeStringOps {
    // ---- instructions ------------------------------------------------------------------------

    #[inline(never)]
    pub unsafe fn concat(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::concat_words::<false>(ip, f, &[(*ip).b, (*ip).c])
    }

    /// The compiler stores B frame offsets in text order. A negative offset encodes an integer
    /// as `!slot`, all other slots contain strings. The table belongs to the module.
    #[inline(never)]
    pub unsafe fn concat_many(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        debug_assert!((*ip).b > 0 && !(*ip).table.is_null());
        let words = std::slice::from_raw_parts((*ip).table.cast::<i32>(), (*ip).b as usize);
        Self::concat_words::<true>(ip, f, words)
    }

    // Specialize the two-string path so it needs neither a table nor integer checks.
    #[inline(always)]
    unsafe fn concat_words<const MIXED: bool>(ip: *mut ForgeInstruction, f: *mut u64, words: &[i32]) -> *mut ForgeInstruction {
        let mut length = 0usize;
        for &word in words {
            length += if MIXED && word < 0 {
                ForgeStrings::decimal_len(w!(f, !word) as i64)
            } else {
                ForgeStrings::span(Self::s(f, word)).len()
            };
            if length > i32::MAX as usize {
                return Self::fault(ip, f, "System.OutOfRangeException", "the string is too long");
            }
        }

        // Reserve can collect. Read sources from the frame again and leave the destination
        // untouched until every piece is copied, since it can also be an input.
        let made = ForgeStrings::reserve(f, length as i32);
        let units = ForgeStrings::units_mut(made);
        let mut end = length;
        let mut points = length;
        // Filling backwards lets each integer write its least significant digit first.
        for &word in words.iter().rev() {
            if MIXED && word < 0 {
                end = ForgeStrings::write_decimal(&mut units[..end], w!(f, !word) as i64);
                continue;
            }

            let text = Self::s(f, word);
            let piece = ForgeStrings::span(text);
            if piece.is_empty() {
                continue;
            }
            // Subtract pairs within the piece, then any new pair across its right boundary.
            // Null and empty pieces leave that boundary in place.
            points -= piece.len() - ForgeStrings::code_points(text) as usize;
            if end < length && is_surrogate_pair(piece[piece.len() - 1], units[end]) {
                points -= 1;
            }
            let start = end - piece.len();
            put(units.as_mut_ptr().add(start), piece);
            end = start;
        }
        debug_assert_eq!(end, 0);
        ForgeStrings::finish_counted(made, points);
        w!(f, (*ip).a) = made as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Equal as text; two nulls are equal, a null and any text (even empty) are not
    #[inline(never)]
    pub unsafe fn equal(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::equal_then::<Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn equal_then<N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if Self::same(Self::s(f, (*ip).b), Self::s(f, (*ip).c)) { 1 } else { 0 };
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn not_equal(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::not_equal_then::<Any>(ip, f)
    }

    #[inline(always)]
    pub unsafe fn not_equal_then<N: INext>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if Self::same(Self::s(f, (*ip).b), Self::s(f, (*ip).c)) { 0 } else { 1 };
        N::go(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn length(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::s(f, (*ip).b);
        if text.is_null() {
            return Self::fault(ip, f, "System.NullReferenceException", "the string was null");
        }

        w!(f, (*ip).a) = ForgeStrings::code_points(text) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn index(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::s(f, (*ip).b);
        let index = w!(f, (*ip).c) as i64;
        if text.is_null() || index < 0 || index >= ForgeStrings::code_points(text) as i64 {
            return if text.is_null() {
                Self::fault(ip, f, "System.NullReferenceException", "the string was null")
            } else {
                Self::fault(
                    ip,
                    f,
                    "System.OutOfRangeException",
                    &ForgeExceptions::outside(index, ForgeStrings::code_points(text) as i64, "a string"),
                )
            };
        }

        w!(f, (*ip).a) = ForgeStrings::char_at(text, index as i32) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // The code points of a string, as an int array; a null gives an empty one
    #[inline(never)]
    pub unsafe fn to_chars(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::s(f, (*ip).b);
        let count = if text.is_null() { 0 } else { ForgeStrings::code_points(text) };
        let array = Sweeper::allocate(f, 2 + (((count as i64 * 4) + 7) / 8), Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Char)));
        *array.add(1) = count as u64;
        let points = array.add(2) as *mut i32;
        let units = ForgeStrings::span(Self::s(f, (*ip).b));
        let mut at = 0usize;
        let mut i = 0usize;
        while i < units.len() {
            if i + 1 < units.len() && is_surrogate_pair(units[i], units[i + 1]) {
                *points.add(at) = 0x10000 + (((units[i] as i32) - 0xD800) << 10) + ((units[i + 1] as i32) - 0xDC00);
                at += 1;
                i += 1;
            } else {
                *points.add(at) = units[i] as i32;
                at += 1;
            }

            i += 1;
        }

        w!(f, (*ip).a) = array as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // A string of an int array's code points; one outside Unicode reads as the replacement character
    #[inline(never)]
    pub unsafe fn from_chars(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let mut text = String::new();
        if !array.is_null() {
            let points = array.add(2) as *mut i32;
            for i in 0..*array.add(1) as usize {
                let code = *points.add(i);
                if (0xD800..=0xDFFF).contains(&code) {
                    return Self::unsupported(ip, f, "a surrogate code point made text");
                }

                text.push(if (0..=0x10FFFF).contains(&code) { char::from_u32(code as u32).unwrap_or('\u{FFFD}') } else { '\u{FFFD}' });
            }
        }

        w!(f, (*ip).a) = ForgeStrings::make(f, text) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // ---- text of a value (StringOf) -----------------------------------------------------------

    #[inline(never)]
    pub unsafe fn of_long(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = ForgeStrings::of_long(f, w!(f, (*ip).b) as i64) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn of_bool(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // The two answers are constants: C and D are their words
        w!(f, (*ip).a) = if w!(f, (*ip).b) != 0 { w!(f, (*ip).c) } else { w!(f, (*ip).d) };
        ForgeInstruction::next(ip.add(1), f)
    }

    // A string as itself; none reads as "null" (C is that constant's word)
    #[inline(never)]
    pub unsafe fn of_string(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if w!(f, (*ip).b) != 0 { w!(f, (*ip).b) } else { w!(f, (*ip).c) };
        ForgeInstruction::next(ip.add(1), f)
    }

    // ToString of a reference: a string is itself, none is "null" (D); an object's own text is not
    // made here yet, so it is the interpreter's
    #[inline(never)]
    pub unsafe fn to_string_of_reference(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let block = Self::s(f, (*ip).b);
        if block.is_null() {
            w!(f, (*ip).a) = w!(f, (*ip).d);
            return ip.add(1);
        }

        if Sweeper::kind_of(*block) == Sweeper::KIND_BOX {
            w!(f, (*ip).a) = ForgeDynamic::text_of_box(f, block) as u64;
            return ip.add(1);
        }

        if !ForgeStrings::is_string(block) {
            // An object's fields, an array's items, as JSON
            return ForgeJSONObjects::describe(ip, f);
        }

        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn of_char(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let code = w!(f, (*ip).b) as i64;
        if !(0..=0x10FFFF).contains(&code) || (0xD800..=0xDFFF).contains(&code) {
            return Self::unsupported(ip, f, "a code point outside Unicode made text");
        }

        w!(f, (*ip).a) = ForgeStrings::of_char(f, code) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn of_real(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = RuntimeRules::text_of_real(f64::from_bits(w!(f, (*ip).b)));
        w!(f, (*ip).a) = ForgeStrings::make(f, text) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn of_single(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = RuntimeRules::text_of_single(f64::from_bits(w!(f, (*ip).b)) as f32);
        w!(f, (*ip).a) = ForgeStrings::make(f, text) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // An enum's member name, from a table of [count][value, name]..., or its number
    #[inline(never)]
    pub unsafe fn of_enum(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).b) as i64;
        let table = (*ip).table;
        for i in 0..*table as usize {
            if *table.add(1 + (i * 2)) == value {
                w!(f, (*ip).a) = *table.add(2 + (i * 2)) as u64;
                return ip.add(1);
            }
        }

        w!(f, (*ip).a) = ForgeStrings::of_long(f, value) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // ---- intrinsics -----------------------------------------------------------------------------

    #[inline(never)]
    pub unsafe fn to_upper(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::cased_copy(ip, f, true)
    }

    #[inline(never)]
    pub unsafe fn to_lower(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::cased_copy(ip, f, false)
    }

    #[inline(never)]
    pub unsafe fn trim(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = ForgeStrings::span(Self::s(f, (*ip).b));
        let mut from = 0;
        let mut to = text.len();
        while from < to && is_white(text[from]) {
            from += 1;
        }

        while to > from && is_white(text[to - 1]) {
            to -= 1;
        }

        w!(f, (*ip).a) = ForgeStrings::make(f, &text[from..to]) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Counted in UTF-16 units, clamped as the interpreter clamps
    // Indices are code points, as Length and CharAt count them: "🌾x".Substring(1, 1) is "x"
    #[inline(never)]
    pub unsafe fn substring(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let source = Self::s(f, (*ip).b);
        let text = ForgeStrings::span(source);
        let start = w!(f, (*ip).c) as i64;
        let count = w!(f, (*ip).d) as i64;
        let points = if source.is_null() { 0 } else { ForgeStrings::code_points(source) as i64 };
        let mut part: &[u16] = &[];
        if start >= 0 && start < points && count > 0 {
            let from = Self::units(source, text, start) as usize;
            let to = Self::units(source, text, start + std::cmp::min(count, points - start)) as usize;
            part = &text[from..to];
        }

        w!(f, (*ip).a) = ForgeStrings::make(f, part) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn index_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let source = Self::s(f, (*ip).b);
        let text = ForgeStrings::span(source);
        let unit = find(text, ForgeStrings::span(Self::s(f, (*ip).c)));
        w!(f, (*ip).a) = match unit {
            None => -1i64 as u64,
            Some(unit) => Self::points(source, text, unit as i32) as u64,
        };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn contains(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let found = find(ForgeStrings::span(Self::s(f, (*ip).b)), ForgeStrings::span(Self::s(f, (*ip).c))).is_some();
        w!(f, (*ip).a) = if found { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn starts_with(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let starts = ForgeStrings::span(Self::s(f, (*ip).b)).starts_with(ForgeStrings::span(Self::s(f, (*ip).c)));
        w!(f, (*ip).a) = if starts { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn ends_with(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let ends = ForgeStrings::span(Self::s(f, (*ip).b)).ends_with(ForgeStrings::span(Self::s(f, (*ip).c)));
        w!(f, (*ip).a) = if ends { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn replace(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut text = ForgeStrings::span(Self::s(f, (*ip).b));
        let old = ForgeStrings::span(Self::s(f, (*ip).c));
        let with = ForgeStrings::span(Self::s(f, (*ip).d));
        if old.is_empty() {
            return Self::unsupported(ip, f, "replacing the empty string");
        }

        let mut built: Vec<u16> = Vec::with_capacity(text.len());
        loop {
            match find(text, old) {
                None => {
                    built.extend_from_slice(text);
                    break;
                }
                Some(at) => {
                    built.extend_from_slice(&text[..at]);
                    built.extend_from_slice(with);
                    text = &text[at + old.len()..];
                }
            }
        }

        w!(f, (*ip).a) = ForgeStrings::make(f, built) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // separator.Join(parts): the receiver is the separator, the argument an array of strings
    #[inline(never)]
    pub unsafe fn join(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let separator = ForgeStrings::span(Self::s(f, (*ip).b));
        let parts = w!(f, (*ip).c) as *mut u64;
        let mut built: Vec<u16> = Vec::new();
        if !parts.is_null() {
            for i in 0..*parts.add(1) as usize {
                if i > 0 {
                    built.extend_from_slice(separator);
                }

                let part = *parts.add(2 + i) as *mut u64;
                if ForgeStrings::is_string(part) {
                    built.extend_from_slice(ForgeStrings::span(part));
                }
            }
        }

        w!(f, (*ip).a) = ForgeStrings::make(f, built) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // As the interpreter has it: the receiver is the separator, the argument the text split
    #[inline(never)]
    pub unsafe fn split(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        // text.Split(separator)
        let text: Vec<u16> = ForgeStrings::span(Self::s(f, (*ip).b)).to_vec();
        let separator: Vec<u16> = ForgeStrings::span(Self::s(f, (*ip).c)).to_vec();
        let mut parts: Vec<Vec<u16>> = Vec::new();
        if separator.is_empty() {
            parts.push(text);
        } else {
            let mut rest = &text[..];
            loop {
                match find(rest, &separator) {
                    None => {
                        parts.push(rest.to_vec());
                        break;
                    }
                    Some(at) => {
                        parts.push(rest[..at].to_vec());
                        rest = &rest[at + separator.len()..];
                    }
                }
            }
        }

        let array = Sweeper::allocate(f, 2 + parts.len() as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::String)));
        *array.add(1) = parts.len() as u64;
        ForgeTemporaries::hold(array);
        for (i, part) in parts.into_iter().enumerate() {
            *array.add(2 + i) = ForgeStrings::make(f, part) as u64;
        }

        ForgeTemporaries::release(1);
        w!(f, (*ip).a) = array as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // By code point; outside the string (or a null) it is 0, as in the interpreter
    #[inline(never)]
    pub unsafe fn char_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::s(f, (*ip).b);
        let index = w!(f, (*ip).c) as i64;
        w!(f, (*ip).a) = if !text.is_null() && index >= 0 && index < ForgeStrings::code_points(text) as i64 {
            ForgeStrings::char_at(text, index as i32) as u64
        } else {
            0
        };
        ForgeInstruction::next(ip.add(1), f)
    }

    // ToString of a string is the string; of a number, its digits
    #[inline(never)]
    pub unsafe fn identity(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = w!(f, (*ip).b);
        ForgeInstruction::next(ip.add(1), f)
    }

    // Equals and GetHashCode of a reference: as text for strings, by identity for anything else
    // `7.equals(other)` with `other` an `any`: a number is equal to a box of the same value, as two boxes are
    #[inline(never)]
    pub unsafe fn number_equals_box(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let right = Self::s(f, (*ip).c);
        let equal = Self::is_box(right) && *right.add(1) == w!(f, (*ip).b);
        w!(f, (*ip).a) = if equal { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn reference_equals(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = Self::same_value(Self::s(f, (*ip).b), Self::s(f, (*ip).c)) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub(crate) unsafe fn same_value(left: *mut u64, right: *mut u64) -> bool {
        if ForgeStrings::is_string(left) && ForgeStrings::is_string(right) {
            ForgeStrings::same(left, right)
        } else if Self::is_box(left) && Self::is_box(right) {
            *left.add(1) == *right.add(1)
        } else {
            left == right
        }
    }

    #[inline(never)]
    pub unsafe fn reference_hash(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = Self::hash_of(Self::s(f, (*ip).b)) as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    pub(crate) unsafe fn hash_of(block: *mut u64) -> i64 {
        if block.is_null() {
            0
        } else if ForgeStrings::is_string(block) {
            ForgeStrings::hash(block) as i64
        } else if Self::is_box(block) {
            hash_of_long(*block.add(1)) as i64
        } else {
            hash_of_long(block as u64) as i64
        }
    }

    // CompareTo of a reference: strings by their characters, boxed numbers by value, null first; an
    // object with no CompareTo of its own cannot be ordered
    #[inline(never)]
    pub unsafe fn reference_compare(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let left = Self::s(f, (*ip).b);
        let right = Self::s(f, (*ip).c);
        let order: i32 = if left.is_null() || right.is_null() {
            if left == right {
                0
            } else if left.is_null() {
                -1
            } else {
                1
            }
        } else if ForgeStrings::is_string(left) && ForgeStrings::is_string(right) {
            match ForgeStrings::span(left).cmp(ForgeStrings::span(right)) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        } else if Self::is_box(left) && Self::is_box(right) {
            let (mut a, mut real_a, mut float_a) = (0i64, 0f64, false);
            if !ForgeDynamic::number(left, &mut a, &mut real_a, &mut float_a) {
                a = *left.add(1) as i64;
                real_a = a as f64;
            }

            let (mut b, mut real_b, mut float_b) = (0i64, 0f64, false);
            if !ForgeDynamic::number(right, &mut b, &mut real_b, &mut float_b) {
                b = *right.add(1) as i64;
                real_b = b as f64;
            }

            if float_a || float_b {
                // double.CompareTo: NaN first, and equal to itself
                match real_a.partial_cmp(&real_b) {
                    Some(std::cmp::Ordering::Less) => -1,
                    Some(std::cmp::Ordering::Equal) => 0,
                    Some(std::cmp::Ordering::Greater) => 1,
                    None => {
                        if real_a.is_nan() && real_b.is_nan() {
                            0
                        } else if real_a.is_nan() {
                            -1
                        } else {
                            1
                        }
                    }
                }
            } else {
                a.cmp(&b) as i32
            }
        } else {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidOperationException",
                "these cannot be ordered: give the class a 'public function compareTo(other: T): int', or pass an ordering",
            );
        };

        w!(f, (*ip).a) = order.signum() as i64 as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn number_compare(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let a = w!(f, (*ip).b) as i64;
        let b = w!(f, (*ip).c) as i64;
        w!(f, (*ip).a) = (a.cmp(&b) as i32) as i64 as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn number_equals(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = if w!(f, (*ip).b) == w!(f, (*ip).c) { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(never)]
    pub unsafe fn number_hash(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        w!(f, (*ip).a) = hash_of_long(w!(f, (*ip).b)) as i64 as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    #[inline(always)]
    unsafe fn s(f: *mut u64, word: i32) -> *mut u64 {
        w!(f, word) as *mut u64
    }

    unsafe fn fault(ip: *mut ForgeInstruction, f: *mut u64, r#type: &str, message: &str) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, r#type, message)
    }

    unsafe fn unsupported(ip: *mut ForgeInstruction, f: *mut u64, what: &str) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.NotImplementedException", &(ForgeExceptions::UNSUPPORTED.to_string() + what))
    }

    pub(crate) unsafe fn same(left: *mut u64, right: *mut u64) -> bool {
        left == right || (!left.is_null() && !right.is_null() && ForgeStrings::same(left, right))
    }

    // ToUpper and ToLower: a string of as many units, each cased (C# `ToUpperInvariant` over the span)
    unsafe fn cased_copy(ip: *mut ForgeInstruction, f: *mut u64, upper: bool) -> *mut ForgeInstruction {
        let length = ForgeStrings::span(Self::s(f, (*ip).b)).len();
        let made = ForgeStrings::reserve(f, length as i32);
        let text = ForgeStrings::span(Self::s(f, (*ip).b));
        let units = ForgeStrings::units_mut(made);
        for i in 0..length {
            units[i] = cased(text[i], upper);
        }

        ForgeStrings::finish(made);
        w!(f, (*ip).a) = made as u64;
        ip.add(1)
    }

    // A code-point index as a UTF-16 offset: the same number when the text has no surrogate pairs
    unsafe fn units(source: *mut u64, text: &[u16], points: i64) -> i32 {
        if source.is_null() || ForgeStrings::code_points(source) as usize == text.len() {
            return points.clamp(0, text.len() as i64) as i32;
        }

        let mut unit = 0usize;
        let mut p = 0i64;
        while p < points && unit < text.len() {
            unit += if (0xD800..=0xDBFF).contains(&text[unit]) && unit + 1 < text.len() && (0xDC00..=0xDFFF).contains(&text[unit + 1]) {
                2
            } else {
                1
            };
            p += 1;
        }

        unit as i32
    }

    // A UTF-16 offset as a code-point index
    unsafe fn points(source: *mut u64, text: &[u16], units: i32) -> i64 {
        if source.is_null() || ForgeStrings::code_points(source) as usize == text.len() {
            return units as i64;
        }

        let mut points = 0i64;
        let mut unit = 0usize;
        while unit < units as usize {
            unit += if (0xD800..=0xDBFF).contains(&text[unit]) && unit + 1 < text.len() && (0xDC00..=0xDFFF).contains(&text[unit + 1]) {
                2
            } else {
                1
            };
            points += 1;
        }

        points
    }

    unsafe fn is_box(block: *mut u64) -> bool {
        !block.is_null() && Sweeper::kind_of(*block) == Sweeper::KIND_BOX
    }
}
