use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::sweeper::Sweeper;

/// Strings on ASL's heap: immutable UTF-16, as the interpreter's are, so every rule matches.
///
/// A string is its header (kind string, and how many code points it holds — what `Length` answers),
/// a word with its length in UTF-16 units, then the units. UTF-16 rather than code points because the
/// interpreter's strings are host strings: `Length` and indexing count code points, while
/// `Substring`, `IndexOf` and the rest count units, and keeping the same units keeps every one
/// of those answers the same — and lets the host's span routines run straight over this memory. The length is the
/// low half of its word; the high half keeps the text's hash once something asked for it.
///
/// A null string reads as empty where the interpreter reads it so (joining, comparing to text), and is a
/// fault where it faults (its length, an index into it).
pub struct ForgeStrings;

/// Whether two UTF-16 units are a surrogate pair (the C# `char.IsSurrogatePair`).
#[inline]
pub fn is_surrogate_pair(high: u16, low: u16) -> bool {
    (0xD800..=0xDBFF).contains(&high) && (0xDC00..=0xDFFF).contains(&low)
}

/// What [`ForgeStrings::make`] takes: UTF-16 units (a span of another string), or a host string (the C#
/// `ReadOnlySpan<char>` a `string` converts to).
pub trait ForgeText {
    fn units(self) -> Vec<u16>;

    /// Host text remains valid across a collection, so it can be encoded into the final string.
    fn host_text(&self) -> Option<&str> {
        None
    }
}

impl ForgeText for &[u16] {
    fn units(self) -> Vec<u16> {
        self.to_vec()
    }
}

impl ForgeText for &Vec<u16> {
    fn units(self) -> Vec<u16> {
        self.clone()
    }
}

impl ForgeText for Vec<u16> {
    fn units(self) -> Vec<u16> {
        self
    }
}

impl ForgeText for &str {
    fn units(self) -> Vec<u16> {
        self.encode_utf16().collect()
    }

    fn host_text(&self) -> Option<&str> {
        Some(self)
    }
}

impl ForgeText for &String {
    fn units(self) -> Vec<u16> {
        self.encode_utf16().collect()
    }

    fn host_text(&self) -> Option<&str> {
        Some(self)
    }
}

impl ForgeText for String {
    fn units(self) -> Vec<u16> {
        self.encode_utf16().collect()
    }

    fn host_text(&self) -> Option<&str> {
        Some(self)
    }
}

impl ForgeStrings {
    /// A string of these units, on the heap (may collect first): UTF-16 units, or a host string's.
    pub unsafe fn make(frame: *mut u64, text: impl ForgeText) -> *mut u64 {
        if let Some(host) = text.host_text() {
            return Self::make_text(frame, host);
        }
        // The units copied first: making the string can collect, and they may be another string's
        Self::copy_host_units(frame, &text.units())
    }

    /// The source must be owned by the host. Reserving the destination may collect VM strings.
    pub(super) unsafe fn copy_host_units(frame: *mut u64, units: &[u16]) -> *mut u64 {
        let made = Self::reserve(frame, units.len() as i32);
        Self::units_mut(made).copy_from_slice(units);
        Self::finish(made);
        made
    }

    /// Encode host-owned UTF-8 once, without a temporary UTF-16 vector or a final counting pass.
    pub unsafe fn make_text(frame: *mut u64, text: &str) -> *mut u64 {
        if text.is_ascii() {
            let made = Self::reserve(frame, text.len() as i32);
            for (unit, byte) in Self::units_mut(made).iter_mut().zip(text.bytes()) {
                *unit = byte as u16;
            }
            Self::finish_counted(made, text.len());
            return made;
        }

        let (units, points) = text.chars().fold((0usize, 0usize), |(n, p), c| (n + c.len_utf16(), p + 1));
        let made = Self::reserve(frame, units as i32);
        for (unit, encoded) in Self::units_mut(made).iter_mut().zip(text.encode_utf16()) {
            *unit = encoded;
        }
        Self::finish_counted(made, points);
        made
    }

    /// A string with room for this many units, to be filled and then [`finish`](ForgeStrings::finish)ed.
    pub unsafe fn reserve(frame: *mut u64, units: i32) -> *mut u64 {
        let made = Sweeper::allocate(frame, 2 + (((units as i64 * 2) + 7) / 8), Sweeper::header(Sweeper::KIND_STRING, 0));
        *made.add(1) = units as u64;
        made
    }

