use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{to_host, utf16, ForgeHandler, ForgeLibrary};
use crate::forge::forge_library_text::is_punctuation;
use crate::forge::forge_strings::ForgeStrings;

// Compiled once a pattern; a runaway pattern stops after two seconds instead of holding the frame
static PATTERNS: LazyLock<Mutex<HashMap<Vec<u16>, Arc<Regex>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Regex's and Uri's externs: regular expressions, and URLs taken apart.
impl ForgeLibrary {
    const PATIENCE: Duration = Duration::from_secs(2);

    pub(crate) fn net_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.Text.Regex.groupsIn" => Self::regex_groups_in,
            "System.Text.Regex.matches" => Self::regex_matches,
            "System.Text.Regex.located" => Self::regex_located,
            "System.Text.Regex.locatedAll" => Self::regex_located_all,
            "System.Text.Regex.replaced" => Self::regex_replaced,

            "System.Net.Uri.parts" => Self::uri_parts,
            "System.Net.Uri.joined" => Self::uri_joined,
            "System.Net.Uri.encode" => Self::uri_encode,
            "System.Net.Uri.decode" => Self::uri_decode,
            "System.Net.Uri.queryPairs" => Self::uri_query_pairs,
            _ => return None,
        };
        Some(handler)
    }

    // ---- Regex --------------------------------------------------------------------------------------------

    unsafe fn pattern(ip: *mut ForgeInstruction, f: *mut u64, word: i32, fault: &mut *mut ForgeInstruction) -> Option<Arc<Regex>> {
        *fault = std::ptr::null_mut();
        let pattern: Vec<u16> = ForgeStrings::span(Self::r#ref(f, word)).to_vec();
        let made = {
            let mut patterns = PATTERNS.lock().unwrap();
            if patterns.len() > 512 {
                patterns.clear();
            }

            match patterns.get(&pattern) {
                Some(regex) => Ok(regex.clone()),
                None => Regex::new(&pattern, Self::PATIENCE).map(|regex| {
                    let regex = Arc::new(regex);
                    patterns.insert(pattern.clone(), regex.clone());
                    regex
                }),
            }
        };
        match made {
            Ok(regex) => Some(regex),
            Err(bad) => {
                *fault = ForgeExceptions::raise(
                    ip,
                    f,
                    "System.ArgumentException",
                    &format!("'{}' is not a pattern: {}", to_host(&pattern), bad),
                );
                None
            }
        }
    }

    #[inline(never)]
    unsafe fn too_slow(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.TimeoutException", "the pattern took too long to match")
    }

    // How many groups a match has, the whole match included
    #[inline(never)]
    unsafe fn regex_groups_in(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut fault = std::ptr::null_mut();
        match Self::pattern(ip, f, (*ip).b, &mut fault) {
            None => fault,
            Some(regex) => Self::answer_long(ip, f, regex.get_group_numbers() as i64),
        }
    }

    #[inline(never)]
    unsafe fn regex_matches(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut fault = std::ptr::null_mut();
        let Some(regex) = Self::pattern(ip, f, (*ip).b, &mut fault) else {
            return fault;
        };

        let text = ForgeStrings::span(Self::r#ref(f, (*ip).c)).to_vec();
        match regex.is_match(&text) {
            Ok(matched) => Self::answer_bool(ip, f, matched),
            Err(RegexMatchTimeoutException) => Self::too_slow(ip, f),
        }
    }

    // Where each UTF-16 unit of a text falls in code points, as the script counts positions (a pair's second unit with
    // its first, one past the end last); null when the text has no pairs, each unit then being a code point
    fn points_at(text: &[u16]) -> Option<Vec<i32>> {
        let mut i = 0;
        while i + 1 < text.len() && !crate::forge::forge_library::is_surrogate_pair(text[i], text[i + 1]) {
            i += 1;
        }

        if i + 1 >= text.len() {
            return None;
        }

        let mut at = vec![0i32; text.len() + 1];
        let mut point = 0;
        i = 0;
        while i < text.len() {
            at[i] = point;
            if i + 1 < text.len() && crate::forge::forge_library::is_surrogate_pair(text[i], text[i + 1]) {
                i += 1;
                at[i] = point;
            }

            i += 1;
            point += 1;
        }

        at[text.len()] = point;
        Some(at)
    }

    // Each group's start and length in code points (-1, 0 for one that took no part), the whole match first
    fn spans(r#match: &Match, points: &Option<Vec<i32>>, into: &mut Vec<i32>) {
        for group in &r#match.groups {
            match (group, points) {
                (None, _) => {
                    into.push(-1);
                    into.push(0);
                }
                (Some((index, length)), None) => {
                    into.push(*index as i32);
                    into.push(*length as i32);
                }
                (Some((index, length)), Some(points)) => {
                    into.push(points[*index]);
                    into.push(points[*index + *length] - points[*index]);
                }
            }
        }
    }

    // The first match at or after `from` (a code point), as spans; none for no match
    #[inline(never)]
    unsafe fn regex_located(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut fault = std::ptr::null_mut();
        let Some(regex) = Self::pattern(ip, f, (*ip).b, &mut fault) else {
            return fault;
        };

        let text: Vec<u16> = ForgeStrings::span(Self::r#ref(f, (*ip).c)).to_vec();
        let points = Self::points_at(&text);
        let from = Self::word(f, (*ip).d) as i64;
        let mut spans = Vec::new();
        let unit: i64 = match &points {
            None => from.clamp(-1, text.len() as i64 + 1),
            Some(points) => {
                let wanted = from.clamp(-1, i32::MAX as i64) as i32;
                points.iter().position(|&p| p == wanted).map_or(-1, |at| at as i64)
            }
        };
        if from >= 0 && unit >= 0 && unit <= text.len() as i64 {
            match regex.r#match(&text, unit as usize) {
                Ok(Some(found)) => Self::spans(&found, &points, &mut spans),
                Ok(None) => {}
                Err(RegexMatchTimeoutException) => return Self::too_slow(ip, f),
            }
        }

        Self::answer(ip, f, Self::new_ints(f, &spans) as u64)
    }

    // Every match, one after the other, as spans; an empty match moves on by one
    #[inline(never)]
    unsafe fn regex_located_all(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut fault = std::ptr::null_mut();
        let Some(regex) = Self::pattern(ip, f, (*ip).b, &mut fault) else {
            return fault;
        };

        let mut spans = Vec::new();
        let text: Vec<u16> = ForgeStrings::span(Self::r#ref(f, (*ip).c)).to_vec();
        let points = Self::points_at(&text);
        match regex.matches(&text) {
            Ok(all) => {
                for found in &all {
                    Self::spans(found, &points, &mut spans);
                }
            }
            Err(RegexMatchTimeoutException) => return Self::too_slow(ip, f),
        }

        Self::answer(ip, f, Self::new_ints(f, &spans) as u64)
    }

    // Every match replaced by the text as it is (no `$1`)
    #[inline(never)]
    unsafe fn regex_replaced(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut fault = std::ptr::null_mut();
        let Some(regex) = Self::pattern(ip, f, (*ip).b, &mut fault) else {
            return fault;
        };

        let with: Vec<u16> = ForgeStrings::span(Self::r#ref(f, (*ip).d)).to_vec();
        let text: Vec<u16> = ForgeStrings::span(Self::r#ref(f, (*ip).c)).to_vec();
        match regex.matches(&text) {
            Ok(all) => {
                let mut made = Vec::with_capacity(text.len());
                let mut last = 0;
                for found in &all {
                    let (index, length) = found.groups[0].unwrap();
                    made.extend_from_slice(&text[last..index]);
                    made.extend_from_slice(&with);
                    last = index + length;
                }

                made.extend_from_slice(&text[last..]);
                Self::answer_text(ip, f, &made)
            }
            Err(RegexMatchTimeoutException) => Self::too_slow(ip, f),
        }
    }

    // ---- Uri ----------------------------------------------------------------------------------------------

    // scheme, host, port, path, query, fragment, and "ok" when it is a URL: the scheme up to `://`, the fragment after
    // `#` (never sent, whatever it looks like), the query after `?`, the path from the first `/`, a port after `:`
    // (0 to 65535; 443 for https, else 80, when none is written), an IPv6 host in its brackets. The scheme and the host
    // in lower case, as they compare
    #[inline(never)]
    unsafe fn uri_parts(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut rest = to_host(ForgeStrings::span(Self::r#ref(f, (*ip).b)));
        let (mut scheme, mut host, mut path, mut query, mut fragment) =
            (String::new(), String::new(), "/".to_string(), String::new(), String::new());
        let mut port: i32 = 0;
        let mut ok = false;
        if let Some(at) = rest.find("://") {
            scheme = to_lower_invariant(&rest[..at]);
            rest = rest[at + 3..].to_string();
            if let Some(hash) = rest.find('#') {
                fragment = rest[hash + 1..].to_string();
                rest.truncate(hash);
            }

            if let Some(question) = rest.find('?') {
                query = rest[question + 1..].to_string();
                rest.truncate(question);
            }

            if let Some(slash) = rest.find('/') {
                path = rest[slash..].to_string();
                rest.truncate(slash);
            }

            // An IPv6 host keeps its colons inside its brackets; the port is after them
            let close: Option<usize> = if rest.starts_with('[') { rest.find(']') } else { None };
            let colon = rest[close.unwrap_or(0)..].find(':').map(|c| c + close.unwrap_or(0));
            let mut port_ok = !rest.starts_with('[') || close.is_some_and(|c| c > 0);
            if let Some(colon) = colon {
                let digits = &rest[colon + 1..];
                let parsed = if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) { digits.parse::<i32>().ok() } else { None };
                port = parsed.unwrap_or(0);
                port_ok = port_ok && parsed.is_some() && port <= 65535;
                rest.truncate(colon);
            } else {
                port = if scheme == "https" { 443 } else { 80 };
            }

            if port_ok {
                host = to_lower_invariant(&rest);
                ok = !host.is_empty();
            }
        }

        let parts: Vec<Vec<u16>> = [
            scheme.as_str(),
            host.as_str(),
            &port.to_string(),
            path.as_str(),
            query.as_str(),
            fragment.as_str(),
            if ok { "ok" } else { "" },
        ]
        .iter()
        .map(|part| utf16(part))
        .collect();
        Self::answer(ip, f, Self::new_strings(f, &parts) as u64)
    }

    // scheme://host[:port]path[?query][#fragment], the port left out when it is the scheme's own
    #[inline(never)]
    unsafe fn uri_joined(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let parts = Self::r#ref(f, (*ip).b);
        if parts.is_null() {
            return Self::no_array(ip, f);
        }

        let part = |i: usize| -> String {
            if i < *parts.add(1) as i32 as usize {
                to_host(ForgeStrings::span(*parts.add(2 + i) as *mut u64))
            } else {
                String::new()
            }
        };
        let (scheme, host, port, path, query, fragment) = (part(0), part(1), part(2), part(3), part(4), part(5));
        let usual = (scheme == "https" && port == "443") || (scheme == "http" && port == "80");
        let mut text = scheme.clone() + "://" + &host;
        if !usual {
            text.push(':');
            text.push_str(&port);
        }

        text.push_str(&path);
        if !query.is_empty() {
            text.push('?');
            text.push_str(&query);
        }

        if !fragment.is_empty() {
            text.push('#');
            text.push_str(&fragment);
        }

        Self::answer_str(ip, f, &text)
    }

    // Percent-encoding of the UTF-8, the unreserved characters (letters, digits, - _ . ~) left as they are
    #[inline(never)]
    unsafe fn uri_encode(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_str(ip, f, &escape_data_string(&to_host(ForgeStrings::span(text))))
        }
    }

    // `%xx` (UTF-8) and `+` (a space) undone
    #[inline(never)]
    unsafe fn uri_decode(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_str(ip, f, &url_decode(&to_host(ForgeStrings::span(text))))
        }
    }

    // `a=1&b=2` as decoded names and values, one after the other; a pair with no `=` has an empty value
    #[inline(never)]
    unsafe fn uri_query_pairs(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let mut pairs: Vec<Vec<u16>> = Vec::new();
        for pair in to_host(ForgeStrings::span(Self::r#ref(f, (*ip).b))).split('&') {
            if pair.is_empty() {
                continue;
            }

            match pair.find('=') {
                None => {
                    pairs.push(utf16(&url_decode(pair)));
                    pairs.push(Vec::new());
                }
                Some(equals) => {
                    pairs.push(utf16(&url_decode(&pair[..equals])));
                    pairs.push(utf16(&url_decode(&pair[equals + 1..])));
                }
            }
        }

        Self::answer(ip, f, Self::new_strings(f, &pairs) as u64)
    }
}

/// `ToLowerInvariant`: each character's one simple lower case (a mapping to several stays the character).
pub(crate) fn to_lower_invariant(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(one), None) => one,
                _ => c,
            }
        })
        .collect()
}

