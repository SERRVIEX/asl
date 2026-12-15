//! Text is UTF-8 here and UTF-16 in the C#: a `char` is already a code point, so what the C# reassembles
//! from a surrogate pair is one `char`, and a lone surrogate written as an escape (`"\uD83D"`), which a
//! Rust string cannot hold, is held as its stand-in (`Literals::lone_surrogate`), the surrogate again in the
//! script's UTF-16 and in a compiled file's WTF-8.

/// What an integer literal spelled, once the notation is taken off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntegerLiteral {
    /// The number.
    pub value: i64,

    /// The base it was written in: 10, 16 or 2.
    pub radix: i32,

    /// Whether an `L` suffix asked for 64 bits.
    pub wants_long: bool,

    /// Whether it does not fit in a `long` at all.
    pub out_of_range: bool,
}

impl IntegerLiteral {
    /// What an integer literal spelled.
    ///
    /// * `value` - The number.
    /// * `radix` - The base it was written in: 10, 16 or 2.
    /// * `wants_long` - Whether an `L` suffix asked for 64 bits.
    /// * `out_of_range` - Whether it does not fit in a `long` at all.
    pub fn new(value: i64, radix: i32, wants_long: bool, out_of_range: bool) -> IntegerLiteral {
        IntegerLiteral { value, radix, wants_long, out_of_range }
    }
}

/// Turns the source spelling of a literal into the value it stands for.
///
/// The lexer keeps every token exactly as written, quotes, underscores, suffix and all, so a
/// diagnostic can quote the source back. That means nothing downstream may use a token's text as a
/// value — `"a\nb"` as text is six characters with a backslash in it — and this is the one place
/// that difference is resolved.
///
/// It is also used before there is a binder at all: an enum member's value has to be folded during
/// the declaration pass, and `red = 0x1` must mean one there for the same reason it does later.
pub struct Literals;

impl Literals {
    /// Where the stand-ins of lone surrogates start: a .NET string holds a surrogate on its own (`"\uD800"`), a Rust
    /// string cannot, so compile-time text holds one as the character this far into the last private-use plane
    /// (U+10F800 to U+10FFFF, one for each of the 2048 surrogates), and its UTF-16 ([`units`](Literals::units)) and
    /// its WTF-8 in a compiled file are the surrogate's again.
    pub const LONE_SURROGATES: u32 = 0x10F800;

    /// The stand-in of a lone surrogate.
    pub fn lone_surrogate(unit: u16) -> char {
        char::from_u32(Self::LONE_SURROGATES + (unit as u32 - 0xD800)).unwrap()
    }

    /// The surrogate a character stands in for, if it is a stand-in.
    pub fn surrogate_of(c: char) -> Option<u16> {
        (c as u32 >= Self::LONE_SURROGATES).then(|| (c as u32 - Self::LONE_SURROGATES + 0xD800) as u16)
    }

    /// Compile-time text as UTF-16, a stand-in as the lone surrogate it is.
    pub fn units(text: &str) -> Vec<u16> {
        let mut units = Vec::with_capacity(text.len());
        for c in text.chars() {
            match Self::surrogate_of(c) {
                Some(unit) => units.push(unit),
                None => {
                    let mut pair = [0u16; 2];
                    units.extend_from_slice(c.encode_utf16(&mut pair));
                }
            }
        }
        units
    }

    /// Reads an integer literal.
    ///
    /// * `text` - The token's text, as written.
    ///
    /// Returns what it spelled.
    ///
    /// A hexadecimal or binary literal that fits in 32 **bits** is an `int` holding those
    /// bits, even when the number they spell is above `int`'s range. `0x9b05688c` is a bit
    /// pattern rather than a quantity — it is written that way precisely because the bits are the
    /// point — and reading it as a `long` would make every mask and hash constant the wrong
    /// width. Deciding that needs the radix, which is why it is reported rather than discarded.
    pub fn integer(text: &str) -> IntegerLiteral {
        let wants_long = text.contains('l') || text.contains('L');

        // Separators and the suffix are stripped here rather than in the lexer. Without it,
        // `1_000_000` stops at the first underscore and reads as 1 — silently, because that is a
        // perfectly good number.
        let digits: String = text.chars().filter(|c| !matches!(c, '_' | 'l' | 'L')).collect();

        let mut body: &str = &digits;
        let mut radix = 10;
        let bytes = body.as_bytes();
        if bytes.len() > 2 && bytes[0] == b'0' {
            if matches!(bytes[1], b'x' | b'X') {
                radix = 16;
                body = &body[2..];
            } else if matches!(bytes[1], b'b' | b'B') {
                radix = 2;
                body = &body[2..];
            }
        }

        if body.is_empty() {
            return IntegerLiteral::new(0, radix, wants_long, false);
        }

        // Unsigned for the non-decimal bases: `0xFFFFFFFFFFFFFFFF` is a bit pattern that a signed
        // parse would call out of range, and it is exactly the sort of constant written in hex.
        let parsed = if radix == 10 {
            parse_decimal(body)
        } else {
            u64::from_str_radix(body, radix as u32).ok().map(|v| v as i64)
        };

        match parsed {
            Some(value) => IntegerLiteral::new(value, radix, wants_long, false),
            None => IntegerLiteral::new(0, radix, wants_long, true),
        }
    }

