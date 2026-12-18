use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{to_host, ForgeHandler, ForgeLibrary};
use crate::forge::forge_strings::ForgeStrings;

/// Text's externs: `Strings`, `Numbers`, `Format`, `Char`.
impl ForgeLibrary {
    // The longest text a call makes: past it the answer is an exception, not a process out of memory
    const LONGEST_TEXT: i64 = 1 << 30;

    pub(crate) fn text_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.Text.Strings.isEmpty" => Self::strings_is_empty,
            "System.Text.Strings.repeat" => Self::strings_repeat,
            "System.Text.Strings.padLeft" => Self::strings_pad_left,
            "System.Text.Strings.padRight" => Self::strings_pad_right,
            "System.Text.Strings.lastIndexOf" => Self::strings_last_index_of,
            "System.Text.Strings.trimStart" => Self::strings_trim_start,
            "System.Text.Strings.trimEnd" => Self::strings_trim_end,
            "System.Text.Strings.slice" => Self::strings_slice,
            "System.Text.Strings.reverse" => Self::strings_reverse,
            "System.Text.Strings.compare" => Self::strings_compare,
            "System.Text.Strings.isBlankText" => Self::strings_is_blank_text,
            "System.Text.Strings.lines" => Self::strings_lines,

            "System.Text.Numbers.fixed" => Self::numbers_fixed,
            "System.Text.Numbers.isWhole" => Self::numbers_is_whole,
            "System.Text.Numbers.whole" => Self::numbers_whole,
            "System.Text.Numbers.isReal" => Self::numbers_is_real,
            "System.Text.Numbers.real" => Self::numbers_real,

            "System.Format.ofReal" => Self::format_real,
            "System.Format.ofWhole" => Self::format_whole,
            "System.Format.aligned" => Self::format_aligned,