    /// The units of a reserved string, to be filled.
    pub unsafe fn units_mut<'a>(text: *mut u64) -> &'a mut [u16] {
        std::slice::from_raw_parts_mut(text.add(2) as *mut u16, *text.add(1) as u32 as usize)
    }

    /// Counts the code points of a filled string into its header.
    pub unsafe fn finish(text: *mut u64) {
        let units = ForgeStrings::span(text);
        let mut count = 0usize;
        let mut i = 0usize;
        while i < units.len() {
            count += 1;
            i += if i + 1 < units.len() && is_surrogate_pair(units[i], units[i + 1]) { 2 } else { 1 };
        }

        Self::finish_counted(text, count);
    }

    /// Commit a known code-point count without scanning the UTF-16 payload again.
    #[inline]
    pub(super) unsafe fn finish_counted(text: *mut u64, count: usize) {
        debug_assert!(count <= *text.add(1) as u32 as usize);
        // Preserve the collector's owner and size class above the kind and count.
        *text = (*text & !0xFFFFFFFFFFu64) | Sweeper::header(Sweeper::KIND_STRING, count as u32 as u64);
    }

    /// A string kept for as long as its module: a function's constant.
    pub unsafe fn constant(module: &ForgeModule, text: &str) -> *mut u64 {
        // Compile-time text: a lone surrogate's stand-in is the surrogate again
        let units: Vec<u16> = crate::semantics::literals::Literals::units(text);
        let made = module.allocate((2 + (((units.len() as i64 * 2) + 7) / 8)) as i32 * 8) as *mut u64;
        *made = Sweeper::IMMORTAL_BIT | Sweeper::header(Sweeper::KIND_STRING, 0);
        *made.add(1) = units.len() as u64;
        std::ptr::copy_nonoverlapping(units.as_ptr(), made.add(2) as *mut u16, units.len());
        ForgeStrings::finish(made);
        made
    }