/// `Uri.EscapeDataString`: RFC 3986's unreserved characters as they are, every other byte of the UTF-8 `%XX`.
pub(crate) fn escape_data_string(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            escaped.push(b as char);
        } else {
            escaped.push_str(&format!("%{:02X}", b));
        }
    }

    escaped
}

/// `WebUtility.UrlDecode`: `+` a space, `%xx` a byte, the bytes read as UTF-8; a `%` that is not one is itself.
pub(crate) fn url_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let hex = |b: u8| -> Option<u8> { (b as char).to_digit(16).map(|d| d as u8) };
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => decoded.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high << 4) | low);
                        i += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            b => decoded.push(b),
        }
        i += 1;
    }

    String::from_utf8_lossy(&decoded).into_owned()
}

// ---- .NET's Regex (System.Text.RegularExpressions; std has none): a backtracking matcher over UTF-16 units ------------

/// A match ran past its patience (`RegexMatchTimeoutException`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RegexMatchTimeoutException;

/// One match: each group's (index, length) in UTF-16 units by its number, the whole match first; None for a group
/// that took no part.
pub(crate) struct Match {
    pub groups: Vec<Option<(usize, usize)>>,
}

/// A pattern compiled (`new Regex(pattern, RegexOptions.CultureInvariant, patience)`): classes, quantifiers greedy and
/// lazy, groups numbered, named, non-capturing and atomic, alternation, anchors, backreferences, lookarounds, inline
/// options (i m s n x).
pub(crate) struct Regex {
    program: Vec<Inst>,
    groups: usize,
    registers: usize,
    patience: Duration,
}

