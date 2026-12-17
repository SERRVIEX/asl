use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::sweeper::Sweeper;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::MethodSymbol;

/// The standard library's ASL sources, embedded (the C# assembly's `lib/...` resources).
pub use crate::forge::forge_library_sources;

pub use crate::forge::forge_instruction::ForgeHandler;

/// The standard library's native work: what every one of its `extern`s is, each call one native instruction.
///
/// The library in ASL says what there is (`Math`, `Random`, `SHA256`, `Strings`...) and declares the
/// work `extern`; the work is here, one file a part: `.Math`, `.Text`, `.Security`, `.System`, `.Time`, `.IO`, `.Net`.
/// Where a call to an extern is lowered (`ForgeCompiler`) it asks [`ForgeLibrary::find`], by the extern's
/// qualified name, and by its signature as well when overloads share the name (`Random.range(ii)i`,
/// `Math.clamp(fff)f`); the call becomes one instruction: A the answer's word, B, C and D the arguments' (an
/// instance's receiver first).
///
/// Text is the script's own: UTF-16 on its heap, its length counted in code points. A string reads as empty when it is
/// null where the library read it so, and is a fault where it faulted. Anything made here is made on the script's heap,
/// and held (`ForgeTemporaries`) while something else is made.
pub struct ForgeLibrary;

impl ForgeLibrary {
    /// The handler for a library extern that is not math (`find_math` is), by its name and signature.
    pub fn find(method: &MethodSymbol, handler: &mut Option<ForgeHandler>) -> bool {
        let qualified = method.qualified_name();
        *handler = Self::by_name(&(qualified.to_string() + &Self::key(method)));
        if handler.is_none() {
            *handler = Self::by_name(&qualified);
        }

        handler.is_some()
    }

    // A method's signature as letters: `(ii)i` for range(min: int, max: int): int
    fn key(method: &MethodSymbol) -> String {
        let mut key = String::from("(");
        for parameter in method.parameters().iter() {
            key.push(Self::kind_letter(&parameter.r#type()));
        }

        key.push(')');
        key.push(Self::kind_letter(&method.return_type()));
        key
    }

    fn kind_letter(r#type: &ASLType) -> char {
        match r#type.kind() {
            TypeKind::Double => 'd',
            TypeKind::Float => 'f',
            TypeKind::Int => 'i',
            TypeKind::Long => 'l',
            TypeKind::Bool => 'b',
            TypeKind::Char => 'c',
            TypeKind::Byte => 'y',
            TypeKind::String => 's',
            TypeKind::Void => 'v',
            _ => 'p',
        }
    }

    fn by_name(name: &str) -> Option<ForgeHandler> {
        let mut handler = Self::system_named(name);
        if handler.is_none() {
            handler = Self::text_named(name);
        }

        if handler.is_none() {
            handler = Self::security_named(name);
        }

        if handler.is_none() {
            handler = Self::time_named(name);
        }

        if handler.is_none() {
            handler = Self::io_named(name);
        }

        if handler.is_none() {
            handler = Self::net_named(name);
        }

        if handler.is_none() {
            handler = Self::animated_named(name);
        }

        if handler.is_none() {
            handler = Self::reanimated_named(name);
        }

        if handler.is_none() {
            handler = Self::data_named(name);
        }

        if handler.is_none() {
            handler = Self::reflection_named(name);
        }

        handler
    }

    // ---- words in and out ---------------------------------------------------------------------------

    /// A frame word (Rust has no pointer indexing: `f[word]`).
    #[inline(always)]
    pub(crate) unsafe fn word(f: *mut u64, word: i32) -> u64 {
        *f.offset(word as isize)
    }

    /// A frame word written (`f[word] = value`).
    #[inline(always)]
    pub(crate) unsafe fn set_word(f: *mut u64, word: i32, value: u64) {
        *f.offset(word as isize) = value;
    }

    #[inline(always)]
    pub(crate) unsafe fn r#ref(f: *mut u64, word: i32) -> *mut u64 {
        Self::word(f, word) as *mut u64
    }

    #[inline(always)]
    pub(crate) unsafe fn answer(ip: *mut ForgeInstruction, f: *mut u64, value: u64) -> *mut ForgeInstruction {
        Self::set_word(f, (*ip).a, value);
        ip.add(1)
    }

    #[inline(always)]
    pub(crate) unsafe fn answer_long(ip: *mut ForgeInstruction, f: *mut u64, value: i64) -> *mut ForgeInstruction {
        Self::answer(ip, f, value as u64)
    }

    #[inline(always)]
    pub(crate) unsafe fn answer_bool(ip: *mut ForgeInstruction, f: *mut u64, value: bool) -> *mut ForgeInstruction {
        Self::answer(ip, f, if value { 1 } else { 0 })
    }

    #[inline(always)]
    pub(crate) unsafe fn answer_double(ip: *mut ForgeInstruction, f: *mut u64, value: f64) -> *mut ForgeInstruction {
        Self::answer(ip, f, value.to_bits())
    }

    // A float word holds the bits of the double it widens to
    #[inline(always)]
    pub(crate) unsafe fn answer_float(ip: *mut ForgeInstruction, f: *mut u64, value: f32) -> *mut ForgeInstruction {
        Self::answer(ip, f, (value as f64).to_bits())
    }