    /// Its units; empty for null.
    #[inline]
    pub unsafe fn span<'a>(text: *mut u64) -> &'a [u16] {
        if text.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(text.add(2) as *const u16, *text.add(1) as u32 as usize)
        }
    }

    /// Its text as a host string (the C# `Span(text).ToString()`); empty for null.
    pub unsafe fn text(text: *mut u64) -> String {
        String::from_utf16_lossy(ForgeStrings::span(text))
    }

    /// How many code points it holds.
    #[inline]
    pub unsafe fn code_points(text: *mut u64) -> i32 {
        (*text & 0xFFFFFFFF) as i32
    }

    /// Whether a reference is a string (rather than an object or an array).
    #[inline]
    pub unsafe fn is_string(block: *mut u64) -> bool {
        !block.is_null() && Sweeper::kind_of(*block) == Sweeper::KIND_STRING
    }

    /// The code point at a code-point index (in range).
    pub unsafe fn char_at(text: *mut u64, index: i32) -> i32 {
        let units = ForgeStrings::span(text);
        if ForgeStrings::code_points(text) as usize == units.len() {
            return units[index as usize] as i32;
        }

        let mut at = 0i32;
        let mut i = 0usize;
        while i < units.len() {
            let pair = i + 1 < units.len() && is_surrogate_pair(units[i], units[i + 1]);
            if at == index {
                return if pair {
                    0x10000 + (((units[i] as i32) - 0xD800) << 10) + ((units[i + 1] as i32) - 0xDC00)
                } else {
                    units[i] as i32
                };
            }

            at += 1;
            i += if pair { 2 } else { 1 };
        }

        0
    }

    /// Decimal digits plus a possible minus sign. The unsigned magnitude includes i64::MIN.
    #[inline]
    pub(super) fn decimal_len(value: i64) -> usize {
        value.unsigned_abs().checked_ilog10().unwrap_or(0) as usize + 1 + usize::from(value < 0)
    }

    /// Write right-aligned digits into the unused prefix of a string and return the new prefix length.
    #[inline]
    pub(super) fn write_decimal(units: &mut [u16], value: i64) -> usize {
        let mut at = units.len();
        let mut n = value.unsigned_abs();
        loop {
            at -= 1;
            units[at] = b'0' as u16 + (n % 10) as u16;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if value < 0 {
            at -= 1;
            units[at] = b'-' as u16;
        }
        at
    }

    /// A number as the interpreter writes one.
    pub unsafe fn of_long(frame: *mut u64, value: i64) -> *mut u64 {
        let length = Self::decimal_len(value);
        let made = Self::reserve(frame, length as i32);
        let start = Self::write_decimal(Self::units_mut(made), value);
        debug_assert_eq!(start, 0);
        Self::finish_counted(made, length);
        made
    }

    /// A code point as text.
    pub unsafe fn of_char(frame: *mut u64, code: i64) -> *mut u64 {
        let letter = char::from_u32(code as u32).unwrap_or('\u{FFFD}');
        let mut pair = [0u16; 2];
        let units = letter.encode_utf16(&mut pair);
        ForgeStrings::make(frame, &*units)
    }

    /// The ordinal hash the host gives the same text, so a map hashes as it does in the interpreter.
    pub unsafe fn hash(text: *mut u64) -> i32 {
        // FNV-1a over the UTF-16 units: the same text hashes the same in every process (the runtime's
        // own string hash is randomized per process, so a hash kept anywhere would not survive a restart)
        // Worked out once for a string: kept above its length (0 for not yet)
        let mut hash = (*text.add(1) >> 32) as u32;
        if hash != 0 {
            return hash as i32;
        }

        hash = 2166136261;
        for &unit in ForgeStrings::span(text) {
            hash = (hash ^ unit as u32).wrapping_mul(16777619);
        }

        *text.add(1) |= (hash as u64) << 32;
        hash as i32
    }

    /// Whether two strings (neither null) hold the same text.
    pub unsafe fn same(left: *mut u64, right: *mut u64) -> bool {
        if left == right {
            return true;
        }

        let (a, b) = (*left.add(1), *right.add(1));
        if a as u32 != b as u32 || (a >> 32 != b >> 32 && a >> 32 != 0 && b >> 32 != 0) {
            return false;
        }

        // A word at a time (a name is two or three), the last one's units only
        let units = a as u32 as usize;
        if units > 64 {
            return ForgeStrings::span(left) == ForgeStrings::span(right);
        }

        let whole = 2 + (units >> 2);
        for i in 2..whole {
            if *left.add(i) != *right.add(i) {
                return false;
            }
        }

        let rest = units & 3;
        rest == 0 || (*left.add(whole) ^ *right.add(whole)) << (64 - rest * 16) == 0
    }
}

/// References held only by a handler between two allocations, kept alive by the collector.
pub struct ForgeTemporaries;

static HELD: ForgeGlobal<Vec<usize>> = ForgeGlobal::new(Vec::new);

impl ForgeTemporaries {
    /// Everything held now.
    pub fn all() -> &'static mut Vec<usize> {
        unsafe { &mut *HELD.get() }
    }

    pub fn hold(block: *mut u64) {
        unsafe { (*HELD.get()).push(block as usize) };
    }

    pub fn release(count: i32) {
        unsafe {
            let held = HELD.get();
            let keep = (*held).len() - count as usize;
            (*held).truncate(keep);
        }
    }

    /// Lets go of everything held after the first `count`.
    pub fn truncate(count: usize) {
        unsafe { (*HELD.get()).truncate(count) };
    }
}

#[cfg(test)]
mod tests {
    use super::ForgeStrings;

    #[test]
    fn decimal_writer_handles_signs_and_width_changes() {
        fn check(value: i64) {
            let mut units = [b'_' as u16; 24];
            let start = ForgeStrings::write_decimal(&mut units, value);
            assert_eq!(units.len() - start, ForgeStrings::decimal_len(value));
            assert_eq!(String::from_utf16(&units[start..]).unwrap(), value.to_string());
            assert!(units[..start].iter().all(|&unit| unit == b'_' as u16));
        }

        check(i64::MIN);
        check(i64::MAX);
        for exponent in 0..=18 {
            let power = 10_i64.pow(exponent);
            for value in [power - 1, power, power + 1] {
                check(value);
                check(-value);
            }
        }
    }
}