            "System.Char.isLetter" => Self::char_is_letter,
            "System.Char.isWhiteSpace" => Self::char_is_white_space,
            "System.Char.isUpper" => Self::char_is_upper,
            "System.Char.isLower" => Self::char_is_lower,
            "System.Char.isPunctuation" => Self::char_is_punctuation,
            "System.Char.toUpper" => Self::char_to_upper,
            "System.Char.toLower" => Self::char_to_lower,
            _ => return None,
        };
        Some(handler)
    }

    // ---- Strings --------------------------------------------------------------------------------------

    // White space as `trim()` has it: Unicode's (spaces of every width, tabs, line endings)
    pub(crate) fn is_blank(c: u16) -> bool {
        char::from_u32(c as u32).is_some_and(char::is_whitespace)
    }

    unsafe fn too_long(ip: *mut ForgeInstruction, f: *mut u64, units: i64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(
            ip,
            f,
            "System.OutOfRangeException",
            &format!("a text of {} characters is longer than one can be", units),
        )
    }

    #[inline(never)]
    unsafe fn strings_is_empty(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        Self::answer_bool(ip, f, text.is_null() || *text.add(1) == 0)
    }

    #[inline(never)]
    unsafe fn strings_repeat(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = ForgeStrings::span(Self::r#ref(f, (*ip).b));
        let times = Self::word(f, (*ip).c) as i64;
        if times <= 0 || text.is_empty() {
            return Self::answer_text(ip, f, &[]);
        }

        if times > Self::LONGEST_TEXT / text.len() as i64 {
            return Self::too_long(ip, f, text.len() as i64 * times.min(Self::LONGEST_TEXT));
        }

        let mut built = Vec::with_capacity(text.len() * times as usize);
        for _ in 0..times {
            built.extend_from_slice(text);
        }

        Self::answer_text(ip, f, &built)
    }

    // To exactly the width, in code points: the pad repeated and cut where the width is reached (a pad of "xy" makes
    // "a" four wide as "xyxa"); an empty pad pads nothing
    unsafe fn padded(ip: *mut ForgeInstruction, f: *mut u64, left: bool) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::no_string(ip, f);
        }

        let width = Self::word(f, (*ip).c) as i64;
        let length = ForgeStrings::code_points(text) as i64;
        let pad = Self::code_points(ForgeStrings::span(Self::r#ref(f, (*ip).d)));
        if length >= width || pad.is_empty() {
            return Self::answer(ip, f, text as u64);
        }

        if width - length > Self::LONGEST_TEXT {
            return Self::too_long(ip, f, width);
        }

        let mut fill = vec![0i32; (width - length) as usize];
        for (i, point) in fill.iter_mut().enumerate() {
            *point = pad[i % pad.len()];
        }

        let padding = Self::text_of(&fill);
        let own = ForgeStrings::span(text);
        let mut made = Vec::with_capacity(padding.len() + own.len());
        if left {
            made.extend_from_slice(&padding);
            made.extend_from_slice(own);
        } else {
            made.extend_from_slice(own);
            made.extend_from_slice(&padding);
        }

        Self::answer_text(ip, f, &made)
    }

    #[inline(never)]
    unsafe fn strings_pad_left(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::padded(ip, f, true)
    }

    #[inline(never)]
    unsafe fn strings_pad_right(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::padded(ip, f, false)
    }

    // The last place `part` starts, in code points, or -1 (an empty part is found at the end)
    #[inline(never)]
    unsafe fn strings_last_index_of(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        let part = Self::r#ref(f, (*ip).c);
        if text.is_null() || part.is_null() {
            return Self::answer_long(ip, f, -1);
        }

        let all = Self::code_points(ForgeStrings::span(text));
        let wanted = Self::code_points(ForgeStrings::span(part));
        let mut start = all.len() as i64 - wanted.len() as i64;
        while start >= 0 {
            let at = start as usize;
            if all[at..at + wanted.len()] == wanted[..] {
                return Self::answer_long(ip, f, start);
            }

            start -= 1;
        }

        Self::answer_long(ip, f, -1)
    }

    #[inline(never)]
    unsafe fn strings_trim_start(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::answer(ip, f, 0);
        }

        let units = ForgeStrings::span(text);
        let start = units.iter().position(|&c| !Self::is_blank(c)).unwrap_or(units.len());
        let trimmed: Vec<u16> = units[start..].to_vec();
        Self::answer_text(ip, f, &trimmed)
    }

    #[inline(never)]
    unsafe fn strings_trim_end(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::answer(ip, f, 0);
        }

        let units = ForgeStrings::span(text);
        let end = units.iter().rposition(|&c| !Self::is_blank(c)).map_or(0, |at| at + 1);
        let trimmed: Vec<u16> = units[..end].to_vec();
        Self::answer_text(ip, f, &trimmed)
    }

    // From `start` (from the end when negative), at most `count`, clamped rather than refused; in code points
    #[inline(never)]
    unsafe fn strings_slice(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::answer(ip, f, 0);
        }

        let points = Self::code_points(ForgeStrings::span(text));
        let mut start = Self::word(f, (*ip).c) as i64;
        let count = Self::word(f, (*ip).d) as i64;
        if start < 0 {
            start += points.len() as i64;
        }

        if start < 0 {
            start = 0;
        }

        if start >= points.len() as i64 || count <= 0 {
            return Self::answer_text(ip, f, &[]);
        }

        let take = count.min(points.len() as i64 - start);
        Self::answer_text(ip, f, &Self::text_of(&points[start as usize..(start + take) as usize]))
    }

    // Code point by code point, backwards
    #[inline(never)]
    unsafe fn strings_reverse(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::answer(ip, f, 0);
        }

        let mut points = Self::code_points(ForgeStrings::span(text));
        points.reverse();
        Self::answer_text(ip, f, &Self::text_of(&points))
    }

    // The first code points that differ, as a difference; else the lengths'. Null sorts first
    #[inline(never)]
    unsafe fn strings_compare(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let a = Self::r#ref(f, (*ip).b);
        let b = Self::r#ref(f, (*ip).c);
        if a.is_null() || b.is_null() {
            let order = if a.is_null() && b.is_null() { 0 } else if a.is_null() { -1 } else { 1 };
            return Self::answer_long(ip, f, order);
        }

        let left = Self::code_points(ForgeStrings::span(a));
        let right = Self::code_points(ForgeStrings::span(b));
        let shortest = left.len().min(right.len());
        for i in 0..shortest {
            if left[i] != right[i] {
                return Self::answer_long(ip, f, (left[i] - right[i]) as i64);
            }
        }

        Self::answer_long(ip, f, left.len() as i64 - right.len() as i64)
    }

    #[inline(never)]
    unsafe fn strings_is_blank_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        for &unit in ForgeStrings::span(Self::r#ref(f, (*ip).b)) {
            if !Self::is_blank(unit) {
                return Self::answer_bool(ip, f, false);
            }
        }

        Self::answer_bool(ip, f, true)
    }

    // Split on either line ending (a CRLF one ending); a trailing ending makes no last empty line
    #[inline(never)]
    unsafe fn strings_lines(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = ForgeStrings::span(Self::r#ref(f, (*ip).b));
        let mut lines: Vec<Vec<u16>> = Vec::new();
        let mut start = 0;
        let mut at = 0;
        while at < text.len() {
            let here = text[at];
            if here == '\n' as u16 || here == '\r' as u16 {
                lines.push(text[start..at].to_vec());
                if here == '\r' as u16 && at + 1 < text.len() && text[at + 1] == '\n' as u16 {
                    at += 1;
                }

                start = at + 1;
            }

            at += 1;
        }

        if start < text.len() {
            lines.push(text[start..].to_vec());
        }

        Self::answer(ip, f, Self::new_strings(f, &lines) as u64)
    }

    // ---- Numbers ------------------------------------------------------------------------------------------

    // Exactly `places` after the point (0 to 100), rounded from the double's exact value
    // it: 1.995 (a little above, as a double) is 2.00, 9.995 (a little below) 9.99, and an exact half away from zero
    // (0.125 is 0.13, 2.5 is 3). Any size; NaN and the infinities as they are
    // named; a negative zero is 0
    #[inline(never)]
    unsafe fn numbers_fixed(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut value = Self::real(f, (*ip).b);
        let places = (Self::word(f, (*ip).c) as i64).clamp(0, 100) as usize;
        if value == 0.0 {
            value = 0.0;
        }

        if !Self::is_half_at(value, places as i32) {
            return Self::answer_str(ip, f, &fixed_invariant(value, places));
        }

        // An exact half: its digits one place further end in the 5, and the last kept one goes up, carrying
        let longer = fixed_invariant(value.abs(), places + 1);
        let cut = if places == 0 { 2 } else { 1 };
        let mut digits: Vec<char> = longer.chars().collect();
        digits.truncate(digits.len() - cut);
        let mut at = digits.len() as i64 - 1;
        while at >= 0 && (digits[at as usize] == '9' || digits[at as usize] == '.') {
            if digits[at as usize] == '9' {
                digits[at as usize] = '0';
            }

            at -= 1;
        }

        let rounded: String = if at >= 0 {
            let at = at as usize;
            let mut made: String = digits[..at].iter().collect();
            made.push((digits[at] as u8 + 1) as char);
            made.extend(&digits[at + 1..]);
            made
        } else {
            "1".to_string() + &digits.iter().collect::<String>()
        };
        Self::answer_str(ip, f, &if value < 0.0 { "-".to_string() + &rounded } else { rounded })
    }

    // Whether a double is exactly halfway between two numbers of `places` decimals: it is m * 2^e, and m * 10^places *
    // 2^(e + 1) is then a whole number and odd
    fn is_half_at(value: f64, places: i32) -> bool {
        let bits = value.to_bits() as i64;
        let mut exponent = ((bits >> 52) & 0x7FF) as i32;
        let mut mantissa = bits & 0xFFFFFFFFFFFFF;
        if exponent == 0x7FF || (exponent == 0 && mantissa == 0) {
            return false;
        }

        if exponent == 0 {
            exponent = 1;
        } else {
            mantissa |= 1i64 << 52;
        }

        mantissa.trailing_zeros() as i32 + places + (exponent - 1075) + 1 == 0
    }

    // Text to numbers, the invariant way and strictly: a sign, digits, and for a real a point and an exponent; no
    // spaces, nothing that does not fit
    pub(crate) unsafe fn text_at<'a>(f: *mut u64, word: i32) -> &'a [u16] {
        if Self::word(f, word) == 0 { &[] } else { ForgeStrings::span(Self::word(f, word) as *mut u64) }
    }

    fn whole_of(text: &[u16], value: &mut i64) -> bool {
        // long.TryParse(AllowLeadingSign, invariant): a sign, then ASCII digits only
        *value = 0;
        let host = to_host(text);
        let digits = host.strip_prefix(['+', '-']).unwrap_or(&host);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }

        match host.parse::<i64>() {
            Ok(parsed) => {
                *value = parsed;
                true
            }
            Err(_) => false,
        }
    }

    fn real_of(text: &[u16], value: &mut f64) -> bool {
        *value = 0.0;
        let host = to_host(text);
        if is_real_text(&host) {
            if let Ok(parsed) = host.parse::<f64>() {
                *value = parsed;
                return true;
            }
        }

        // The invariant culture's symbols, as .NET reads them whatever the style
        match host.to_ascii_lowercase().as_str() {
            "nan" | "-nan" | "+nan" => {
                *value = f64::NAN;
                true
            }
            "infinity" | "+infinity" => {
                *value = f64::INFINITY;
                true
            }
            "-infinity" => {
                *value = f64::NEG_INFINITY;
                true
            }
            _ => false,
        }
    }

    // `bits`: 8, 32 or 64, the width the whole number must fit
    #[inline(never)]
    unsafe fn numbers_is_whole(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut value = 0i64;
        let ok = Self::whole_of(Self::text_at(f, (*ip).b), &mut value)
            && match Self::word(f, (*ip).c) as i64 {
                8 => (0..=255).contains(&value),
                32 => (i32::MIN as i64..=i32::MAX as i64).contains(&value),
                _ => true,
            };
        Self::answer_bool(ip, f, ok)
    }

    #[inline(never)]
    unsafe fn numbers_whole(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut value = 0i64;
        Self::whole_of(Self::text_at(f, (*ip).b), &mut value);
        Self::answer_long(ip, f, value)
    }

    #[inline(never)]
    unsafe fn numbers_is_real(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut value = 0.0;
        Self::answer_bool(ip, f, Self::real_of(Self::text_at(f, (*ip).b), &mut value))
    }

    #[inline(never)]
    unsafe fn numbers_real(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut value = 0.0;
        Self::real_of(Self::text_at(f, (*ip).b), &mut value);
        Self::answer_double(ip, f, value)
    }

    // ---- Format -----------------------------------------------------------------------------------------

    // A number in a format string, the same on every machine; a format the host refuses is a fault
    #[inline(never)]
    unsafe fn format_real(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::formatted(ip, f, Formattable::Real(Self::real(f, (*ip).b)))
    }

    #[inline(never)]
    unsafe fn format_whole(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::formatted(ip, f, Formattable::Whole(Self::word(f, (*ip).b) as i64))
    }

    unsafe fn formatted(ip: *mut ForgeInstruction, f: *mut u64, value: Formattable) -> *mut ForgeInstruction {
        let format = Self::r#ref(f, (*ip).c);
        let pattern = if format.is_null() { None } else { Some(to_host(ForgeStrings::span(format))) };
        match dotnet_format(value, pattern.as_deref()) {
            Ok(text) => Self::answer_str(ip, f, &text),
            Err(()) => ForgeExceptions::raise(
                ip,
                f,
                "System.FormatException",
                &format!("'{}' is not a number format", pattern.unwrap_or_default()),
            ),
        }
    }

    // A width as `{x,8}` has it: positive pads on the left, negative on the right; a null is empty
    #[inline(never)]
    unsafe fn format_aligned(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        let width = Self::word(f, (*ip).c) as i64;
        let wide = width.wrapping_abs();
        let length = if text.is_null() { 0 } else { ForgeStrings::code_points(text) as i64 };
        if length >= wide {
            return if text.is_null() { Self::answer_text(ip, f, &[]) } else { Self::answer(ip, f, text as u64) };
        }

        let own = ForgeStrings::span(text);
        let pad = vec![' ' as u16; (wide - length) as usize];
        let mut made = Vec::with_capacity(own.len() + pad.len());
        if width < 0 {
            made.extend_from_slice(own);
            made.extend_from_slice(&pad);
        } else {
            made.extend_from_slice(&pad);
            made.extend_from_slice(own);
        }

        Self::answer_text(ip, f, &made)
    }

    // ---- Char ---------------------------------------------------------------------------------------------

    // Unicode's answer about a code point; one outside it (or a lone surrogate) as the replacement character
    unsafe fn char_of(f: *mut u64, word: i32) -> char {
        let code = (Self::word(f, word) as i64).clamp(0, 0x10FFFF) as u32;
        char::from_u32(code).unwrap_or('\u{FFFD}')
    }

    #[inline(never)]
    unsafe fn char_is_letter(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::char_of(f, (*ip).b).is_alphabetic())
    }

    #[inline(never)]
    unsafe fn char_is_white_space(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::char_of(f, (*ip).b).is_whitespace())
    }

    #[inline(never)]
    unsafe fn char_is_upper(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::char_of(f, (*ip).b).is_uppercase())
    }

    #[inline(never)]
    unsafe fn char_is_lower(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::char_of(f, (*ip).b).is_lowercase())
    }

    #[inline(never)]
    unsafe fn char_is_punctuation(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, is_punctuation(Self::char_of(f, (*ip).b)))
    }

    #[inline(never)]
    unsafe fn char_to_upper(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::char_to(ip, f, true)
    }

    #[inline(never)]
    unsafe fn char_to_lower(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::char_to(ip, f, false)
    }

    // A character in the other case; a lone surrogate stays as it is
    unsafe fn char_to(ip: *mut ForgeInstruction, f: *mut u64, upper: bool) -> *mut ForgeInstruction {
        let code = (Self::word(f, (*ip).b) as i64).clamp(0, 0x10FFFF) as i32;
        if (0xD800..=0xDFFF).contains(&code) {
            return Self::answer_long(ip, f, code as i64);
        }

        // ToUpperInvariant/ToLowerInvariant map one to one: where Unicode's full mapping makes several (ß, ŉ), the
        // character stays
        let c = char::from_u32(code as u32).unwrap_or('\u{FFFD}');
        let mut changed: Vec<char> = if upper { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
        if changed.len() != 1 {
            changed = vec![c];
        }

        Self::answer_long(ip, f, changed[0] as i64)
    }
}