    /// Reads a floating-point literal.
    ///
    /// * `text` - The token's text, as written.
    ///
    /// Returns its value.
    pub fn real(text: &str) -> f64 {
        let digits: String = text.chars().filter(|c| !matches!(c, '_' | 'f' | 'F' | 'd' | 'D')).collect();
        let trimmed = digits.trim();
        // .NET's invariant float parse takes a leading `.`, an exponent and a sign, as Rust's does
        trimmed.parse::<f64>().unwrap_or(0.0)
    }

    /// Reads a string literal, quotes off and escapes decoded.
    ///
    /// * `text` - The token's text, as written.
    ///
    /// Returns the characters it stands for.
    pub fn text(text: &str) -> String {
        if text.starts_with("\"\"\"") {
            return Self::raw_text(text);
        }

        // `@"..."`: as written, `""` a quote
        if let Some(rest) = text.strip_prefix("@\"") {
            return rest.strip_suffix('"').unwrap_or(rest).replace("\"\"", "\"");
        }

        let chars: Vec<char> = text.chars().collect();
        let raw: &[char] = if chars.len() >= 2 { &chars[1..chars.len() - 1] } else { &chars };

        if !raw.contains(&'\\') {
            return raw.iter().collect();
        }

        let mut decoded = String::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            if raw[i] != '\\' || i + 1 >= raw.len() {
                decoded.push(raw[i]);
                i += 1;
                continue;
            }

            i += 1;
            let escape = raw[i];
            match escape {
                'n' => decoded.push('\n'),
                'r' => decoded.push('\r'),
                't' => decoded.push('\t'),
                '0' => decoded.push('\0'),
                '\\' => decoded.push('\\'),
                '\'' => decoded.push('\''),
                '"' => decoded.push('"'),

                'u' | 'U' => {
                    // The lexer has already checked the digit count, so the only question here is how
                    // many to take.
                    let width = if escape == 'U' { 8 } else { 4 };
                    let mut code: i64 = 0;
                    let mut digit = 0;
                    while digit < width && i + 1 < raw.len() {
                        i += 1;
                        code = (code * 16) + Self::hex_value(raw[i]) as i64;
                        digit += 1;
                    }

                    // Above the basic plane this is one character here (two UTF-16 units in the C#); a
                    // surrogate on its own cannot be held by a Rust string, and is held as its stand-in
                    // (`lone_surrogate`), a unit of its own again once the text is UTF-16.
                    // A high surrogate followed by a `\u` low one is the pair's one character, as the C#'s two units are
                    if (0xD800..0xDC00).contains(&code)
                        && i + 6 < raw.len() + 1
                        && raw.get(i + 1) == Some(&'\\')
                        && raw.get(i + 2) == Some(&'u')
                        && (3..7).all(|k| raw.get(i + k).is_some_and(|c| c.is_ascii_hexdigit()))
                    {
                        let low = (3..7).fold(0i64, |n, k| n * 16 + Self::hex_value(raw[i + k]) as i64);
                        if (0xDC00..0xE000).contains(&low) {
                            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            i += 6;
                        }
                    }

                    let character = if (0xD800..0xE000).contains(&code) {
                        Self::lone_surrogate(code as u16)
                    } else {
                        u32::try_from(code).ok().and_then(char::from_u32).unwrap_or('\u{FFFD}')
                    };
                    decoded.push(character);
                }

                _ => decoded.push(escape),
            }

            i += 1;
        }

