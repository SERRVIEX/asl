//! Positions are UTF-8 byte offsets (see `source.rs`). `peek` gives the character starting at a
//! byte (a stray continuation byte reads as U+FFFD, which nothing matches), and where the C# steps
//! one `char` over text it has not checked is ASCII, this steps one character (`advance`). The
//! lexer borrows the bag it reports into for its short life (`Lexer<'a>`); the second C#
//! constructor, over part of a file, is `with_range`.

use std::rc::Rc;

use crate::diagnostics::{DiagId, DiagnosticBag};
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use crate::source::{SourceFile, Span};

/// Turns source text into a flat list of tokens.
///
/// All at once, not one at a time. The parser looks ahead — a generic argument list and a less-than
/// comparison are not distinguishable until several tokens in — and backtracking over a lazy stream
/// means either buffering it anyway or lexing the same characters twice.
///
/// The lexer has modes, which is unusual and is entirely because of element syntax:
/// `<View width={200}>hello {name}</View>`. Between an element's tags the source is
/// prose, so a run of it becomes one token rather than a stream of identifiers and punctuation. A
/// brace drops back into code for an embedded expression, and the mode stack is what lets those
/// nest.
pub struct Lexer<'a> {
    file: Rc<SourceFile>,
    diagnostics: &'a mut DiagnosticBag,
    text: Rc<str>,
    modes: Vec<Mode>,
    brace_depth: Vec<i32>,

    end: i32,
    position: i32,
    previous: TokenKind,
    at_line_start: bool,
}

impl<'a> Lexer<'a> {
    fn current_mode(&self) -> Mode {
        self.modes.last().copied().unwrap_or(Mode::Code)
    }