// ---- .NET's number text, as far as the library uses it ---------------------------------------------------------------

/// What `Formatted<T>` formats: a double or a long (`IFormattable`).
#[derive(Clone, Copy)]
pub(crate) enum Formattable {
    Real(f64),
    Whole(i64),
}

/// `double.ToString("F<places>", CultureInfo.InvariantCulture)`: the exact value rounded (an exact tie to even, as
/// Rust rounds it), NaN and the infinities by their names.
pub(crate) fn fixed_invariant(value: f64, places: usize) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() }
    } else {
        format!("{:.*}", places, value)
    }
}

/// `double.ToString("R", CultureInfo.InvariantCulture)`: the shortest text that reads back as the same double, in
/// scientific form from 1E+15 and below 1E-04 (`E+15`, `E-05`).
pub(crate) fn round_trip_invariant(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }

    if value.is_infinite() {
        return if value > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }

    // .NET's shortest text: fixed up to 17 digits left of the point (1E+17 is the first written with an exponent)
    let (negative, digits, scale) = shortest_digits(value);
    general_text(negative, &digits, scale, 17, 'E', 2)
}

// A double's shortest round-trip digits, and where its point is: value = 0.digits * 10^scale
fn shortest_digits(value: f64) -> (bool, Vec<u8>, i32) {
    let text = format!("{:e}", value.abs());
    scientific_parts(value.is_sign_negative(), &text)
}