#[derive(Clone, Debug)]
enum Inst {
    Char(u16, bool),
    Any(bool),
    Class(Arc<ClassSet>, bool),
    Split(usize, usize),
    Jmp(usize),
    Save(usize),
    Assert(Anchor),
    Backref(usize, bool),
    Look { program: Arc<Vec<Inst>>, ahead: bool, negate: bool },
    Atomic(Arc<Vec<Inst>>),
    LoopStart(usize),
    LoopCheck(usize),
    Match,
}

#[derive(Clone, Copy, Debug)]
enum Anchor {
    Start,
    End,
    LineStart,
    LineEnd,
    TextStart,
    TextEnd,
    TextEndOrNewline,
    Boundary,
    NotBoundary,
    StartAt,
}

#[derive(Debug)]
struct ClassSet {
    negated: bool,
    ranges: Vec<(u32, u32)>,
    predicates: Vec<(ClassPredicate, bool)>,
    subtract: Option<Arc<ClassSet>>,
}

#[derive(Clone, Copy, Debug)]
enum ClassPredicate {
    Digit,
    Word,
    Space,
    Letter,
    Upper,
    Lower,
    Number,
    Punctuation,
    Separator,
    Symbol,
    Control,
}

fn is_word_unit(c: u16) -> bool {
    char::from_u32(c as u32).is_some_and(|c| c.is_alphanumeric() || c == '_' || matches!(c as u32, 0x200C | 0x200D))
}

impl ClassPredicate {
    fn test(self, c: u16) -> bool {
        let Some(ch) = char::from_u32(c as u32) else {
            return false;
        };
        match self {
            ClassPredicate::Digit => is_decimal_digit(ch),
            ClassPredicate::Word => is_word_unit(c),
            ClassPredicate::Space => ch.is_whitespace(),
            ClassPredicate::Letter => ch.is_alphabetic(),
            ClassPredicate::Upper => ch.is_uppercase(),
            ClassPredicate::Lower => ch.is_lowercase(),
            ClassPredicate::Number => ch.is_numeric(),
            ClassPredicate::Punctuation => is_punctuation(ch),
            ClassPredicate::Separator => ch.is_whitespace() && !ch.is_control(),
            ClassPredicate::Symbol => !ch.is_alphanumeric() && !ch.is_whitespace() && !ch.is_control() && !is_punctuation(ch),
            ClassPredicate::Control => ch.is_control(),
        }
    }
}