    pub(crate) unsafe fn answer_text(ip: *mut ForgeInstruction, f: *mut u64, text: &[u16]) -> *mut ForgeInstruction {
        Self::answer(ip, f, ForgeStrings::make(f, text) as u64)
    }

    /// Host text (`string`, here `&str`) as the script's UTF-16.
    pub(crate) unsafe fn answer_str(ip: *mut ForgeInstruction, f: *mut u64, text: &str) -> *mut ForgeInstruction {
        let units: Vec<u16> = text.encode_utf16().collect();
        Self::answer_text(ip, f, &units)
    }

    #[inline(always)]
    pub(crate) unsafe fn real(f: *mut u64, word: i32) -> f64 {
        f64::from_bits(Self::word(f, word))
    }

    #[inline(always)]
    pub(crate) unsafe fn single(f: *mut u64, word: i32) -> f32 {
        f64::from_bits(Self::word(f, word)) as f32
    }

    #[inline(never)]
    pub(crate) unsafe fn no_string(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the string was null")
    }

    #[inline(never)]
    pub(crate) unsafe fn no_array(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the array was null")
    }

    #[inline(never)]
    pub(crate) unsafe fn no_object(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.NullReferenceException", "the object was null")
    }

    // A byte[]'s bytes, as they lie (none for null)
    pub(crate) unsafe fn bytes<'a>(array: *mut u64) -> &'a [u8] {
        if array.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(array.add(2) as *const u8, *array.add(1) as usize)
        }
    }

    pub(crate) unsafe fn new_bytes(f: *mut u64, bytes: &[u8]) -> *mut u64 {
        let array = Sweeper::allocate(
            f,
            2 + ((bytes.len() as i64 + 7) / 8),
            Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Byte)),
        );
        *array.add(1) = bytes.len() as u64;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), array.add(2) as *mut u8, bytes.len());
        array
    }

    pub(crate) unsafe fn new_ints(f: *mut u64, values: &[i32]) -> *mut u64 {
        let array = Sweeper::allocate(
            f,
            2 + (((values.len() as i64 * 4) + 7) / 8),
            Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Int)),
        );
        *array.add(1) = values.len() as u64;
        std::ptr::copy_nonoverlapping(values.as_ptr(), array.add(2) as *mut i32, values.len());
        array
    }

    pub(crate) unsafe fn new_strings(f: *mut u64, parts: &[Vec<u16>]) -> *mut u64 {
        let array = Sweeper::allocate(
            f,
            2 + parts.len() as i64,
            Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::String)),
        );
        *array.add(1) = parts.len() as u64;
        ForgeTemporaries::hold(array);
        for (i, part) in parts.iter().enumerate() {
            *array.add(2 + i) = ForgeStrings::make(f, part) as u64;
        }

        ForgeTemporaries::release(1);
        array
    }

    // The code points of a text, as the script counts them: a pair is one, a lone surrogate is itself
    pub(crate) fn code_points(units: &[u16]) -> Vec<i32> {
        let mut points = Vec::with_capacity(units.len());
        let mut i = 0;
        while i < units.len() {
            if i + 1 < units.len() && is_surrogate_pair(units[i], units[i + 1]) {
                points.push(convert_to_utf32(units[i], units[i + 1]));
                i += 1;
            } else {
                points.push(units[i] as i32);
            }

            i += 1;
        }

        points
    }

    pub(crate) fn text_of(points: &[i32]) -> Vec<u16> {
        let mut text = Vec::with_capacity(points.len());
        for &point in points {
            if (0xD800..=0xDFFF).contains(&point) {
                text.push(point as u16);
            } else {
                push_utf32(&mut text, point);
            }
        }

        text
    }
}

// ---- UTF-16 as .NET's char and string have it (no Rust counterpart: Rust text is UTF-8 and cannot hold a lone
// surrogate, the script's text can) ----------------------------------------------------------------------------

/// `char.IsSurrogatePair`.
#[inline]
pub(crate) fn is_surrogate_pair(high: u16, low: u16) -> bool {
    (0xD800..=0xDBFF).contains(&high) && (0xDC00..=0xDFFF).contains(&low)
}

/// `char.ConvertToUtf32(high, low)`.
#[inline]
pub(crate) fn convert_to_utf32(high: u16, low: u16) -> i32 {
    (((high as i32 - 0xD800) << 10) | (low as i32 - 0xDC00)) + 0x10000
}

/// `char.ConvertFromUtf32`, appended (a code point past U+10FFFF or a surrogate as U+FFFD, where .NET throws).
pub(crate) fn push_utf32(text: &mut Vec<u16>, point: i32) {
    match char::from_u32(point as u32) {
        Some(c) => {
            let mut pair = [0u16; 2];
            text.extend_from_slice(c.encode_utf16(&mut pair));
        }
        None => text.push(0xFFFD),
    }
}

/// UTF-16 as host text, a lone surrogate as U+FFFD (`ReadOnlySpan<char>.ToString()`, as far as Rust text can).
pub(crate) fn to_host(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// Host text as UTF-16.
pub(crate) fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