    /// Creates a lexer over one file.
    ///
    /// * `file` - The file to read.
    /// * `diagnostics` - Where to report problems.
    pub fn new(file: &Rc<SourceFile>, diagnostics: &'a mut DiagnosticBag) -> Lexer<'a> {
        let text = file.text().clone();
        let end = text.len() as i32;
        Lexer {
            file: file.clone(),
            diagnostics,
            text,
            modes: Vec::new(),
            brace_depth: Vec::new(),
            end,
            position: 0,
            previous: TokenKind::EndOfFile,
            at_line_start: true,
        }
    }

    /// Creates a lexer over part of a file: an interpolated string's hole, its spans the
    /// file's own.
    ///
    /// * `file` - The file.
    /// * `diagnostics` - Where to report problems.
    /// * `start` - Where the part starts.
    /// * `end` - Where it ends.
    pub fn with_range(file: &Rc<SourceFile>, diagnostics: &'a mut DiagnosticBag, start: i32, end: i32) -> Lexer<'a> {
        let mut lexer = Lexer::new(file, diagnostics);
        lexer.position = start;
        lexer.end = end;
        lexer
    }

    /// Reads the whole file.
    ///
    /// Always ends with exactly one end-of-file token, so every parser lookahead has something to
    /// read without a bounds check.
    pub fn tokenize(&mut self) -> Vec<Token> {
        let mut tokens = Vec::with_capacity(((self.end - self.position).max(0) / 4 + 1) as usize);

        loop {
            // Checked before trivia is skipped, and that order is the whole of it. Whitespace between
            // an element's tags is part of the text: a space before `{name}` is spacing somebody
            // typed, and the same characters spanning a line break are indentation. Skipping it here
            // loses the first and keeps nothing of the second, so what to do with it is left to the
            // parser, which is the only thing that can tell them apart.
            if self.current_mode() == Mode::TagChildren && self.position < self.end && self.peek(0) != '<' && self.peek(0) != '{' {
                let text = self.lex_tag_text();
                tokens.push(text);
                self.update_mode(text);
                self.previous = text.kind;
                continue;
            }

            let crossed_line = self.skip_trivia();
            let starts_line = crossed_line || self.at_line_start;
            self.at_line_start = false;

            if self.position >= self.end {
                tokens.push(Token::new(TokenKind::EndOfFile, Span::new(self.end, self.end), starts_line));
                return tokens;
            }

            let token = Token { starts_line, ..self.lex_token() };
            tokens.push(token);

            self.update_mode(token);
            self.previous = token.kind;
        }
    }

    fn peek(&self, ahead: i32) -> char {
        let at = self.position + ahead;
        if at >= self.end || at < 0 {
            return '\0';
        }

        let at = at as usize;
        let bytes = self.text.as_bytes();
        if bytes[at] < 0x80 {
            return bytes[at] as char;
        }

        if !self.text.is_char_boundary(at) {
            return '\u{FFFD}';
        }

        self.text[at..].chars().next().unwrap_or('\0')
    }

    // One character on (the C#'s `_position++`)
    fn advance(&mut self) {
        let c = self.peek(0);
        self.position += if c == '\0' || c == '\u{FFFD}' { 1 } else { c.len_utf8() as i32 };
    }

    fn lex_token(&mut self) -> Token {
        let c = self.peek(0);

        // A tag's `>` is its own token, whatever follows: `<Text>=</Text>` is the text "=", not a `>=` that leaves
        // the tag open
        if c == '>' && matches!(self.current_mode(), Mode::TagHeader | Mode::TagClosing) {
            let begin = self.position;
            self.position += 1;
            return self.make(TokenKind::Greater, begin);
        }

        if Lexer::is_identifier_start(c) {
            return self.lex_identifier_or_keyword();
        }

        if c.is_ascii_digit() {
            return self.lex_number();
        }

        if c == '$' && self.peek(1) == '"' {
            return self.lex_interpolated();
        }

        // C#'s verbatim strings: `@"C:\saves"` has no escapes, `""` is a quote, and it may run over lines;
        // `$@"..."` (or `@$"..."`) has holes too
        if c == '@' && self.peek(1) == '"' {
            return self.lex_verbatim(TokenKind::StringLiteral, 2);
        }

        if ((c == '$' && self.peek(1) == '@') || (c == '@' && self.peek(1) == '$')) && self.peek(2) == '"' {
            return self.lex_verbatim(TokenKind::InterpolatedString, 3);
        }

        match c {
            '"' => self.lex_string(),
            '\'' => self.lex_char(),
            _ => self.lex_punctuation(),
        }
    }

    /// Skips whitespace and comments, reporting whether a line ended.
    ///
    /// Returns true when at least one line terminator was crossed.
    fn skip_trivia(&mut self) -> bool {
        let mut crossed_line = false;

        while self.position < self.end {
            let c = self.peek(0);

            if c == '\n' {
                crossed_line = true;
                self.position += 1;
                continue;
            }

            if matches!(c, ' ' | '\t' | '\r' | '\u{000C}' | '\u{000B}') {
                self.position += 1;
                continue;
            }

            if c == '/' && self.peek(1) == '/' {
                while self.position < self.end && self.peek(0) != '\n' {
                    self.advance();
                }

                continue;
            }

            if c == '/' && self.peek(1) == '*' {
                let begin = self.position;
                self.position += 2;

                while self.position < self.end && !(self.peek(0) == '*' && self.peek(1) == '/') {
                    if self.peek(0) == '\n' {
                        crossed_line = true;
                    }

                    self.advance();
                }

                if self.position >= self.end {
                    self.diagnostics.error(DiagId::UnterminatedComment, Span::new(begin, self.end), "unterminated comment", Some(&self.file));
                    return crossed_line;
                }

                self.position += 2;
                continue;
            }

            break;
        }

        crossed_line
    }

    fn lex_identifier_or_keyword(&mut self) -> Token {
        let begin = self.position;
        while Lexer::is_identifier_part(self.peek(0)) {
            self.advance();
        }

        // A closing tag's name and an attribute's name are identifiers, but a keyword spelling in
        // those places is still a name — `<Button class={...}>` must not lex `class` as a keyword.
        let kind = if matches!(self.current_mode(), Mode::TagHeader | Mode::TagClosing) {
            TokenKind::Identifier
        } else {
            Tokens::keyword_kind(&self.text[begin as usize..self.position as usize])
        };

        self.make(kind, begin)
    }

    /// Reads a numeric literal, including its base prefix, separators, exponent and suffix.
    ///
    /// Two details decide more than they look like they should. A dot only starts a fraction when a
    /// digit follows, or `1.ToString()` swallows the member access into the number. And anything
    /// still glued to the literal afterwards is a typo rather than a token, so `1two` reports a
    /// bad suffix instead of lexing as `1` and then failing somewhere else about `two`.
    fn lex_number(&mut self) -> Token {
        let begin = self.position;

        if self.peek(0) == '0' && matches!(self.peek(1), 'x' | 'X') {
            self.position += 2;
            if !self.read_digits(|c| c.is_ascii_hexdigit()) {
                self.diagnostics.error(
                    DiagId::MalformedNumber,
                    Span::new(begin, self.position),
                    "hexadecimal literal has no digits",
                    Some(&self.file),
                );
            }

            self.skip_trailing_identifier();
            return self.make(TokenKind::IntLiteral, begin);
        }

        if self.peek(0) == '0' && matches!(self.peek(1), 'b' | 'B') {
            self.position += 2;
            if !self.read_digits(|c| c == '0' || c == '1') {
                self.diagnostics.error(DiagId::MalformedNumber, Span::new(begin, self.position), "binary literal has no digits", Some(&self.file));
            }

            self.skip_trailing_identifier();
            return self.make(TokenKind::IntLiteral, begin);
        }

        self.read_digits(|c| c.is_ascii_digit());

        let mut is_real = false;
        if self.peek(0) == '.' && self.peek(1).is_ascii_digit() {
            is_real = true;
            self.position += 1;
            self.read_digits(|c| c.is_ascii_digit());
        }

        if matches!(self.peek(0), 'e' | 'E') {
            let mark = self.position;
            self.position += 1;
            if matches!(self.peek(0), '+' | '-') {
                self.position += 1;
            }

            if self.read_digits(|c| c.is_ascii_digit()) {
                is_real = true;
            } else {
                self.diagnostics.error(DiagId::MalformedNumber, Span::new(mark, self.position), "exponent has no digits", Some(&self.file));
                self.position = mark;
            }
        }

        let mut kind = if is_real { TokenKind::DoubleLiteral } else { TokenKind::IntLiteral };
        let suffix = self.peek(0);

        if matches!(suffix, 'f' | 'F') {
            self.position += 1;
            kind = TokenKind::FloatLiteral;
        } else if matches!(suffix, 'd' | 'D') {
            self.position += 1;
            kind = TokenKind::DoubleLiteral;
        } else if !is_real && matches!(suffix, 'l' | 'L') {
            self.position += 1;
        }

        if Lexer::is_identifier_part(self.peek(0)) {
            let bad = self.position;
            self.skip_trailing_identifier();
            self.diagnostics.error(
                DiagId::MalformedNumber,
                Span::new(bad, self.position),
                "unknown suffix on a numeric literal",
                Some(&self.file),
            );
        }

        self.make(kind, begin)
    }

    /// Reads digits, allowing underscores between them but not at the end.
    fn read_digits(&mut self, is_digit: fn(char) -> bool) -> bool {
        let mut any = false;
        let mut trailing_separator = false;

        while is_digit(self.peek(0)) || self.peek(0) == '_' {
            trailing_separator = self.peek(0) == '_';
            if !trailing_separator {
                any = true;
            }

            self.position += 1;
        }

        if trailing_separator {
            self.diagnostics.error(
                DiagId::MalformedNumber,
                Span::new(self.position - 1, self.position),
                "a numeric literal cannot end with '_'",
                Some(&self.file),
            );
        }

        any
    }

    fn skip_trailing_identifier(&mut self) {
        while Lexer::is_identifier_part(self.peek(0)) {
            self.advance();
        }
    }

    fn lex_string(&mut self) -> Token {
        let begin = self.position;

        // Three quotes open a literal that runs, exactly as written, to the next three. Nothing in
        // it is an escape and a newline is a newline, which is what a stylesheet, a shader or a
        // block of prose needs and what escaping one line at a time has always been a way around.
        if self.peek(0) == '"' && self.peek(1) == '"' && self.peek(2) == '"' {
            return self.lex_raw_string(begin);
        }

        self.position += 1;

        while self.position < self.end && self.peek(0) != '"' {
            if self.peek(0) == '\n' {
                break;
            }

            if self.peek(0) == '\\' {
                if !self.lex_escape() {
                    return self.make(TokenKind::StringLiteral, begin);
                }

                continue;
            }

            self.advance();
        }

        if self.position >= self.end || self.peek(0) != '"' {
            self.diagnostics.error(
                DiagId::UnterminatedLiteral,
                Span::new(begin, self.position),
                "unterminated string literal",
                Some(&self.file),
            );
            return self.make(TokenKind::StringLiteral, begin);
        }

        self.position += 1;
        self.make(TokenKind::StringLiteral, begin)
    }

    /// Reads `$"…{expression}…"` whole; the parser takes the holes apart.
    ///
    /// A hole runs to its matching brace, past strings and braces of its own, so
    /// `$"{names["a"]}"` and `$"{new Point { }}"` are one token each.
    fn lex_interpolated(&mut self) -> Token {
        let begin = self.position;
        self.position += 2;

        while self.position < self.end && self.peek(0) != '"' && self.peek(0) != '\n' {
            let c = self.peek(0);
            if c == '\\' {
                if !self.lex_escape() {
                    return self.make(TokenKind::InterpolatedString, begin);
                }

                continue;
            }

            if c == '{' && self.peek(1) == '{' {
                self.position += 2;
                continue;
            }

            if c == '}' && self.peek(1) == '}' {
                self.position += 2;
                continue;
            }

            if c == '{' {
                self.skip_hole();
                continue;
            }

            self.advance();
        }

        if self.position >= self.end || self.peek(0) != '"' {
            self.diagnostics.error(
                DiagId::UnterminatedLiteral,
                Span::new(begin, self.position),
                "unterminated string literal",
                Some(&self.file),
            );
            return self.make(TokenKind::InterpolatedString, begin);
        }

        self.position += 1;
        self.make(TokenKind::InterpolatedString, begin)
    }

    // From a hole's '{' to just past its '}', over the strings and characters inside it
    fn skip_hole(&mut self) {
        let mut depth = 0;
        while self.position < self.end && self.peek(0) != '\n' {
            let c = self.peek(0);
            if c == '"' || c == '\'' {
                self.position += 1;
                while self.position < self.end && self.peek(0) != c && self.peek(0) != '\n' {
                    if self.peek(0) == '\\' {
                        self.position += 1;
                    }

                    self.advance();
                }

                self.advance();
                continue;
            }

            self.advance();
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
        }
    }

    fn lex_verbatim(&mut self, kind: TokenKind, prefix: i32) -> Token {
        let begin = self.position;
        self.position += prefix;
        while self.position < self.end {
            let c = self.peek(0);
            if c == '"' {
                self.position += 1;
                if self.peek(0) != '"' {
                    return self.make(kind, begin);
                }

                self.position += 1;
                continue;
            }

            if kind == TokenKind::InterpolatedString && c == '{' {
                if self.peek(1) == '{' {
                    self.position += 2;
                    continue;
                }

                self.skip_hole();
                continue;
            }

            self.advance();
        }

        self.diagnostics.error(
            DiagId::UnterminatedLiteral,
            Span::new(begin, self.position),
            "unterminated string literal",
            Some(&self.file),
        );
        self.make(kind, begin)
    }

    fn lex_raw_string(&mut self, begin: i32) -> Token {
        self.position += 3;

        while self.position < self.end {
            if self.peek(0) == '"' && self.peek(1) == '"' && self.peek(2) == '"' {
                self.position += 3;
                self.check_raw_lines(begin);
                return self.make(TokenKind::StringLiteral, begin);
            }

            self.advance();
        }

        self.diagnostics.error(
            DiagId::UnterminatedLiteral,
            Span::new(begin, self.position),
            "unterminated raw string literal: it is closed by three quotes",
            Some(&self.file),
        );

        self.make(TokenKind::StringLiteral, begin)
    }

    // Over several lines, as in C#: the text starts on the line after the opening quotes, and the closing quotes stand
    // on a line of their own (their indentation is the margin). Text beside either would be lost.
    fn check_raw_lines(&mut self, begin: i32) {
        let body = &self.text[(begin + 3) as usize..(self.position - 3) as usize];
        let (Some(first), Some(last)) = (body.find('\n'), body.rfind('\n')) else {
            return;
        };

        if !body[..first].trim().is_empty() || !body[last + 1..].trim().is_empty() {
            self.diagnostics.error(
                DiagId::RawStringLines,
                Span::new(begin, self.position),
                "a raw string over several lines starts on the line after its opening quotes, and its closing quotes stand on a line of their own",
                Some(&self.file),
            );
        }
    }

    fn lex_char(&mut self) -> Token {
        let begin = self.position;
        self.position += 1;

        let content_start = self.position;
        while self.position < self.end && self.peek(0) != '\'' {
            if self.peek(0) == '\n' {
                break;
            }

            if self.peek(0) == '\\' {
                if !self.lex_escape() {
                    return self.make(TokenKind::CharLiteral, begin);
                }

                continue;
            }

            self.advance();
        }

        if self.position >= self.end || self.peek(0) != '\'' {
            self.diagnostics.error(
                DiagId::UnterminatedLiteral,
                Span::new(begin, self.position),
                "unterminated character literal",
                Some(&self.file),
            );
            return self.make(TokenKind::CharLiteral, begin);
        }

        if self.position == content_start {
            self.diagnostics.error(
                DiagId::MalformedCharLiteral,
                Span::new(begin, self.position + 1),
                "empty character literal",
                Some(&self.file),
            );
        }

        self.position += 1;
        self.make(TokenKind::CharLiteral, begin)
    }

    /// Consumes one escape sequence after the backslash.
    ///
    /// Both `\u` and `\U` exist because a character in this language is a full code point, so
    /// four hexadecimal digits cannot spell every character the type can hold. Without the eight-digit
    /// form the language could store a character its own literals could not write.
    ///
    /// Returns false when the sequence is malformed and the caller should stop.
    fn lex_escape(&mut self) -> bool {
        let begin = self.position;
        self.position += 1;
        let c = self.peek(0);

        match c {
            'n' | 'r' | 't' | '0' | '\\' | '\'' | '"' => {
                self.position += 1;
                true
            }

            'u' | 'U' => {
                let wide = c == 'U';
                let needed = if wide { 8 } else { 4 };
                self.position += 1;

                let mut count = 0;
                while count < needed && self.peek(0).is_ascii_hexdigit() {
                    self.position += 1;
                    count += 1;
                }

                if count != needed {
                    self.diagnostics.error(
                        DiagId::InvalidEscape,
                        Span::new(begin, self.position),
                        format!("\\{} needs exactly {} hexadecimal digits", c, if wide { "eight" } else { "four" }),
                        Some(&self.file),
                    );
                    return false;
                }

                true
            }

            _ => {
                if c == '\0' || c == '\n' {
                    return false;
                }

                self.advance();
                self.diagnostics.error(
                    DiagId::InvalidEscape,
                    Span::new(begin, self.position),
                    format!("unknown escape sequence '\\{}'", c),
                    Some(&self.file),
                );
                true
            }
        }
    }

    fn lex_punctuation(&mut self) -> Token {
        let begin = self.position;
        let (kind, length) = Tokens::match_punctuation(&self.text[self.position as usize..]);

        if length == 0 {
            let c = self.peek(0);
            self.advance();
            self.diagnostics.error(
                DiagId::UnexpectedCharacter,
                Span::new(begin, self.position),
                format!("unexpected character '{}'", c),
                Some(&self.file),
            );
            return self.make(TokenKind::Unknown, begin);
        }

        self.position += length;
        self.make(kind, begin)
    }

    /// Reads a run of an element's prose as one token.
    ///
    /// One token because it is prose, not code: a comma or a full stop inside it means nothing to the
    /// language, and splitting it into tokens would only give the parser something to reassemble.
    fn lex_tag_text(&mut self) -> Token {
        let begin = self.position;
        while self.position < self.end && self.peek(0) != '<' && self.peek(0) != '{' {
            self.advance();
        }

        self.make(TokenKind::TagText, begin)
    }

    /// Whether a less-than here opens an element rather than comparing two things.
    ///
    /// One rule settles it: an element may only begin where a value is expected. After an identifier,
    /// a literal, a closing parenthesis or a closing bracket the source is in the middle of an
    /// expression, so the character is less-than or the start of a type argument list. That is
    /// why `List<int>` and `<View/>` can share a character.
    fn opens_element(&self) -> bool {
        !matches!(
            self.previous,
            TokenKind::Identifier
                | TokenKind::IntLiteral
                | TokenKind::FloatLiteral
                | TokenKind::DoubleLiteral
                | TokenKind::StringLiteral
                | TokenKind::CharLiteral
                | TokenKind::RightParen
                | TokenKind::RightBracket
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Null
                | TokenKind::Self_
                | TokenKind::Super
        )
    }

    /// Moves between modes after each token, which is the whole of the element grammar the lexer
    /// needs to know.
    fn update_mode(&mut self, token: Token) {
        match self.current_mode() {
            Mode::Code => {
                // Both halves are needed: the first keeps `a < b` a comparison, the second keeps a
                // lone `<` in a run of operators from opening anything. `<>` is the third case, a
                // fragment, which names nothing.
                if token.kind == TokenKind::Less && self.opens_element() && (Lexer::is_identifier_start(self.peek(0)) || self.peek(0) == '>') {
                    self.modes.push(Mode::TagHeader);
                } else if token.kind == TokenKind::LeftBrace {
                    if let Some(depth) = self.brace_depth.last_mut() {
                        *depth += 1;
                    }
                } else if token.kind == TokenKind::RightBrace && !self.brace_depth.is_empty() {
                    if *self.brace_depth.last().unwrap() == 0 {
                        self.brace_depth.pop();
                        self.modes.pop();
                    } else {
                        *self.brace_depth.last_mut().unwrap() -= 1;
                    }
                }
            }

            Mode::TagHeader => {
                if token.kind == TokenKind::Greater {
                    // The closing angle bracket ends the header either way; the slash before it says
                    // which way. Leaving on the slash would put the bracket outside the header, where
                    // it would read as text.
                    if self.previous == TokenKind::Slash {
                        self.modes.pop();
                    } else {
                        *self.modes.last_mut().unwrap() = Mode::TagChildren;
                    }
                } else if token.kind == TokenKind::LeftBrace {
                    self.modes.push(Mode::Code);
                    self.brace_depth.push(0);
                }
            }

            Mode::TagClosing => {
                if token.kind == TokenKind::Greater {
                    self.modes.pop();
                }
            }

            Mode::TagChildren => {
                if token.kind == TokenKind::Less {
                    if self.peek(0) == '/' {
                        // The closing tag has started. Its name must lex as a name, so children mode
                        // ends here rather than at the bracket — but the element itself does not end
                        // until the bracket, or what follows would be read as more children.
                        *self.modes.last_mut().unwrap() = Mode::TagClosing;
                    } else {
                        self.modes.push(Mode::TagHeader);
                    }
                } else if token.kind == TokenKind::LeftBrace {
                    self.modes.push(Mode::Code);
                    self.brace_depth.push(0);
                }
            }
        }
    }

    fn make(&self, kind: TokenKind, begin: i32) -> Token {
        Token::new(kind, Span::new(begin, self.position), false)
    }

    fn is_identifier_start(c: char) -> bool {
        c.is_alphabetic() || c == '_'
    }

    fn is_identifier_part(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }
}

/// Where the lexer is in the element grammar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Ordinary source.
    Code,

    /// Inside an opening tag, between the name and the closing angle bracket.
    TagHeader,

    /// Between an element's tags, where the source is prose.
    TagChildren,

    /// Inside a closing tag, where the name is code again.
    TagClosing,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(source: &str) -> (Vec<Token>, DiagnosticBag, Rc<SourceFile>) {
        let file = Rc::new(SourceFile::new("test.asl", source));
        let mut diagnostics = DiagnosticBag::new();
        let tokens = Lexer::new(&file, &mut diagnostics).tokenize();
        (tokens, diagnostics, file)
    }

    fn kinds(source: &str) -> Vec<TokenKind> {
        lex(source).0.iter().map(|t| t.kind).collect()
    }

    fn text_of(token: &Token, file: &SourceFile) -> String {
        token.text_in(file).to_string()
    }

    fn has(diagnostics: &DiagnosticBag, id: DiagId) -> bool {
        diagnostics.items().iter().any(|d| d.id == id)
    }

    use TokenKind as K;

    #[test]
    fn every_stream_ends_with_exactly_one_end_of_file() {
        let tokens = lex("const x = 1;").0;
        assert_eq!(tokens.last().unwrap().kind, K::EndOfFile);
        assert_eq!(tokens.iter().filter(|t| t.kind == K::EndOfFile).count(), 1);
    }

    #[test]
    fn keywords_and_identifiers_are_told_apart() {
        assert_eq!(kinds("class Foo { }"), [K::Class, K::Identifier, K::LeftBrace, K::RightBrace, K::EndOfFile]);
    }

    #[test]
    fn punctuation_takes_the_longest_match() {
        assert_eq!(kinds("<<="), [K::LessLessEqual, K::EndOfFile]);
        assert_eq!(kinds("<<"), [K::LessLess, K::EndOfFile]);
        assert_eq!(kinds("<="), [K::LessEqual, K::EndOfFile]);
        assert_eq!(kinds("<"), [K::Less, K::EndOfFile]);
    }

    #[test]
    fn there_is_no_right_shift_token() {
        assert_eq!(kinds(">>"), [K::Greater, K::Greater, K::EndOfFile]);
    }

    #[test]
    fn a_dot_only_starts_a_fraction_when_a_digit_follows() {
        assert_eq!(kinds("1.toString()"), [K::IntLiteral, K::Dot, K::Identifier, K::LeftParen, K::RightParen, K::EndOfFile]);
        assert_eq!(kinds("1.5"), [K::DoubleLiteral, K::EndOfFile]);
    }

    #[test]
    fn numeric_literals_take_their_kind_from_their_shape_and_suffix() {
        for (source, expected) in [
            ("42", K::IntLiteral),
            ("0xFF", K::IntLiteral),
            ("0b1010", K::IntLiteral),
            ("42L", K::IntLiteral),
            ("1.5", K::DoubleLiteral),
            ("1.5f", K::FloatLiteral),
            ("1e10", K::DoubleLiteral),
            ("1.5e-3", K::DoubleLiteral),
            ("2d", K::DoubleLiteral),
        ] {
            assert_eq!(lex(source).0[0].kind, expected, "{}", source);
        }
    }

    #[test]
    fn digit_separators_are_allowed_between_digits_but_not_at_the_end() {
        assert!(lex("1_000_000").1.items().is_empty());
        assert!(has(&lex("1_000_").1, DiagId::MalformedNumber));
    }

    #[test]
    fn a_typo_glued_to_a_literal_is_reported_rather_than_split() {
        let (tokens, diagnostics, _) = lex("1two");
        assert_eq!(tokens[0].kind, K::IntLiteral);
        assert_eq!(tokens[1].kind, K::EndOfFile);
        assert!(has(&diagnostics, DiagId::MalformedNumber));
    }

    #[test]
    fn an_exponent_with_no_digits_backtracks_and_then_reads_as_a_bad_suffix() {
        let (tokens, diagnostics, file) = lex("1e");
        assert!(has(&diagnostics, DiagId::MalformedNumber));
        assert_eq!(text_of(&tokens[0], &file), "1e");
        assert_eq!(tokens[1].kind, K::EndOfFile);
    }

    #[test]
    fn strings_and_characters_carry_their_quotes() {
        let (tokens, _, file) = lex("\"hi\" 'c'");
        assert_eq!(tokens[0].kind, K::StringLiteral);
        assert_eq!(text_of(&tokens[0], &file), "\"hi\"");
        assert_eq!(tokens[1].kind, K::CharLiteral);
    }

    #[test]
    fn an_unterminated_string_is_reported_at_the_opening_quote() {
        assert!(has(&lex("\"never closed").1, DiagId::UnterminatedLiteral));
    }

    #[test]
    fn both_unicode_escape_widths_are_accepted() {
        assert!(lex("\"\\u00e9\"").1.items().is_empty());
        assert!(lex("\"\\U0001F600\"").1.items().is_empty());
        assert!(has(&lex("\"\\u12\"").1, DiagId::InvalidEscape));
    }

    #[test]
    fn an_unknown_escape_is_reported_but_lexing_continues() {
        let (tokens, diagnostics, _) = lex("\"a\\qb\"");
        assert!(has(&diagnostics, DiagId::InvalidEscape));
        assert_eq!(tokens[0].kind, K::StringLiteral);
    }

    #[test]
    fn comments_are_skipped_and_an_unterminated_one_is_reported() {
        assert_eq!(kinds("a // trailing\n"), [K::Identifier, K::EndOfFile]);
        assert_eq!(kinds("a /* gone */ b"), [K::Identifier, K::Identifier, K::EndOfFile]);
        assert!(has(&lex("/* never closed").1, DiagId::UnterminatedComment));
    }

    #[test]
    fn a_token_knows_whether_a_line_broke_before_it() {
        let tokens = lex("a\nb c").0;
        assert!(tokens[0].starts_line);
        assert!(tokens[1].starts_line);
        assert!(!tokens[2].starts_line);
    }

    #[test]
    fn less_than_after_a_value_is_a_comparison_not_an_element() {
        assert_eq!(kinds("a < b"), [K::Identifier, K::Less, K::Identifier, K::EndOfFile]);
        assert_eq!(kinds("List<int>"), [K::Identifier, K::Less, K::Int, K::Greater, K::EndOfFile]);
    }

    #[test]
    fn an_elements_prose_becomes_one_token() {
        let (tokens, _, file) = lex("return <Text>hello there</Text>;");
        let text = tokens.iter().find(|t| t.kind == K::TagText).unwrap();
        assert_eq!(text_of(text, &file), "hello there");
    }

    #[test]
    fn an_embedded_expression_inside_prose_is_code_again() {
        let (tokens, _, file) = lex("return <Text>hi {name} there</Text>;");
        let texts: Vec<String> = tokens.iter().filter(|t| t.kind == K::TagText).map(|t| text_of(t, &file)).collect();
        assert_eq!(texts, ["hi ", " there"]);
        assert!(tokens.iter().any(|t| t.kind == K::Identifier && text_of(t, &file) == "name"));
    }

    #[test]
    fn a_self_closing_element_leaves_children_mode_immediately() {
        let tokens = lex("return <View/> + 1;").0;
        assert!(!tokens.iter().any(|t| t.kind == K::TagText));
        assert!(tokens.iter().any(|t| t.kind == K::Plus));
    }

    #[test]
    fn a_keyword_spelling_inside_a_tag_is_a_name() {
        let (tokens, _, file) = lex("return <Button class={x}/>;");
        assert!(tokens.iter().any(|t| t.kind == K::Identifier && text_of(t, &file) == "class"));
        assert!(!tokens.iter().any(|t| t.kind == K::Class));
    }

    #[test]
    fn nested_elements_and_braces_unwind_correctly() {
        let (tokens, diagnostics, file) = lex("return <View width={f({a: 1})}><Text>x</Text></View>;");
        assert!(diagnostics.items().is_empty());
        let texts: Vec<String> = tokens.iter().filter(|t| t.kind == K::TagText).map(|t| text_of(t, &file)).collect();
        assert_eq!(texts, ["x"]);
    }

    #[test]
    fn text_right_after_a_tag_is_text_whatever_its_characters() {
        // SyntaxTests.TextRightAfterATagIsTextWhateverItsCharacters
        for (markup, text) in [
            ("<Text>=</Text>", "="),
            ("<Text>==</Text>", "=="),
            ("<Text>=></Text>", "=>"),
            ("<Text>>=</Text>", ">="),
            ("<Text>></Text>", ">"),
            ("<Text a={1}>=</Text>", "="),
            ("<Text>{a}>{b}</Text>", ">"),
        ] {
            let source = format!("const v = {};", markup);
            let (tokens, _, _) = lex(&source);
            let texts: String = tokens
                .iter()
                .filter(|t| t.kind == K::TagText)
                .map(|t| &source[t.span.start as usize..t.span.end as usize])
                .collect();
            assert_eq!(texts, text, "{}", markup);
            assert_eq!(tokens[tokens.len() - 2].kind, K::Semicolon, "{}", markup);
        }
    }

    #[test]
    fn interpolations_and_raw_strings_are_one_token() {
        assert_eq!(kinds("$\"{names[\"a\"]} and {new Point { }}\""), [K::InterpolatedString, K::EndOfFile]);
        assert_eq!(kinds("\"\"\"a\n\"b\"\n\"\"\""), [K::StringLiteral, K::EndOfFile]);
    }

    #[test]
    fn text_outside_ascii_lexes_on_character_boundaries() {
        let (tokens, diagnostics, file) = lex("const café = \"naïve\"; // ünïcode\nreturn <Text>héllo wörld</Text>;");
        assert!(diagnostics.items().is_empty());
        assert_eq!(text_of(&tokens[1], &file), "café");
        assert_eq!(text_of(&tokens[3], &file), "\"naïve\"");
        assert!(tokens.iter().any(|t| t.kind == K::TagText && text_of(t, &file) == "héllo wörld"));

        let (tokens, diagnostics, _) = lex("a § b");
        assert!(has(&diagnostics, DiagId::UnexpectedCharacter));
        assert_eq!(tokens[1].kind, K::Unknown);
        assert_eq!(tokens[2].kind, K::Identifier);
    }

    fn corpus() -> Vec<std::path::PathBuf> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../csharp/Tests/corpus");
        let mut found = Vec::new();
        let mut pending = vec![root];
        while let Some(folder) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|e| e == "asl") {
                    found.push(path);
                }
            }
        }

        found.sort();
        found
    }

    #[test]
    fn the_whole_corpus_lexes_without_a_diagnostic() {
        let files = corpus();
        if files.is_empty() {
            return; // the C# repository is not beside this one
        }

        assert!(files.len() > 20, "expected the example corpus, found {} files", files.len());
        let mut failures = Vec::new();
        let mut token_count = 0;
        for path in &files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let file = Rc::new(SourceFile::new(name.clone(), std::fs::read_to_string(path).unwrap()));
            let mut diagnostics = DiagnosticBag::new();
            let tokens = Lexer::new(&file, &mut diagnostics).tokenize();
            token_count += tokens.len();
            if diagnostics.count() > 0 {
                failures.push(format!("{}: {}", name, diagnostics.items()[0].format(Some(&file))));
            }

            if tokens.iter().any(|t| t.kind == K::Unknown) {
                failures.push(format!("{}: produced an unknown token", name));
            }

            // The token spans cover the source without overlapping
            let mut previous_end = 0;
            for token in &tokens {
                assert!(token.span.start >= previous_end, "{}: {} overlaps the token before it", name, token);
                assert!(token.span.end as usize <= file.text().len(), "{}: {} runs past the end", name, token);
                previous_end = token.span.end;
            }
        }

        assert!(failures.is_empty(), "{}", failures.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
        assert!(token_count > 10_000, "only {} tokens across the corpus", token_count);
    }
}