// Unicode's Nd as far as std tells it: ASCII digits and the decimal digits of the common scripts (each a block of ten)
fn is_decimal_digit(ch: char) -> bool {
    const ZEROS: &[u32] = &[
        0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20,
        0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0,
        0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    let code = ch as u32;
    ZEROS.iter().any(|&zero| code >= zero && code < zero + 10)
}

impl ClassSet {
    fn contains(&self, c: u16, ignore_case: bool) -> bool {
        let found = self.contains_exactly(c) || (ignore_case && case_variants(c).into_iter().any(|v| self.contains_exactly(v)));
        found != self.negated
    }

    fn contains_exactly(&self, c: u16) -> bool {
        let code = c as u32;
        let inside = self.ranges.iter().any(|&(low, high)| code >= low && code <= high)
            || self.predicates.iter().any(|&(predicate, negated)| predicate.test(c) != negated);
        inside && !self.subtract.as_ref().is_some_and(|subtract| subtract.contains(c, false))
    }
}

// A unit's other cases (invariant, one to one)
fn case_variants(c: u16) -> Vec<u16> {
    let Some(ch) = char::from_u32(c as u32) else {
        return Vec::new();
    };
    let mut variants = Vec::new();
    for other in ch.to_lowercase().chain(ch.to_uppercase()) {
        if other != ch && (other as u32) < 0x10000 {
            variants.push(other as u16);
        }
    }

    variants
}

fn same_ignoring_case(a: u16, b: u16) -> bool {
    a == b || case_variants(a).contains(&b)
}

// What a pattern reads as, before it is compiled
enum Node {
    Empty,
    Char(u16, bool),
    Any(bool),
    Class(Arc<ClassSet>, bool),
    Concat(Vec<Node>),
    Alternate(Vec<Node>),
    Group(Option<usize>, Box<Node>),
    Repeat { node: Box<Node>, min: u32, max: Option<u32>, greedy: bool },
    Assert(Anchor),
    Backref(usize, bool),
    NamedBackref(String, bool),
    Look { node: Box<Node>, ahead: bool, negate: bool },
    Atomic(Box<Node>),
}

#[derive(Clone, Copy)]
struct Options {
    ignore_case: bool,
    multiline: bool,
    singleline: bool,
    explicit_capture: bool,
    extended: bool,
}

struct Parser<'a> {
    pattern: &'a [u16],
    at: usize,
    next_group: usize,
    named: Vec<(String, usize)>,
    named_order: Vec<String>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u16> {
        self.pattern.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c as u16) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn error<T>(&self, why: &str) -> Result<T, String> {
        Err(format!("Invalid pattern at offset {}. {}", self.at, why))
    }

    fn alternation(&mut self, options: &mut Options) -> Result<Node, String> {
        let mut branches = vec![self.sequence(options)?];
        while self.eat('|') {
            branches.push(self.sequence(options)?);
        }

        Ok(if branches.len() == 1 { branches.pop().unwrap() } else { Node::Alternate(branches) })
    }

    fn sequence(&mut self, options: &mut Options) -> Result<Node, String> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' as u16 || c == ')' as u16 {
                break;
            }

            if options.extended {
                if char::from_u32(c as u32).is_some_and(char::is_whitespace) {
                    self.at += 1;
                    continue;
                }

                if c == '#' as u16 {
                    while let Some(c) = self.peek() {
                        self.at += 1;
                        if c == '\n' as u16 {
                            break;
                        }
                    }
                    continue;
                }
            }

            let atom = self.atom(options)?;
            let atom = self.quantified(atom)?;
            items.push(atom);
        }

        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap(),
            _ => Node::Concat(items),
        })
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.at;
        let mut value: u32 = 0;
        while let Some(c) = self.peek() {
            if !(b'0' as u16..=b'9' as u16).contains(&c) {
                break;
            }
            value = value.saturating_mul(10).saturating_add((c - b'0' as u16) as u32);
            self.at += 1;
        }

        if self.at == start { None } else { Some(value) }
    }

    fn quantified(&mut self, atom: Node) -> Result<Node, String> {
        let Some(c) = self.peek() else {
            return Ok(atom);
        };
        let (min, max) = match c {
            0x2A => {
                self.at += 1;
                (0, None)
            }
            0x2B => {
                self.at += 1;
                (1, None)
            }
            0x3F => {
                self.at += 1;
                (0, Some(1))
            }
            0x7B => {
                // {n}, {n,}, {n,m}; anything else is the brace itself
                let start = self.at;
                self.at += 1;
                match self.number() {
                    Some(min) => {
                        let max = if self.eat(',') { self.number() } else { Some(min) };
                        if !self.eat('}') {
                            self.at = start;
                            return Ok(atom);
                        }
                        if max.is_some_and(|max| max < min) {
                            return self.error("Illegal {x,y} with x > y.");
                        }
                        (min, max)
                    }
                    None => {
                        self.at = start;
                        return Ok(atom);
                    }
                }
            }
            _ => return Ok(atom),
        };
        let greedy = !self.eat('?');
        if let Some(next) = self.peek() {
            if next == '*' as u16 || next == '+' as u16 || next == '?' as u16 {
                return self.error("Nested quantifier.");
            }
        }

        Ok(Node::Repeat { node: Box::new(atom), min, max, greedy })
    }

    fn atom(&mut self, options: &mut Options) -> Result<Node, String> {
        let c = self.peek().unwrap();
        self.at += 1;
        match c {
            0x28 => self.group(options),
            0x5B => self.class().map(|set| Node::Class(Arc::new(set), options.ignore_case)),
            0x2E => Ok(Node::Any(options.singleline)),
            0x5E => Ok(Node::Assert(if options.multiline { Anchor::LineStart } else { Anchor::Start })),
            0x24 => Ok(Node::Assert(if options.multiline { Anchor::LineEnd } else { Anchor::End })),
            0x5C => self.escape(options),
            0x2A | 0x2B | 0x3F => self.error("Quantifier following nothing."),
            _ => Ok(Node::Char(c, options.ignore_case)),
        }
    }

    fn group_name(&mut self, close: char) -> Result<String, String> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            if c == close as u16 {
                if name.is_empty() {
                    return self.error("Invalid group name.");
                }
                return Ok(name);
            }
            name.push(char::from_u32(c as u32).unwrap_or('\u{FFFD}'));
        }

        self.error("Unterminated group name.")
    }

    fn group(&mut self, options: &mut Options) -> Result<Node, String> {
        let outer = *options;
        let node = if self.eat('?') {
            match self.peek().map(|c| char::from_u32(c as u32).unwrap_or('\0')) {
                Some(':') => {
                    self.at += 1;
                    let inner = self.alternation(options)?;
                    Node::Group(None, Box::new(inner))
                }
                Some('=') | Some('!') => {
                    let negate = self.peek() == Some('!' as u16);
                    self.at += 1;
                    let inner = self.alternation(options)?;
                    Node::Look { node: Box::new(inner), ahead: true, negate }
                }
                Some('>') => {
                    self.at += 1;
                    let inner = self.alternation(options)?;
                    Node::Atomic(Box::new(inner))
                }
                Some('<') if matches!(self.pattern.get(self.at + 1), Some(&c) if c == '=' as u16 || c == '!' as u16) => {
                    let negate = self.pattern[self.at + 1] == '!' as u16;
                    self.at += 2;
                    let inner = self.alternation(options)?;
                    Node::Look { node: Box::new(inner), ahead: false, negate }
                }
                Some('<') | Some('\'') => {
                    let close = if self.peek() == Some('<' as u16) { '>' } else { '\'' };
                    self.at += 1;
                    let name = self.group_name(close)?;
                    let number = match name.parse::<usize>() {
                        Ok(number) => number,
                        Err(_) => {
                            self.named_order.push(name.clone());
                            usize::MAX - self.named_order.len()
                        }
                    };
                    let inner = self.alternation(options)?;
                    Node::Group(Some(number), Box::new(inner))
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        self.at += 1;
                        if c == ')' as u16 {
                            return Ok(Node::Empty);
                        }
                    }
                    return self.error("Unterminated (?#...) comment.");
                }
                _ => {
                    // Inline options: (?imsnx-imsnx) for the rest of the group, or (?imsnx-imsnx:...) for its own
                    let mut on = true;
                    loop {
                        let Some(c) = self.peek() else {
                            return self.error("Unrecognized grouping construct.");
                        };
                        self.at += 1;
                        match char::from_u32(c as u32).unwrap_or('\0') {
                            '-' => on = false,
                            'i' => options.ignore_case = on,
                            'm' => options.multiline = on,
                            's' => options.singleline = on,
                            'n' => options.explicit_capture = on,
                            'x' => options.extended = on,
                            ')' => return Ok(Node::Empty),
                            ':' => break,
                            _ => return self.error("Unrecognized grouping construct."),
                        }
                    }
                    let inner = self.alternation(options)?;
                    *options = outer;
                    if !self.eat(')') {
                        return self.error("Not enough )'s.");
                    }
                    return Ok(Node::Group(None, Box::new(inner)));
                }
            }
        } else if options.explicit_capture {
            Node::Group(None, Box::new(self.alternation(options)?))
        } else {
            self.next_group += 1;
            let number = self.next_group;
            Node::Group(Some(number), Box::new(self.alternation(options)?))
        };
        *options = outer;
        if !self.eat(')') {
            return self.error("Not enough )'s.");
        }

        Ok(node)
    }

    fn hex(&mut self, count: usize) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..count {
            let Some(digit) = self.peek().and_then(|c| char::from_u32(c as u32)).and_then(|c| c.to_digit(16)) else {
                return self.error("Insufficient hexadecimal digits.");
            };
            value = value * 16 + digit;
            self.at += 1;
        }

        Ok(value)
    }

    // An escape that is one character (inside a class or out), or None for one that is not
    fn char_escape(&mut self, c: char) -> Result<Option<u16>, String> {
        Ok(Some(match c {
            'n' => 0x0A,
            't' => 0x09,
            'r' => 0x0D,
            'f' => 0x0C,
            'v' => 0x0B,
            'a' => 0x07,
            'e' => 0x1B,
            'x' => self.hex(2)? as u16,
            'u' => self.hex(4)? as u16,
            'c' => {
                let Some(control) = self.peek() else {
                    return self.error("Missing control character.");
                };
                self.at += 1;
                control & 0x1F
            }
            '0' => {
                let mut value = 0u16;
                let mut n = 0;
                while n < 2 && matches!(self.peek(), Some(d) if (b'0' as u16..=b'7' as u16).contains(&d)) {
                    value = value * 8 + (self.peek().unwrap() - b'0' as u16);
                    self.at += 1;
                    n += 1;
                }
                value
            }
            _ if c.is_ascii_alphanumeric() => return Ok(None),
            _ => c as u16,
        }))
    }

    fn category(&mut self, negated: bool) -> Result<(ClassPredicate, bool), String> {
        if !self.eat('{') {
            return self.error("Incomplete \\p{X} character escape.");
        }

        let name = self.group_name('}')?;
        let predicate = match name.as_str() {
            "L" | "Lo" | "Lm" | "Lt" | "IsLetter" => ClassPredicate::Letter,
            "Lu" => ClassPredicate::Upper,
            "Ll" => ClassPredicate::Lower,
            "N" | "No" | "Nl" => ClassPredicate::Number,
            "Nd" => ClassPredicate::Digit,
            "P" | "Pc" | "Pd" | "Ps" | "Pe" | "Pi" | "Pf" | "Po" => ClassPredicate::Punctuation,
            "Z" | "Zs" | "Zl" | "Zp" => ClassPredicate::Separator,
            "S" | "Sm" | "Sc" | "Sk" | "So" => ClassPredicate::Symbol,
            "C" | "Cc" => ClassPredicate::Control,
            _ => return self.error(&format!("Unknown property '{}'.", name)),
        };
        Ok((predicate, negated))
    }

    fn escape(&mut self, options: &Options) -> Result<Node, String> {
        let Some(c) = self.peek() else {
            return self.error("Illegal \\ at end of pattern.");
        };
        self.at += 1;
        let ch = char::from_u32(c as u32).unwrap_or('\0');
        let set = |predicate: ClassPredicate, negated: bool| {
            Node::Class(Arc::new(ClassSet { negated: false, ranges: Vec::new(), predicates: vec![(predicate, negated)], subtract: None }), false)
        };
        Ok(match ch {
            'd' => set(ClassPredicate::Digit, false),
            'D' => set(ClassPredicate::Digit, true),
            'w' => set(ClassPredicate::Word, false),
            'W' => set(ClassPredicate::Word, true),
            's' => set(ClassPredicate::Space, false),
            'S' => set(ClassPredicate::Space, true),
            'p' | 'P' => {
                let (predicate, negated) = self.category(ch == 'P')?;
                set(predicate, negated)
            }
            'b' => Node::Assert(Anchor::Boundary),
            'B' => Node::Assert(Anchor::NotBoundary),
            'A' => Node::Assert(Anchor::TextStart),
            'z' => Node::Assert(Anchor::TextEnd),
            'Z' => Node::Assert(Anchor::TextEndOrNewline),
            'G' => Node::Assert(Anchor::StartAt),
            'k' => {
                let close = if self.eat('<') {
                    '>'
                } else if self.eat('\'') {
                    '\''
                } else {
                    return self.error("Malformed \\k<...> named back reference.");
                };
                let name = self.group_name(close)?;
                match name.parse::<usize>() {
                    Ok(number) => Node::Backref(number, options.ignore_case),
                    Err(_) => Node::NamedBackref(name, options.ignore_case),
                }
            }
            '1'..='9' => {
                self.at -= 1;
                let number = self.number().unwrap_or(0) as usize;
                Node::Backref(number, options.ignore_case)
            }
            _ => match self.char_escape(ch)? {
                Some(unit) => Node::Char(unit, options.ignore_case),
                None => return self.error(&format!("Unrecognized escape sequence \\{}.", ch)),
            },
        })
    }

    fn class(&mut self) -> Result<ClassSet, String> {
        let negated = self.eat('^');
        let mut set = ClassSet { negated, ranges: Vec::new(), predicates: Vec::new(), subtract: None };
        let mut first = true;
        loop {
            let Some(c) = self.peek() else {
                return self.error("Unterminated [] set.");
            };
            if c == ']' as u16 && !first {
                self.at += 1;
                break;
            }

            first = false;
            // Subtraction: [a-z-[aeiou]]
            if c == '-' as u16 && self.pattern.get(self.at + 1) == Some(&('[' as u16)) {
                self.at += 2;
                set.subtract = Some(Arc::new(self.class()?));
                if !self.eat(']') {
                    return self.error("A subtraction must be the last element in a character class.");
                }
                break;
            }

            self.at += 1;
            let low: u32 = if c == '\\' as u16 {
                let Some(e) = self.peek() else {
                    return self.error("Illegal \\ at end of pattern.");
                };
                self.at += 1;
                let ech = char::from_u32(e as u32).unwrap_or('\0');
                match ech {
                    'd' | 'D' => {
                        set.predicates.push((ClassPredicate::Digit, ech == 'D'));
                        continue;
                    }
                    'w' | 'W' => {
                        set.predicates.push((ClassPredicate::Word, ech == 'W'));
                        continue;
                    }
                    's' | 'S' => {
                        set.predicates.push((ClassPredicate::Space, ech == 'S'));
                        continue;
                    }
                    'p' | 'P' => {
                        let predicate = self.category(ech == 'P')?;
                        set.predicates.push(predicate);
                        continue;
                    }
                    'b' => 0x08,
                    _ => match self.char_escape(ech)? {
                        Some(unit) => unit as u32,
                        None => return self.error(&format!("Unrecognized escape sequence \\{}.", ech)),
                    },
                }
            } else {
                c as u32
            };

            // A range, unless the dash ends the class
            if self.peek() == Some('-' as u16)
                && self.pattern.get(self.at + 1).is_some_and(|&n| n != ']' as u16 && n != '[' as u16)
            {
                self.at += 1;
                let h = self.peek().unwrap();
                self.at += 1;
                let high: u32 = if h == '\\' as u16 {
                    let Some(e) = self.peek() else {
                        return self.error("Illegal \\ at end of pattern.");
                    };
                    self.at += 1;
                    let ech = char::from_u32(e as u32).unwrap_or('\0');
                    if ech == 'b' {
                        0x08
                    } else {
                        match self.char_escape(ech)? {
                            Some(unit) => unit as u32,
                            None => return self.error("A subtraction must be the last element in a character class."),
                        }
                    }
                } else {
                    h as u32
                };
                if high < low {
                    return self.error("[x-y] range in reverse order.");
                }
                set.ranges.push((low, high));
            } else {
                set.ranges.push((low, low));
            }
        }

        Ok(set)
    }
}

