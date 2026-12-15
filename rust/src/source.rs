//! Offsets: a [`Span`] holds UTF-8 byte offsets into [`SourceFile::text`] (the C# holds UTF-16
//! code units — what a `string` indexes). Every span the lexer makes falls on character
//! boundaries. [`SourceFile::position_of`] counts its column in UTF-16 units, so a position reads
//! as the C#'s does for any text.
//!
//! Sharing: a file is held as `Rc<SourceFile>` wherever the C# keeps a reference to one (a
//! diagnostic, a lexer, a parsed file); a diagnostic's file is compared by identity
//! (`Rc::ptr_eq`), as the C# compares it with `ReferenceEquals`.

use std::fmt;
use std::rc::Rc;

/// A half-open range of characters in a source file.
///
/// Offsets rather than line and column, because that is what every phase actually compares and
/// stores. Turning one into a line and column costs a binary search and happens once, when a
/// diagnostic is printed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Span {
    /// The first character.
    pub start: i32,

    /// One past the last.
    pub end: i32,
}

impl Span {
    /// How many characters the span covers.
    pub fn length(&self) -> i32 {
        self.end - self.start
    }

    /// True when the span covers nothing.
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// Creates a span.
    pub const fn new(start: i32, end: i32) -> Span {
        Span { start, end }
    }

    /// The smallest span covering both.
    pub fn to(&self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{})", self.start, self.end)
    }
}

/// A position a person can act on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct LineColumn {
    /// The one-based line.
    pub line: i32,

    /// The one-based column.
    pub column: i32,
}

impl LineColumn {
    /// Creates a position.
    pub const fn new(line: i32, column: i32) -> LineColumn {
        LineColumn { line, column }
    }
}

impl fmt::Display for LineColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// One source file, and the line table that turns offsets into positions.
///
/// The line starts are computed once when the file is created rather than each time a diagnostic
/// needs them. A file with an error usually has several, and scanning for newlines per diagnostic
/// turns a hundred errors into a hundred passes over the text.
#[derive(Debug)]
pub struct SourceFile {
    line_starts: Vec<i32>,

    /// What to call this file in a diagnostic.
    name: String,

    /// The file's text (shared, so a lexer can hold it beside the file).
    text: Rc<str>,
}

impl SourceFile {
    /// What to call this file in a diagnostic.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's text.
    pub fn text(&self) -> &Rc<str> {
        &self.text
    }

    /// How many lines it has.
    pub fn line_count(&self) -> i32 {
        self.line_starts.len() as i32
    }

    /// Creates a file.
    ///
    /// * `name` - What to call it in a diagnostic.
    /// * `text` - Its contents.
    pub fn new(name: impl Into<String>, text: impl Into<Rc<str>>) -> SourceFile {
        let text: Rc<str> = text.into();
        let line_starts = SourceFile::build_line_starts(&text);
        SourceFile { line_starts, name: name.into(), text }
    }

    /// Reads a file from disk.
    ///
    /// * `path` - Where it is.
    ///
    /// The C# throws when the file cannot be read; here that is the error.
    pub fn load(path: &str) -> std::io::Result<SourceFile> {
        let text = std::fs::read_to_string(path)?;
        Ok(SourceFile::new(path, text))
    }

    /// The text a span covers.
    pub fn text_of(&self, span: Span) -> &str {
        let length = self.text.len() as i32;
        let start = span.start.clamp(0, length);
        let end = (start + span.length().max(0)).min(length);
        let (start, end) = (Self::floor_boundary(&self.text, start as usize), Self::floor_boundary(&self.text, end as usize));
        &self.text[start..end.max(start)]
    }

    /// Where an offset falls, as a person would say it.
    ///
    /// * `offset` - The character offset.
    ///
    /// Returns the one-based line and column (the column in UTF-16 units, as the C# counts it).
    pub fn position_of(&self, offset: i32) -> LineColumn {
        let offset = offset.clamp(0, self.text.len() as i32);

        let mut low: usize = 0;
        let mut high: usize = self.line_starts.len() - 1;
        while low < high {
            let middle = (low + high).div_ceil(2);
            if self.line_starts[middle] <= offset {
                low = middle;
            } else {
                high = middle - 1;
            }
        }

        let line_start = self.line_starts[low] as usize;
        let at = Self::floor_boundary(&self.text, offset as usize);
        let column = self.text[line_start..at.max(line_start)].encode_utf16().count() as i32;
        LineColumn::new(low as i32 + 1, column + 1)
    }

    /// The text of one line, without its terminator.
    ///
    /// * `line` - The one-based line number.
    pub fn line_text(&self, line: i32) -> &str {
        if line < 1 || line as usize > self.line_starts.len() {
            return "";
        }

        let bytes = self.text.as_bytes();
        let start = self.line_starts[line as usize - 1] as usize;
        let mut end = if (line as usize) < self.line_starts.len() { self.line_starts[line as usize] as usize } else { self.text.len() };
        while end > start && (bytes[end - 1] == b'\n' || bytes[end - 1] == b'\r') {
            end -= 1;
        }

        &self.text[start..end]
    }

    fn build_line_starts(text: &str) -> Vec<i32> {
        let mut starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i as i32 + 1);
            }
        }

        starts
    }

    // The nearest character boundary at or before an offset
    fn floor_boundary(text: &str, mut at: usize) -> usize {
        at = at.min(text.len());
        while at > 0 && !text.is_char_boundary(at) {
            at -= 1;
        }

        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_one_based_lines_and_columns() {
        let file = SourceFile::new("t.asl", "ab\ncd\r\nef");
        assert_eq!(file.line_count(), 3);
        assert_eq!(file.position_of(0), LineColumn::new(1, 1));
        assert_eq!(file.position_of(4), LineColumn::new(2, 2));
        assert_eq!(file.position_of(7), LineColumn::new(3, 1));
        assert_eq!(file.position_of(100), LineColumn::new(3, 3));
        assert_eq!(file.line_text(2), "cd");
        assert_eq!(file.line_text(4), "");
        assert_eq!(file.text_of(Span::new(3, 5)), "cd");
    }

    #[test]
    fn columns_count_utf16_units() {
        let file = SourceFile::new("t.asl", "é😀x");
        // é is 2 bytes and 1 unit, 😀 4 bytes and 2 units
        assert_eq!(file.position_of(6), LineColumn::new(1, 4));
    }

    #[test]
    fn spans_join_and_print() {
        let a = Span::new(3, 5);
        assert_eq!(a.to(Span::new(1, 4)), Span::new(1, 5));
        assert_eq!(a.length(), 2);
        assert!(Span::new(4, 4).is_empty());
        assert_eq!(a.to_string(), "[3..5)");
    }
}
