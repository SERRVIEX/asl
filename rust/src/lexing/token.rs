use std::fmt;

use crate::lexing::token_kind::TokenKind;
use crate::source::{SourceFile, Span};

/// One token: what it is, where it is, and whether a line broke before it.
///
/// The spelling is not copied. It lives in the source file, which the compiler holds for the whole
/// run, so a token stores a span and reads through it on the rare occasions the text is wanted —
/// identifiers and literals, and nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Token {
    /// What kind of token it is.
    pub kind: TokenKind,

    /// Where it sits in the file.
    pub span: Span,

    /// Whether a line terminator sits between this token and the one before it. The parser needs it to
    /// report a missing semicolon at the end of the line that lacked one, rather than in front of
    /// whatever happened to come next.
    pub starts_line: bool,
}

impl Token {
    /// Creates a token.
    pub const fn new(kind: TokenKind, span: Span, starts_line: bool) -> Token {
        Token { kind, span, starts_line }
    }

    /// The token's text.
    ///
    /// * `file` - The file it came from.
    ///
    /// Returns the spelling.
    pub fn text_in<'f>(&self, file: &'f SourceFile) -> &'f str {
        file.text_of(self.span)
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind, self.span)
    }
}