struct Compiler {
    program: Vec<Inst>,
    registers: usize,
}

impl Compiler {
    fn emit(&mut self, inst: Inst) -> usize {
        self.program.push(inst);
        self.program.len() - 1
    }

    fn compile(&mut self, node: &Node) -> Result<(), String> {
        match node {
            Node::Empty => {}
            Node::Char(c, i) => {
                self.emit(Inst::Char(*c, *i));
            }
            Node::Any(singleline) => {
                self.emit(Inst::Any(*singleline));
            }
            Node::Class(set, i) => {
                self.emit(Inst::Class(set.clone(), *i));
            }
            Node::Concat(items) => {
                for item in items {
                    self.compile(item)?;
                }
            }
            Node::Alternate(branches) => {
                let mut jumps = Vec::new();
                for (k, branch) in branches.iter().enumerate() {
                    if k + 1 < branches.len() {
                        let split = self.emit(Inst::Split(0, 0));
                        self.compile(branch)?;
                        jumps.push(self.emit(Inst::Jmp(0)));
                        let next = self.program.len();
                        self.program[split] = Inst::Split(split + 1, next);
                    } else {
                        self.compile(branch)?;
                    }
                }
                let end = self.program.len();
                for jump in jumps {
                    self.program[jump] = Inst::Jmp(end);
                }
            }
            Node::Group(number, inner) => match number {
                Some(number) => {
                    self.emit(Inst::Save(number * 2));
                    self.compile(inner)?;
                    self.emit(Inst::Save(number * 2 + 1));
                }
                None => self.compile(inner)?,
            },
            Node::Repeat { node, min, max, greedy } => {
                if *min > 1000 || max.is_some_and(|max| max > 1000) {
                    // Counted repetition is unrolled: past a thousand the program would be enormous
                    return Err("Repetition counts above 1000 are not supported.".to_string());
                }

                for _ in 0..*min {
                    self.compile(node)?;
                }

                match max {
                    None => {
                        // L: split body, out; body; check progress; jmp L
                        let register = self.registers;
                        self.registers += 1;
                        let top = self.emit(Inst::Split(0, 0));
                        self.emit(Inst::LoopStart(register));
                        self.compile(node)?;
                        self.emit(Inst::LoopCheck(register));
                        self.emit(Inst::Jmp(top));
                        let out = self.program.len();
                        self.program[top] = if *greedy { Inst::Split(top + 1, out) } else { Inst::Split(out, top + 1) };
                    }
                    Some(max) => {
                        let mut splits = Vec::new();
                        for _ in *min..*max {
                            splits.push(self.emit(Inst::Split(0, 0)));
                            self.compile(node)?;
                        }
                        let out = self.program.len();
                        for split in splits {
                            self.program[split] = if *greedy { Inst::Split(split + 1, out) } else { Inst::Split(out, split + 1) };
                        }
                    }
                }
            }
            Node::Assert(anchor) => {
                self.emit(Inst::Assert(*anchor));
            }
            Node::Backref(number, i) => {
                self.emit(Inst::Backref(*number, *i));
            }
            Node::NamedBackref(..) => unreachable!("named back references are numbered before compiling"),
            Node::Look { node, ahead, negate } => {
                let mut inner = Compiler { program: Vec::new(), registers: self.registers };
                inner.compile(node)?;
                inner.emit(Inst::Match);
                self.registers = inner.registers;
                self.emit(Inst::Look { program: Arc::new(inner.program), ahead: *ahead, negate: *negate });
            }
            Node::Atomic(node) => {
                let mut inner = Compiler { program: Vec::new(), registers: self.registers };
                inner.compile(node)?;
                inner.emit(Inst::Match);
                self.registers = inner.registers;
                self.emit(Inst::Atomic(Arc::new(inner.program)));
            }
        }

        Ok(())
    }
}