// A double's digits to so many significant ones, rounded from its exact value
fn significant_digits(value: f64, count: usize) -> (bool, Vec<u8>, i32) {
    let text = format!("{:.*e}", count.max(1) - 1, value.abs());
    scientific_parts(value.is_sign_negative(), &text)
}

fn scientific_parts(negative: bool, text: &str) -> (bool, Vec<u8>, i32) {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    while digits.len() > 1 && *digits.last().unwrap() == 0 {
        digits.pop();
    }

    if digits == [0] {
        return (negative, vec![0], 0);
    }

    (negative, digits, exponent + 1)
}

// .NET's "G" (its FormatGeneral): fixed while the point is no further right than the precision and no further left than
// three zeros (scale > precision or scale < -3 is d.dddE+xx: 1E+15, 1E-05)
fn general_text(negative: bool, digits: &[u8], scale: i32, precision: i32, e: char, exponent_digits: usize) -> String {
    let mut text = String::new();
    if negative {
        text.push('-');
    }

    let digit = |i: i32| -> char { if i >= 0 && (i as usize) < digits.len() { (b'0' + digits[i as usize]) as char } else { '0' } };
    let exponent = scale - 1;
    if digits == [0] {
        text.push('0');
        return text;
    }

    if scale > precision || scale < -3 {
        text.push(digit(0));
        if digits.len() > 1 {
            text.push('.');
            for i in 1..digits.len() as i32 {
                text.push(digit(i));
            }
        }

        text.push(e);
        text.push(if exponent < 0 { '-' } else { '+' });
        text.push_str(&format!("{:0>width$}", exponent.abs(), width = exponent_digits));
        return text;
    }

    if scale <= 0 {
        text.push_str("0.");
        for _ in 0..-scale {
            text.push('0');
        }
        for i in 0..digits.len() as i32 {
            text.push(digit(i));
        }
        return text;
    }

    for i in 0..scale {
        text.push(digit(i));
    }

    if (scale as usize) < digits.len() {
        text.push('.');
        for i in scale..digits.len() as i32 {
            text.push(digit(i));
        }
    }

    text
}

// Digits grouped by three with commas (en-US)
fn grouped(integer: &str) -> String {
    let bytes = integer.as_bytes();
    let mut text = String::with_capacity(bytes.len() + bytes.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(b as char);
    }
    text
}