        decoded
    }

    /// Reads a character literal.
    ///
    /// * `text` - The token's text, as written.
    ///
    /// Returns the code point it stands for.
    ///
    /// A code point rather than a UTF-16 unit, because `char` in this language is twenty-one
    /// bits wide: `'😀'` is one character, not a surrogate pair somebody has to reassemble.
    pub fn character(text: &str) -> i32 {
        let chars: Vec<char> = text.chars().collect();
        let raw: &[char] = if chars.len() >= 2 && chars[0] == '\'' && chars[chars.len() - 1] == '\'' {
            &chars[1..chars.len() - 1]
        } else {
            &chars
        };

        if raw.is_empty() {
            return 0;
        }

        if raw[0] != '\\' || raw.len() < 2 {
            return raw[0] as i32;
        }

        match raw[1] {
            'n' => '\n' as i32,
            'r' => '\r' as i32,
            't' => '\t' as i32,
            '0' => 0,
            '\\' => '\\' as i32,
            '\'' => '\'' as i32,
            '"' => '"' as i32,

            'u' | 'U' => {
                let mut code: i32 = 0;
                for &c in &raw[2..] {
                    code = code.wrapping_mul(16).wrapping_add(Self::hex_value(c));
                }

                code
            }

            other => other as i32,
        }
    }

    /// Reads a raw string literal: the fences off, and the indentation with them.
    ///
    /// * `text` - The token's text, as written.
    ///
    /// Returns the characters it stands for.
    ///
    /// A raw literal is written indented, because the code around it is, and almost never means that
    /// indentation — a stylesheet written four levels in does not want sixteen spaces before every
    /// rule. So the closing fence says where the left margin is: whatever it is indented by comes
    /// off every line.
    ///
    /// The newline after the opening fence and the one before the closing fence are the fences'
    /// own, not the text's, and go with them. A literal written entirely on one line keeps every
    /// character between the fences and nothing is taken off.
    fn raw_text(text: &str) -> String {
        // The fences are ASCII, so cutting three bytes off each end stays on character boundaries
        let body: &str = if text.len() >= 6 { &text[3..text.len() - 3] } else { "" };
        let Some(first_break) = body.find('\n') else {
            return body.to_string();
        };

        // Everything before the first newline is whitespace the author left after the fence.
        let lines: Vec<&str> = body[first_break + 1..].split('\n').collect();
        if lines.is_empty() {
            return String::new();
        }

        // The last line holds what came before the closing fence, and its indentation is the margin.
        let closing = lines[lines.len() - 1];
        let margin = closing.bytes().take_while(|b| *b == b' ' || *b == b'\t').count();

        let mut text2 = String::with_capacity(body.len());
        for i in 0..lines.len() - 1 {
            let line = lines[i].trim_end_matches('\r');
            let take = line.bytes().take(margin).take_while(|b| *b == b' ' || *b == b'\t').count();
            text2.push_str(&line[take..]);
            if i + 2 < lines.len() {
                text2.push('\n');
            }
        }

        text2
    }

    fn hex_value(c: char) -> i32 {
        match c {
            '0'..='9' => c as i32 - '0' as i32,
            'A'..='F' => c as i32 - 'A' as i32 + 10,
            'a'..='f' => c as i32 - 'a' as i32 + 10,
            _ => 0,
        }
    }
}

// `long.Parse` with the invariant culture: an optional sign, surrounding whitespace, decimal digits
fn parse_decimal(body: &str) -> Option<i64> {
    body.trim().parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_lose_their_notation() {
        assert_eq!(Literals::integer("1_000_000").value, 1_000_000);
        assert_eq!(Literals::integer("0xFF").value, 255);
        assert_eq!(Literals::integer("0xFF").radix, 16);
        assert_eq!(Literals::integer("0b101").value, 5);
        assert!(Literals::integer("10L").wants_long);
        assert_eq!(Literals::integer("0xFFFFFFFFFFFFFFFF").value, -1);
        assert!(Literals::integer("99999999999999999999").out_of_range);
    }

    #[test]
    fn reals_and_text() {
        assert_eq!(Literals::real("1.5f"), 1.5);
        assert_eq!(Literals::real("1_0.25"), 10.25);
        assert_eq!(Literals::text("\"a\\nb\""), "a\nb");
        assert_eq!(Literals::text("\"\\u0041\""), "A");
        assert_eq!(Literals::text("\"\\U0001F600\""), "😀");
        assert_eq!(Literals::character("'a'"), 'a' as i32);
        assert_eq!(Literals::character("'\\n'"), 10);
        assert_eq!(Literals::character("'😀'"), 0x1F600);
        assert_eq!(Literals::character("'\\u0041'"), 65);
    }

    #[test]
    fn raw_text_takes_the_margin_off() {
        let text = "\"\"\"\n    a {\n      b\n    }\n    \"\"\"";
        assert_eq!(Literals::text(text), "a {\n  b\n}");
        assert_eq!(Literals::text("\"\"\"one line\"\"\""), "one line");
    }
}