// Named groups numbered after the unnamed ones, in the order they appear; their back references with them
fn number_names(node: &mut Node, names: &HashMap<String, usize>, order: &[String], first: usize) -> Result<(), String> {
    match node {
        Node::Group(number, inner) => {
            if let Some(n) = number {
                if *n >= usize::MAX - order.len() && *n < usize::MAX {
                    let index = usize::MAX - 1 - *n;
                    *n = names.get(&order[index]).copied().unwrap_or(first + index);
                }
            }
            number_names(inner, names, order, first)
        }
        Node::Concat(items) | Node::Alternate(items) => {
            for item in items {
                number_names(item, names, order, first)?;
            }
            Ok(())
        }
        Node::Repeat { node, .. } | Node::Look { node, .. } | Node::Atomic(node) => number_names(node, names, order, first),
        Node::NamedBackref(name, i) => match names.get(name.as_str()) {
            Some(&number) => {
                *node = Node::Backref(number, *i);
                Ok(())
            }
            None => Err(format!("Reference to undefined group name '{}'.", name)),
        },
        _ => Ok(()),
    }
}

// Back references to groups the pattern does not have
fn check_references(node: &Node, groups: usize) -> Result<(), String> {
    match node {
        Node::Backref(number, _) if *number >= groups => Err(format!("Reference to undefined group number {}.", number)),
        Node::Group(_, inner) | Node::Repeat { node: inner, .. } | Node::Look { node: inner, .. } | Node::Atomic(inner) => {
            check_references(inner, groups)
        }
        Node::Concat(items) | Node::Alternate(items) => items.iter().try_for_each(|item| check_references(item, groups)),
        _ => Ok(()),
    }
}