// A fixed text's absolute value split at its point
fn fixed_parts(value: Formattable, places: usize, shift: i32) -> (bool, String, String) {
    match value {
        Formattable::Real(real) => {
            // Shifted by `shift` places (a percent's two): the point moved right, the rounding at the places after it
            let shift = shift.max(0) as usize;
            let text = format!("{:.*}", places + shift, real.abs());
            let (integer, fraction) = text.split_once('.').unwrap_or((text.as_str(), ""));
            let integer = integer.to_string() + &fraction[..shift.min(fraction.len())];
            let fraction = fraction[shift.min(fraction.len())..].to_string();
            let trimmed = integer.trim_start_matches('0');
            let integer = if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() };
            (real.is_sign_negative(), integer, fraction)
        }
        Formattable::Whole(whole) => {
            let magnitude = (whole as i128).unsigned_abs();
            let scaled = magnitude * 10u128.pow(shift.max(0) as u32);
            (whole < 0, scaled.to_string(), "0".repeat(places))
        }
    }
}

/// `value.ToString(format, CultureInfo.GetCultureInfo("en-US"))` for a double or a long: the standard formats
/// (C D E F G N P R X B, a precision after them) and the custom ones (`0 # . , % ‰ E+0 ; 'x' \x`). Err for a format
/// .NET refuses. `N` and `P` have three decimals unless told, as the C# `Numbers`.
pub(crate) fn dotnet_format(value: Formattable, format: Option<&str>) -> Result<String, ()> {
    let format = format.unwrap_or("");
    if let Formattable::Real(real) = value {
        if real.is_nan() {
            return Ok("NaN".to_string());
        }
        if real.is_infinite() {
            return Ok(if real > 0.0 { "∞".to_string() } else { "-∞".to_string() });
        }
    }

    let chars: Vec<char> = format.chars().collect();
    let standard = !chars.is_empty()
        && chars[0].is_ascii_alphabetic()
        && chars.len() <= 10
        && chars[1..].iter().all(|c| c.is_ascii_digit());
    if chars.is_empty() {
        return Ok(match value {
            Formattable::Real(real) => round_trip_invariant(real),
            Formattable::Whole(whole) => whole.to_string(),
        });
    }

    if !standard {
        return custom_format(value, &chars);
    }

    let letter = chars[0];
    let precision: Option<usize> = if chars.len() > 1 { chars[1..].iter().collect::<String>().parse().ok() } else { None };
    let sign = |negative: bool, body: String| if negative { "-".to_string() + &body } else { body };
    match letter.to_ascii_uppercase() {
        'C' => {
            let (negative, integer, fraction) = fixed_parts(value, precision.unwrap_or(2), 0);
            let body = "$".to_string() + &grouped(&integer) + &if fraction.is_empty() { String::new() } else { ".".to_string() + &fraction };
            Ok(sign(negative, body))
        }
        'D' => match value {
            Formattable::Whole(whole) => {
                let digits = (whole as i128).unsigned_abs().to_string();
                let body = format!("{:0>width$}", digits, width = precision.unwrap_or(0));
                Ok(if whole < 0 { "-".to_string() + &body } else { body })
            }
            Formattable::Real(_) => Err(()),
        },
        'E' => {
            let places = precision.unwrap_or(6);
            let (negative, mut digits, scale) = match value {
                Formattable::Real(real) => significant_digits(real, places + 1),
                Formattable::Whole(whole) => significant_digits(whole as f64, places + 1),
            };
            digits.resize(places + 1, 0);
            let mut text = String::new();
            if negative && !(digits.iter().all(|&d| d == 0) && matches!(value, Formattable::Whole(_))) {
                text.push('-');
            }
            text.push((b'0' + digits[0]) as char);
            if places > 0 {
                text.push('.');
                for d in &digits[1..] {
                    text.push((b'0' + d) as char);
                }
            }
            let exponent = if digits.iter().all(|&d| d == 0) { 0 } else { scale - 1 };
            text.push(letter);
            text.push(if exponent < 0 { '-' } else { '+' });
            text.push_str(&format!("{:03}", exponent.abs()));
            Ok(text)
        }
        'F' => {
            let (negative, integer, fraction) = fixed_parts(value, precision.unwrap_or(2), 0);
            let body = integer + &if fraction.is_empty() { String::new() } else { ".".to_string() + &fraction };
            Ok(sign(negative, body))
        }
        'N' => {
            let (negative, integer, fraction) = fixed_parts(value, precision.unwrap_or(3), 0);
            let body = grouped(&integer) + &if fraction.is_empty() { String::new() } else { ".".to_string() + &fraction };
            Ok(sign(negative, body))
        }
        'P' => {
            let (negative, integer, fraction) = fixed_parts(value, precision.unwrap_or(3), 2);
            let body = grouped(&integer) + &if fraction.is_empty() { String::new() } else { ".".to_string() + &fraction } + "%";
            Ok(sign(negative, body))
        }
        'G' => {
            let e = if letter == 'g' { 'e' } else { 'E' };
            match value {
                Formattable::Real(real) => match precision {
                    None | Some(0) => {
                        let (negative, digits, scale) = shortest_digits(real);
                        Ok(general_text(negative, &digits, scale, 15, e, 2))
                    }
                    Some(p) => {
                        let (negative, digits, scale) = significant_digits(real, p);
                        Ok(general_text(negative, &digits, scale, p as i32, e, 2))
                    }
                },
                Formattable::Whole(whole) => match precision {
                    None | Some(0) => Ok(whole.to_string()),
                    Some(p) => {
                        let (_, digits, scale) = round_whole(whole, p);
                        Ok(general_text(whole < 0, &digits, scale, p as i32, e, 2))
                    }
                },
            }
        }
        'R' => Ok(match value {
            Formattable::Real(real) => round_trip_invariant(real),
            Formattable::Whole(whole) => whole.to_string(),
        }),
        'X' => match value {
            Formattable::Whole(whole) => {
                let hex = if letter == 'X' { format!("{:X}", whole) } else { format!("{:x}", whole) };
                Ok(format!("{:0>width$}", hex, width = precision.unwrap_or(0)))
            }
            Formattable::Real(_) => Err(()),
        },
        'B' => match value {
            Formattable::Whole(whole) => Ok(format!("{:0>width$}", format!("{:b}", whole), width = precision.unwrap_or(0))),
            Formattable::Real(_) => Err(()),
        },
        _ => Err(()),
    }
}

// A long's digits rounded half away from zero to so many significant ones: value = 0.digits * 10^scale
fn round_whole(whole: i64, count: usize) -> (bool, Vec<u8>, i32) {
    let mut digits: Vec<u8> = (whole as i128).unsigned_abs().to_string().bytes().map(|b| b - b'0').collect();
    let mut scale = digits.len() as i32;
    if digits.len() > count {
        let up = digits[count] >= 5;
        digits.truncate(count);
        if up {
            let mut at = count as i64 - 1;
            loop {
                if at < 0 {
                    digits.insert(0, 1);
                    scale += 1;
                    break;
                }
                if digits[at as usize] == 9 {
                    digits[at as usize] = 0;
                    at -= 1;
                } else {
                    digits[at as usize] += 1;
                    break;
                }
            }
        }
    }

    while digits.len() > 1 && *digits.last().unwrap() == 0 {
        digits.pop();
    }

    (whole < 0, digits, scale)
}

// One section of a custom format, read
struct CustomSection {
    parts: Vec<CustomPart>,
    integer_places: usize,
    zero_from: Option<usize>,
    decimal_min: usize,
    decimal_max: usize,
    grouping: bool,
    scale_thousands: i32,
    percent: i32,
    exponent: Option<(char, bool, usize)>,
}

enum CustomPart {
    Literal(String),
    IntegerDigits,
    Point,
    FractionDigits,
    Exponent,
}

fn read_section(chars: &[char]) -> Result<CustomSection, ()> {
    let mut section = CustomSection {
        parts: Vec::new(),
        integer_places: 0,
        zero_from: None,
        decimal_min: 0,
        decimal_max: 0,
        grouping: false,
        scale_thousands: 0,
        percent: 0,
        exponent: None,
    };
    let mut literal = String::new();
    let mut after_point = false;
    let mut placed_integer = false;
    let mut placed_fraction = false;
    let mut commas = 0;
    let mut i = 0;
    let flush = |literal: &mut String, parts: &mut Vec<CustomPart>| {
        if !literal.is_empty() {
            parts.push(CustomPart::Literal(std::mem::take(literal)));
        }
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '0' | '#' => {
                if commas > 0 && !after_point {
                    section.grouping = true;
                }
                commas = 0;
                if after_point {
                    section.decimal_max += 1;
                    if c == '0' {
                        section.decimal_min = section.decimal_max;
                    }
                    if !placed_fraction {
                        flush(&mut literal, &mut section.parts);
                        section.parts.push(CustomPart::FractionDigits);
                        placed_fraction = true;
                    }
                } else {
                    if c == '0' && section.zero_from.is_none() {
                        section.zero_from = Some(section.integer_places);
                    }
                    section.integer_places += 1;
                    if !placed_integer {
                        flush(&mut literal, &mut section.parts);
                        section.parts.push(CustomPart::IntegerDigits);
                        placed_integer = true;
                    }
                }
            }
            '.' => {
                if !after_point {
                    section.scale_thousands += commas;
                    commas = 0;
                    after_point = true;
                    flush(&mut literal, &mut section.parts);
                    if !placed_integer {
                        section.parts.push(CustomPart::IntegerDigits);
                        placed_integer = true;
                    }
                    section.parts.push(CustomPart::Point);
                }
            }
            ',' => {
                if placed_integer && !after_point {
                    commas += 1;
                }
            }
            '%' => {
                section.percent += 2;
                literal.push('%');
            }
            '‰' => {
                section.percent += 3;
                literal.push('‰');
            }
            'E' | 'e' => {
                let mut j = i + 1;
                let mut always_sign = false;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    always_sign = chars[j] == '+';
                    j += 1;
                }
                let start = j;
                while j < chars.len() && chars[j] == '0' {
                    j += 1;
                }
                if j > start && section.exponent.is_none() {
                    flush(&mut literal, &mut section.parts);
                    section.exponent = Some((c, always_sign, j - start));
                    section.parts.push(CustomPart::Exponent);
                    i = j;
                    continue;
                }
                literal.push(c);
            }
            '\'' | '"' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != c {
                    literal.push(chars[j]);
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            '\\' => {
                if i + 1 < chars.len() {
                    literal.push(chars[i + 1]);
                }
                i += 2;
                continue;
            }
            _ => literal.push(c),
        }
        i += 1;
    }

    if !after_point {
        section.scale_thousands += commas;
    }

    flush(&mut literal, &mut section.parts);
    Ok(section)
}