// A backtracking run's state
struct Thread<'t> {
    text: &'t [u16],
    start_at: usize,
    slots: Vec<Option<usize>>,
    registers: Vec<usize>,
    deadline: Instant,
    steps: u32,
}

enum Undo {
    Resume(usize, usize),
    Slot(usize, Option<usize>),
    Register(usize, usize),
}

impl<'t> Thread<'t> {
    fn timed_out(&mut self) -> Result<(), RegexMatchTimeoutException> {
        self.steps = self.steps.wrapping_add(1);
        if self.steps.is_multiple_of(4096) && Instant::now() > self.deadline {
            return Err(RegexMatchTimeoutException);
        }
        Ok(())
    }

    fn is_word_at(&self, at: usize) -> bool {
        at < self.text.len() && is_word_unit(self.text[at])
    }

    fn anchor(&self, anchor: Anchor, at: usize) -> bool {
        let text = self.text;
        let n = text.len();
        match anchor {
            Anchor::Start | Anchor::TextStart => at == 0,
            Anchor::End | Anchor::TextEndOrNewline => at == n || (at + 1 == n && text[at] == '\n' as u16),
            Anchor::TextEnd => at == n,
            Anchor::LineStart => at == 0 || text[at - 1] == '\n' as u16,
            Anchor::LineEnd => at == n || text[at] == '\n' as u16,
            Anchor::Boundary => (at > 0 && self.is_word_at(at - 1)) != self.is_word_at(at),
            Anchor::NotBoundary => (at > 0 && self.is_word_at(at - 1)) == self.is_word_at(at),
            Anchor::StartAt => at == self.start_at,
        }
    }