fn custom_format(value: Formattable, chars: &[char]) -> Result<String, ()> {
    // Its sections: positive; negative; zero (outside quotes)
    let mut sections: Vec<&[char]> = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        match (chars[i], quote) {
            ('\\', None) => i += 1,
            ('\'' | '"', None) => quote = Some(chars[i]),
            (c, Some(q)) if c == q => quote = None,
            (';', None) => {
                sections.push(&chars[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    sections.push(&chars[start..]);

    let (negative, is_zero) = match value {
        Formattable::Real(real) => (real < 0.0, real == 0.0),
        Formattable::Whole(whole) => (whole < 0, whole == 0),
    };
    let mut chosen = 0;
    let mut signed = negative;
    if negative && sections.len() >= 2 && !sections[1].is_empty() {
        chosen = 1;
        signed = false;
    }
    if is_zero && sections.len() >= 3 && !sections[2].is_empty() {
        chosen = 2;
    }

    let section = read_section(sections[chosen])?;
    let magnitude = match value {
        Formattable::Real(real) => real.abs(),
        Formattable::Whole(whole) => (whole as f64).abs(),
    };
    let shift = section.percent - 3 * section.scale_thousands;

    // The digits: an exponent's mantissa, or the number fixed at its places
    let (mut integer, mut fraction, exponent_value) = if let Some((_, _, _)) = section.exponent {
        let places = section.integer_places.max(1);
        let total = places + section.decimal_max;
        let (_, digits, scale) = significant_digits(magnitude * 10f64.powi(shift), total);
        let exponent = if digits == [0] { 0 } else { scale - places as i32 };
        let mut all: Vec<u8> = digits.clone();
        all.resize(total, 0);
        let integer: String = all[..places].iter().map(|d| (b'0' + d) as char).collect();
        let fraction: String = all[places..].iter().map(|d| (b'0' + d) as char).collect();
        (integer, fraction, exponent)
    } else {
        let (integer, fraction) = match value {
            Formattable::Whole(whole) if shift >= 0 => {
                let scaled = (whole as i128).unsigned_abs() * 10u128.pow(shift as u32);
                (scaled.to_string(), "0".repeat(section.decimal_max))
            }
            _ => {
                // As .NET: a double read to fifteen significant digits first
                let base = match value {
                    Formattable::Real(_) => {
                        let (_, digits, scale) = significant_digits(magnitude, 15);
                        decimal_text(&digits, scale + shift)
                    }
                    Formattable::Whole(_) => format!("{:.30}", magnitude * 10f64.powi(shift)),
                };
                round_decimal_half_away(&base, section.decimal_max)
            }
        };
        (integer, fraction, 0)
    };

    // Optional decimals left out from the end, required ones kept
    while fraction.len() > section.decimal_min && fraction.ends_with('0') {
        fraction.pop();
    }

    // The integer digits: as many as there are, at least as many as the zeros ask
    let integer_trimmed = integer.trim_start_matches('0').to_string();
    let least = section.zero_from.map_or(0, |at| section.integer_places - at);
    integer = format!("{:0>width$}", integer_trimmed, width = least);
    if section.grouping {
        integer = grouped(&integer);
    }

    let all_zero = integer.chars().all(|c| c == '0' || c == ',') && fraction.chars().all(|c| c == '0');
    let mut text = String::new();
    if signed && !all_zero {
        text.push('-');
    }

    for part in &section.parts {
        match part {
            CustomPart::Literal(literal) => text.push_str(literal),
            CustomPart::IntegerDigits => text.push_str(&integer),
            CustomPart::Point => {
                if !fraction.is_empty() {
                    text.push('.');
                }
            }
            CustomPart::FractionDigits => text.push_str(&fraction),
            CustomPart::Exponent => {
                let (e, always_sign, digits) = section.exponent.unwrap();
                text.push(e);
                if exponent_value < 0 {
                    text.push('-');
                } else if always_sign {
                    text.push('+');
                }
                text.push_str(&format!("{:0>width$}", exponent_value.abs(), width = digits));
            }
        }
    }

    Ok(text)
}

// Digits and a scale (value = 0.digits * 10^scale) as decimal text
fn decimal_text(digits: &[u8], scale: i32) -> String {
    let mut text = String::new();
    if scale <= 0 {
        text.push_str("0.");
        text.push_str(&"0".repeat((-scale) as usize));
        text.extend(digits.iter().map(|d| (b'0' + d) as char));
    } else {
        for i in 0..scale.max(digits.len() as i32) {
            if i == scale {
                text.push('.');
            }
            text.push(if (i as usize) < digits.len() { (b'0' + digits[i as usize]) as char } else { '0' });
        }
    }
    text
}

// Decimal text rounded half away from zero to so many places: (integer digits, fraction digits)
fn round_decimal_half_away(text: &str, places: usize) -> (String, String) {
    let (integer, fraction) = text.split_once('.').unwrap_or((text, ""));
    let mut digits: Vec<u8> = integer.bytes().chain(fraction.bytes()).map(|b| b - b'0').collect();
    let point = integer.len();
    let keep = point + places;
    let up = digits.len() > keep && digits[keep] >= 5;
    digits.resize(keep, 0);
    let mut point = point;
    if up {
        let mut at = keep as i64 - 1;
        loop {
            if at < 0 {
                digits.insert(0, 1);
                point += 1;
                break;
            }
            if digits[at as usize] == 9 {
                digits[at as usize] = 0;
                at -= 1;
            } else {
                digits[at as usize] += 1;
                break;
            }
        }
    }

    let integer: String = digits[..point].iter().map(|d| (b'0' + d) as char).collect();
    let fraction: String = digits[point..].iter().map(|d| (b'0' + d) as char).collect();
    (if integer.is_empty() { "0".to_string() } else { integer }, fraction)
}

// double.TryParse's grammar under AllowLeadingSign | AllowDecimalPoint | AllowExponent: [+-] digits [. digits] [e [+-] digits]
fn is_real_text(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    if at < bytes.len() && (bytes[at] == b'+' || bytes[at] == b'-') {
        at += 1;
    }

    let mut digits = 0;
    while at < bytes.len() && bytes[at].is_ascii_digit() {
        at += 1;
        digits += 1;
    }

    if at < bytes.len() && bytes[at] == b'.' {
        at += 1;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
            digits += 1;
        }
    }

    if digits == 0 {
        return false;
    }

    if at < bytes.len() && (bytes[at] == b'e' || bytes[at] == b'E') {
        at += 1;
        if at < bytes.len() && (bytes[at] == b'+' || bytes[at] == b'-') {
            at += 1;
        }

        let first = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }

        if at == first {
            return false;
        }
    }

    at == bytes.len()
}

/// `char.IsPunctuation`: Unicode's P categories (connector, dash, open, close, initial, final, other). std has no
/// general categories; these are the ranges of the Basic Multilingual Plane's common scripts (a crate such as
/// `unicode-general-category` has them all).
pub(crate) fn is_punctuation(c: char) -> bool {
    const RANGES: &[(u32, u32)] = &[
        (0x21, 0x23), (0x25, 0x2A), (0x2C, 0x2F), (0x3A, 0x3B), (0x3F, 0x40), (0x5B, 0x5D), (0x5F, 0x5F), (0x7B, 0x7B),
        (0x7D, 0x7D), (0xA1, 0xA1), (0xA7, 0xA7), (0xAB, 0xAB), (0xB6, 0xB7), (0xBB, 0xBB), (0xBF, 0xBF), (0x37E, 0x37E),
        (0x387, 0x387), (0x55A, 0x55F), (0x589, 0x58A), (0x5BE, 0x5BE), (0x5C0, 0x5C0), (0x5C3, 0x5C3), (0x5C6, 0x5C6),
        (0x5F3, 0x5F4), (0x609, 0x60A), (0x60C, 0x60D), (0x61B, 0x61B), (0x61D, 0x61F), (0x66A, 0x66D), (0x6D4, 0x6D4),
        (0x700, 0x70D), (0x964, 0x965), (0x970, 0x970), (0xE4F, 0xE4F), (0xE5A, 0xE5B), (0xF04, 0xF12), (0xF14, 0xF14),
        (0xF3A, 0xF3D), (0x10FB, 0x10FB), (0x1360, 0x1368), (0x166E, 0x166E), (0x169B, 0x169C), (0x16EB, 0x16ED),
        (0x17D4, 0x17D6), (0x17D8, 0x17DA), (0x1800, 0x180A), (0x2010, 0x2027), (0x2030, 0x2043), (0x2045, 0x2051),
        (0x2053, 0x205E), (0x207D, 0x207E), (0x208D, 0x208E), (0x2308, 0x230B), (0x2329, 0x232A), (0x2768, 0x2775),
        (0x27C5, 0x27C6), (0x27E6, 0x27EF), (0x2983, 0x2998), (0x29D8, 0x29DB), (0x29FC, 0x29FD), (0x2CF9, 0x2CFC),
        (0x2CFE, 0x2CFF), (0x2D70, 0x2D70), (0x2E00, 0x2E2E), (0x2E30, 0x2E4F), (0x2E52, 0x2E5D), (0x3001, 0x3003),
        (0x3008, 0x3011), (0x3014, 0x301F), (0x3030, 0x3030), (0x303D, 0x303D), (0x30A0, 0x30A0), (0x30FB, 0x30FB),
        (0xA4FE, 0xA4FF), (0xA60D, 0xA60F), (0xA673, 0xA673), (0xA67E, 0xA67E), (0xA6F2, 0xA6F7), (0xA874, 0xA877),
        (0xA8CE, 0xA8CF), (0xA92E, 0xA92F), (0xA95F, 0xA95F), (0xAA5C, 0xAA5F), (0xFD3E, 0xFD3F), (0xFE10, 0xFE19),
        (0xFE30, 0xFE52), (0xFE54, 0xFE61), (0xFE63, 0xFE63), (0xFE68, 0xFE68), (0xFE6A, 0xFE6B), (0xFF01, 0xFF03),
        (0xFF05, 0xFF0A), (0xFF0C, 0xFF0F), (0xFF1A, 0xFF1B), (0xFF1F, 0xFF20), (0xFF3B, 0xFF3D), (0xFF3F, 0xFF3F),
        (0xFF5B, 0xFF5B), (0xFF5D, 0xFF5D), (0xFF5F, 0xFF65),
    ];
    let code = c as u32;
    RANGES.iter().any(|&(low, high)| code >= low && code <= high)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::approx_constant)] // 3.14159 is a number to format, not π
    fn numbers_format_as_dotnet_writes_them() {
        assert_eq!(round_trip_invariant(0.1), "0.1");
        assert_eq!(round_trip_invariant(1e15), "1000000000000000");
        assert_eq!(round_trip_invariant(1e16), "10000000000000000");
        assert_eq!(round_trip_invariant(1e17), "1E+17");
        assert_eq!(round_trip_invariant(1e14), "100000000000000");
        assert_eq!(round_trip_invariant(0.0001), "0.0001");
        assert_eq!(round_trip_invariant(0.00001), "1E-05");
        assert_eq!(round_trip_invariant(-2.5), "-2.5");
        assert_eq!(dotnet_format(Formattable::Real(1234.5678), Some("N2")).unwrap(), "1,234.57");
        assert_eq!(dotnet_format(Formattable::Real(0.256), Some("P1")).unwrap(), "25.6%");
        assert_eq!(dotnet_format(Formattable::Whole(42), Some("D5")).unwrap(), "00042");
        assert_eq!(dotnet_format(Formattable::Whole(255), Some("X")).unwrap(), "FF");
        assert_eq!(dotnet_format(Formattable::Real(1234.5), Some("E2")).unwrap(), "1.23E+003");
        assert_eq!(dotnet_format(Formattable::Real(3.14159), Some("0.00")).unwrap(), "3.14");
        assert_eq!(dotnet_format(Formattable::Real(1234567.0), Some("#,##0")).unwrap(), "1,234,567");
        assert_eq!(dotnet_format(Formattable::Real(0.5), Some("#.#")).unwrap(), ".5");
        assert_eq!(dotnet_format(Formattable::Real(-1.5), Some("0.0;(0.0)")).unwrap(), "(1.5)");
        assert_eq!(dotnet_format(Formattable::Whole(7), Some("000")).unwrap(), "007");
        assert!(dotnet_format(Formattable::Real(1.0), Some("D")).is_err());
    }
}