    // Runs a program from `at`; the position it ends at, or None. Captures stay as the run left them on success.
    fn run(&mut self, program: &[Inst], at: usize, end: Option<usize>) -> Result<Option<usize>, RegexMatchTimeoutException> {
        let mut stack: Vec<Undo> = Vec::new();
        let mut pc = 0usize;
        let mut pos = at;
        loop {
            self.timed_out()?;
            let ok = match &program[pc] {
                Inst::Match => {
                    if end.is_none_or(|end| end == pos) {
                        return Ok(Some(pos));
                    }
                    false
                }
                Inst::Char(c, i) => {
                    if pos < self.text.len() && (self.text[pos] == *c || (*i && same_ignoring_case(self.text[pos], *c))) {
                        pos += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Any(singleline) => {
                    if pos < self.text.len() && (*singleline || self.text[pos] != '\n' as u16) {
                        pos += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Class(set, i) => {
                    if pos < self.text.len() && set.contains(self.text[pos], *i) {
                        pos += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Split(first, second) => {
                    stack.push(Undo::Resume(*second, pos));
                    pc = *first;
                    true
                }
                Inst::Jmp(to) => {
                    pc = *to;
                    true
                }
                Inst::Save(slot) => {
                    stack.push(Undo::Slot(*slot, self.slots[*slot]));
                    self.slots[*slot] = Some(pos);
                    pc += 1;
                    true
                }
                Inst::Assert(anchor) => {
                    if self.anchor(*anchor, pos) {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Backref(number, i) => match (self.slots.get(number * 2).copied().flatten(), self.slots.get(number * 2 + 1).copied().flatten()) {
                    (Some(start), Some(stop)) if stop >= start => {
                        let length = stop - start;
                        let fits = pos + length <= self.text.len()
                            && (0..length).all(|k| {
                                let (a, b) = (self.text[start + k], self.text[pos + k]);
                                a == b || (*i && same_ignoring_case(a, b))
                            });
                        if fits {
                            pos += length;
                            pc += 1;
                        }
                        fits
                    }
                    _ => false,
                },
                Inst::LoopStart(register) => {
                    stack.push(Undo::Register(*register, self.registers[*register]));
                    self.registers[*register] = pos;
                    pc += 1;
                    true
                }
                Inst::LoopCheck(register) => {
                    // A pass that took nothing does not go round again
                    if self.registers[*register] == pos {
                        false
                    } else {
                        pc += 1;
                        true
                    }
                }
                Inst::Look { program: inner, ahead, negate } => {
                    let saved = self.slots.clone();
                    let found = if *ahead {
                        self.run(inner, pos, None)?.is_some()
                    } else {
                        let mut found = false;
                        for start in (0..=pos).rev() {
                            if self.run(inner, start, Some(pos))?.is_some() {
                                found = true;
                                break;
                            }
                            self.slots.clone_from(&saved);
                        }
                        found
                    };
                    if found != *negate {
                        if *negate {
                            self.slots = saved;
                        } else {
                            for (slot, old) in saved.iter().enumerate() {
                                if *old != self.slots[slot] {
                                    stack.push(Undo::Slot(slot, *old));
                                }
                            }
                        }
                        pc += 1;
                        true
                    } else {
                        self.slots = saved;
                        false
                    }
                }
                Inst::Atomic(inner) => {
                    let saved = self.slots.clone();
                    match self.run(inner, pos, None)? {
                        Some(to) => {
                            for (slot, old) in saved.iter().enumerate() {
                                if *old != self.slots[slot] {
                                    stack.push(Undo::Slot(slot, *old));
                                }
                            }
                            pos = to;
                            pc += 1;
                            true
                        }
                        None => {
                            self.slots = saved;
                            false
                        }
                    }
                }
            };

            if ok {
                continue;
            }

            // Back to the last choice, undoing what came after it
            loop {
                match stack.pop() {
                    None => return Ok(None),
                    Some(Undo::Slot(slot, old)) => self.slots[slot] = old,
                    Some(Undo::Register(register, old)) => self.registers[register] = old,
                    Some(Undo::Resume(to, at)) => {
                        pc = to;
                        pos = at;
                        break;
                    }
                }
            }
        }
    }
}

impl Regex {
    pub fn new(pattern: &[u16], patience: Duration) -> Result<Regex, String> {
        let mut parser = Parser { pattern, at: 0, next_group: 0, named: Vec::new(), named_order: Vec::new() };
        let mut options = Options { ignore_case: false, multiline: false, singleline: false, explicit_capture: false, extended: false };
        let mut node = parser.alternation(&mut options)?;
        if parser.at < pattern.len() {
            return parser.error("Too many )'s.");
        }

        // Named groups after the numbered ones, each name once
        let first = parser.next_group + 1;
        let mut names: HashMap<String, usize> = HashMap::new();
        for name in &parser.named_order {
            let next = first + names.len();
            names.entry(name.clone()).or_insert(next);
        }
        parser.named = names.iter().map(|(name, &number)| (name.clone(), number)).collect();
        number_names(&mut node, &names, &parser.named_order, first)?;
        let groups = first + names.len();
        check_references(&node, groups)?;

        let mut compiler = Compiler { program: Vec::new(), registers: 0 };
        compiler.emit(Inst::Save(0));
        compiler.compile(&node)?;
        compiler.emit(Inst::Save(1));
        compiler.emit(Inst::Match);
        Ok(Regex { program: compiler.program, groups, registers: compiler.registers, patience })
    }

    /// How many groups a match has, the whole match included (`GetGroupNumbers().Length`).
    pub fn get_group_numbers(&self) -> usize {
        self.groups
    }

    /// The first match at or after `start_at` (a UTF-16 index).
    pub fn r#match(&self, text: &[u16], start_at: usize) -> Result<Option<Match>, RegexMatchTimeoutException> {
        let deadline = Instant::now() + self.patience;
        self.match_from(text, start_at, deadline)
    }

    fn match_from(&self, text: &[u16], start_at: usize, deadline: Instant) -> Result<Option<Match>, RegexMatchTimeoutException> {
        let mut thread = Thread {
            text,
            start_at,
            slots: vec![None; self.groups * 2],
            registers: vec![usize::MAX; self.registers],
            deadline,
            steps: 0,
        };
        for at in start_at..=text.len() {
            thread.slots.iter_mut().for_each(|slot| *slot = None);
            if thread.run(&self.program, at, None)?.is_some() {
                let groups = (0..self.groups)
                    .map(|g| match (thread.slots[g * 2], thread.slots[g * 2 + 1]) {
                        (Some(start), Some(stop)) if stop >= start => Some((start, stop - start)),
                        _ => None,
                    })
                    .collect();
                return Ok(Some(Match { groups }));
            }
        }

        Ok(None)
    }

    pub fn is_match(&self, text: &[u16]) -> Result<bool, RegexMatchTimeoutException> {
        Ok(self.r#match(text, 0)?.is_some())
    }

    /// Every match, one after the other; an empty match moves on by one.
    pub fn matches(&self, text: &[u16]) -> Result<Vec<Match>, RegexMatchTimeoutException> {
        let deadline = Instant::now() + self.patience;
        let mut all = Vec::new();
        let mut at = 0;
        while at <= text.len() {
            let Some(found) = self.match_from(text, at, deadline)? else {
                break;
            };
            let (index, length) = found.groups[0].unwrap();
            at = if length == 0 { index + 1 } else { index + length };
            all.push(found);
        }

        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regex(pattern: &str) -> Regex {
        Regex::new(&utf16(pattern), Duration::from_secs(2)).unwrap()
    }

    fn found(pattern: &str, text: &str) -> Option<Vec<Option<(usize, usize)>>> {
        regex(pattern).r#match(&utf16(text), 0).unwrap().map(|m| m.groups)
    }

    #[test]
    fn matches_as_dotnet_does() {
        assert_eq!(found(r"(\d+)-(\d+)", "from 10-20"), Some(vec![Some((5, 5)), Some((5, 2)), Some((8, 2))]));
        assert_eq!(found(r"a*?b", "aaab"), Some(vec![Some((0, 4))]));
        assert_eq!(found(r"^\w+$", "hello world"), None);
        assert_eq!(found(r"(?i)HELLO", "say hello"), Some(vec![Some((4, 5))]));
        assert_eq!(found(r"(a)|b", "b"), Some(vec![Some((0, 1)), None]));
        assert_eq!(found(r"(\w)\1", "abccd"), Some(vec![Some((2, 2)), Some((2, 1))]));
        assert_eq!(found(r"foo(?=bar)", "foobaz foobar"), Some(vec![Some((7, 3))]));
        assert_eq!(found(r"(?<!x)y", "xy y"), Some(vec![Some((3, 1))]));
        assert_eq!(found(r"(?<year>\d{4})-(\d\d)", "2024-05"), Some(vec![Some((0, 7)), Some((5, 2)), Some((0, 4))]));
        assert_eq!(found(r"[a-c-[b]]+", "abc"), Some(vec![Some((0, 1))]));
        assert_eq!(regex(r"(a)(?<n>b)(c)").get_group_numbers(), 4);
        assert_eq!(regex("a*").matches(&utf16("baaa")).unwrap().len(), 3);
        assert!(Regex::new(&utf16("(a"), Duration::from_secs(1)).is_err());
        assert!(Regex::new(&utf16("a)"), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn urls_decode_and_encode() {
        assert_eq!(url_decode("a+b%20c%zz"), "a b c%zz");
        assert_eq!(escape_data_string("a b/é"), "a%20b%2F%C3%A9");
    }
}
