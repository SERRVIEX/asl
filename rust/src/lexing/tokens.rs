//! The static class is a unit struct with associated functions. The keyword table and its index by
//! shape are built once, on first use. `MatchPunctuation` gives its length as an `i32`, in bytes
//! (every punctuation spelling is ASCII).

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::lexing::token_kind::TokenKind;

/// The spellings behind [`TokenKind`].
///
/// Generated alongside the enum from the same table, so the two cannot fall out of step. The
/// punctuation list keeps its declaration order, because the lexer takes the longest match by
/// walking it in order and a shorter operator placed first would shadow every operator starting
/// with it.
pub struct Tokens;

const FIRST_KEYWORD: TokenKind = TokenKind::Module;
const LAST_KEYWORD: TokenKind = TokenKind::String;
const FIRST_PUNCTUATION: TokenKind = TokenKind::LessLessEqual;

static PUNCTUATION_TABLE: &[(TokenKind, &str)] = &[
    (TokenKind::GreaterGreaterGreaterEqual, ">>>="),
    (TokenKind::LessLessEqual, "<<="),
    (TokenKind::GreaterGreaterEqual, ">>="),
    (TokenKind::Ellipsis, "..."),
    (TokenKind::QuestionQuestionEqual, "??="),
    (TokenKind::PlusEqual, "+="),
    (TokenKind::MinusEqual, "-="),
    (TokenKind::StarEqual, "*="),
    (TokenKind::SlashEqual, "/="),
    (TokenKind::PercentEqual, "%="),
    (TokenKind::AmpersandEqual, "&="),
    (TokenKind::PipeEqual, "|="),
    (TokenKind::CaretEqual, "^="),
    (TokenKind::PlusPlus, "++"),
    (TokenKind::MinusMinus, "--"),
    (TokenKind::AmpersandAmpersand, "&&"),
    (TokenKind::PipePipe, "||"),
    (TokenKind::EqualEqual, "=="),
    (TokenKind::EqualGreater, "=>"),
    (TokenKind::BangEqual, "!="),
    (TokenKind::LessEqual, "<="),
    (TokenKind::GreaterEqual, ">="),
    (TokenKind::LessLess, "<<"),
    (TokenKind::QuestionQuestion, "??"),
    (TokenKind::ColonColon, "::"),
    (TokenKind::LeftParen, "("),
    (TokenKind::RightParen, ")"),
    (TokenKind::LeftBracket, "["),
    (TokenKind::RightBracket, "]"),
    (TokenKind::LeftBrace, "{"),
    (TokenKind::RightBrace, "}"),
    (TokenKind::Semicolon, ";"),
    (TokenKind::Comma, ","),
    (TokenKind::Dot, "."),
    (TokenKind::Colon, ":"),
    (TokenKind::QuestionDot, "?."),
    (TokenKind::Question, "?"),
    (TokenKind::At, "@"),
    (TokenKind::Plus, "+"),
    (TokenKind::Minus, "-"),
    (TokenKind::Star, "*"),
    (TokenKind::Slash, "/"),
    (TokenKind::Percent, "%"),
    (TokenKind::Equal, "="),
    (TokenKind::Bang, "!"),
    (TokenKind::Ampersand, "&"),
    (TokenKind::Pipe, "|"),
    (TokenKind::Caret, "^"),
    (TokenKind::Tilde, "~"),
    (TokenKind::Less, "<"),
    (TokenKind::Greater, ">"),
];

static KEYWORDS: &[(&str, TokenKind)] = &[
    ("module", TokenKind::Module),
    ("import", TokenKind::Import),
    ("class", TokenKind::Class),
    ("struct", TokenKind::Struct),
    ("interface", TokenKind::Interface),
    ("enum", TokenKind::Enum),
    ("flags", TokenKind::Flags),
    ("extends", TokenKind::Extends),
    ("implements", TokenKind::Implements),
    ("operator", TokenKind::Operator),
    ("implicit", TokenKind::Implicit),
    ("explicit", TokenKind::Explicit),
    ("public", TokenKind::Public),
    ("private", TokenKind::Private),
    ("protected", TokenKind::Protected),
    ("internal", TokenKind::Internal),
    ("static", TokenKind::Static),
    ("abstract", TokenKind::Abstract),
    ("extern", TokenKind::Extern),
    ("virtual", TokenKind::Virtual),
    ("override", TokenKind::Override),
    ("final", TokenKind::Final),
    ("const", TokenKind::Const),
    ("ref", TokenKind::Ref),
    ("out", TokenKind::Out),
    ("if", TokenKind::If),
    ("else", TokenKind::Else),
    ("for", TokenKind::For),
    ("foreach", TokenKind::Foreach),
    ("in", TokenKind::In),
    ("while", TokenKind::While),
    ("do", TokenKind::Do),
    ("switch", TokenKind::Switch),
    ("case", TokenKind::Case),
    ("default", TokenKind::Default),
    ("break", TokenKind::Break),
    ("continue", TokenKind::Continue),
    ("return", TokenKind::Return),
    ("yield", TokenKind::Yield),
    ("async", TokenKind::Async),
    ("await", TokenKind::Await),
    ("try", TokenKind::Try),
    ("catch", TokenKind::Catch),
    ("finally", TokenKind::Finally),
    ("throw", TokenKind::Throw),
    ("using", TokenKind::Using),
    ("self", TokenKind::Self_),
    ("super", TokenKind::Super),
    ("new", TokenKind::New),
    ("null", TokenKind::Null),
    ("true", TokenKind::True),
    ("false", TokenKind::False),
    ("is", TokenKind::Is),
    ("typeof", TokenKind::Typeof),
    ("as", TokenKind::As),
    ("let", TokenKind::Let),
    ("any", TokenKind::Any),
    ("object", TokenKind::ObjectKeyword),
    ("void", TokenKind::Void),
    ("bool", TokenKind::Bool),
    ("char", TokenKind::Char),
    ("byte", TokenKind::Byte),
    ("int", TokenKind::Int),
    ("long", TokenKind::Long),
    ("float", TokenKind::Float),
    ("double", TokenKind::Double),
    ("string", TokenKind::String),
];

static KEYWORDS_BY_SHAPE: OnceLock<HashMap<i32, Vec<(&'static str, TokenKind)>>> = OnceLock::new();

impl Tokens {
    /// The punctuation spellings, longest-prefix-first within a shared prefix.
    pub fn punctuation() -> &'static [(TokenKind, &'static str)] {
        PUNCTUATION_TABLE
    }

    /// What a diagnostic calls this kind.
    ///
    /// * `kind` - The kind.
    ///
    /// Returns its name.
    pub fn name_of(kind: TokenKind) -> &'static str {
        Tokens::names(kind)
    }

    /// The reserved word an identifier spells, or [`TokenKind::Identifier`].
    ///
    /// * `text` - The identifier's spelling.
    ///
    /// Returns the keyword kind, or Identifier.
    pub fn keyword_kind(text: &str) -> TokenKind {
        // By length and first letter, then compared: no string made for the lookup
        let bytes = text.as_bytes();
        if bytes.is_empty() || bytes.len() > 15 {
            return TokenKind::Identifier;
        }

        let Some(same) = Tokens::keywords_by_shape().get(&(((bytes.len() as i32) << 16) | bytes[0] as i32)) else {
            return TokenKind::Identifier;
        };

        for &(spelling, kind) in same {
            if text == spelling {
                return kind;
            }
        }

        TokenKind::Identifier
    }

    /// Whether a kind is a reserved word.
    pub fn is_keyword(kind: TokenKind) -> bool {
        kind >= FIRST_KEYWORD && kind <= LAST_KEYWORD
    }

    /// Whether a kind is an operator or punctuation.
    pub fn is_punctuation(kind: TokenKind) -> bool {
        kind >= FIRST_PUNCTUATION && kind < TokenKind::Count
    }

    /// Whether a kind carries a literal value.
    pub fn is_literal(kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::IntLiteral | TokenKind::FloatLiteral | TokenKind::DoubleLiteral | TokenKind::StringLiteral | TokenKind::CharLiteral
        )
    }

    /// The longest punctuation token starting here, or a zero length when nothing matches.
    ///
    /// Walks the table in order and takes the first that fits, which is why the table's order is
    /// load-bearing: `<<=` has to be tried before `<<`, and that before `<`.
    ///
    /// * `text` - The remaining source.
    ///
    /// Returns the kind and how many characters it took, or a length of zero.
    pub fn match_punctuation(text: &str) -> (TokenKind, i32) {
        let bytes = text.as_bytes();
        for &(kind, spelling) in PUNCTUATION_TABLE {
            if text.starts_with(spelling) && !(kind == TokenKind::QuestionDot && bytes.len() > 2 && bytes[2].is_ascii_digit()) {
                return (kind, spelling.len() as i32);
            }
        }

        (TokenKind::Unknown, 0)
    }

    fn keywords_by_shape() -> &'static HashMap<i32, Vec<(&'static str, TokenKind)>> {
        KEYWORDS_BY_SHAPE.get_or_init(|| {
            let mut shapes: HashMap<i32, Vec<(&'static str, TokenKind)>> = HashMap::new();
            for &(text, kind) in KEYWORDS {
                let shape = ((text.len() as i32) << 16) | text.as_bytes()[0] as i32;
                shapes.entry(shape).or_default().push((text, kind));
            }

            shapes
        })
    }

    // The C#'s Names array, as a match
    fn names(kind: TokenKind) -> &'static str {
        match kind {
            TokenKind::EndOfFile => "end of file",
            TokenKind::Unknown => "unknown token",
            // No token (it was the `signal` keyword's number), never lexed
            TokenKind::Removed17 => "17",
            TokenKind::Identifier => "identifier",
            TokenKind::IntLiteral => "integer literal",
            TokenKind::FloatLiteral => "float literal",
            TokenKind::DoubleLiteral => "double literal",
            TokenKind::StringLiteral => "string literal",
            TokenKind::InterpolatedString => "interpolated string",
            TokenKind::CharLiteral => "character literal",
            TokenKind::TagText => "element text",
            TokenKind::Module => "module",
            TokenKind::Import => "import",
            TokenKind::Class => "class",
            TokenKind::Struct => "struct",
            TokenKind::Interface => "interface",
            TokenKind::Enum => "enum",
            TokenKind::Flags => "flags",
            TokenKind::Extends => "extends",
            TokenKind::Implements => "implements",
            TokenKind::Operator => "operator",
            TokenKind::Implicit => "implicit",
            TokenKind::Explicit => "explicit",
            TokenKind::Public => "public",
            TokenKind::Private => "private",
            TokenKind::Protected => "protected",
            TokenKind::Internal => "internal",
            TokenKind::Static => "static",
            TokenKind::Abstract => "abstract",
            TokenKind::Extern => "extern",
            TokenKind::Virtual => "virtual",
            TokenKind::Override => "override",
            TokenKind::Final => "final",
            TokenKind::Const => "const",
            TokenKind::Ref => "ref",
            TokenKind::Out => "out",
            TokenKind::If => "if",
            TokenKind::Else => "else",
            TokenKind::For => "for",
            TokenKind::Foreach => "foreach",
            TokenKind::In => "in",
            TokenKind::While => "while",
            TokenKind::Do => "do",
            TokenKind::Switch => "switch",
            TokenKind::Case => "case",
            TokenKind::Default => "default",
            TokenKind::Break => "break",
            TokenKind::Continue => "continue",
            TokenKind::Return => "return",
            TokenKind::Yield => "yield",
            TokenKind::Async => "async",
            TokenKind::Await => "await",
            TokenKind::Try => "try",
            TokenKind::Catch => "catch",
            TokenKind::Finally => "finally",
            TokenKind::Throw => "throw",
            TokenKind::Using => "using",
            TokenKind::Self_ => "self",
            TokenKind::Super => "super",
            TokenKind::New => "new",
            TokenKind::Null => "null",
            TokenKind::True => "true",
            TokenKind::False => "false",
            TokenKind::Is => "is",
            TokenKind::Typeof => "typeof",
            TokenKind::As => "as",
            TokenKind::Let => "let",
            TokenKind::Any => "any",
            TokenKind::ObjectKeyword => "object",
            TokenKind::Void => "void",
            TokenKind::Bool => "bool",
            TokenKind::Char => "char",
            TokenKind::Byte => "byte",
            TokenKind::Int => "int",
            TokenKind::Long => "long",
            TokenKind::Float => "float",
            TokenKind::Double => "double",
            TokenKind::String => "string",
            TokenKind::LessLessEqual => "'<<='",
            TokenKind::GreaterGreaterEqual => "'>>='",
            TokenKind::GreaterGreaterGreaterEqual => "'>>>='",
            TokenKind::GreaterGreaterGreater => "'>>>'",
            TokenKind::Ellipsis => "'...'",
            TokenKind::QuestionQuestionEqual => "'??='",
            TokenKind::PlusEqual => "'+='",
            TokenKind::MinusEqual => "'-='",
            TokenKind::StarEqual => "'*='",
            TokenKind::SlashEqual => "'/='",
            TokenKind::PercentEqual => "'%='",
            TokenKind::AmpersandEqual => "'&='",
            TokenKind::PipeEqual => "'|='",
            TokenKind::CaretEqual => "'^='",
            TokenKind::PlusPlus => "'++'",
            TokenKind::MinusMinus => "'--'",
            TokenKind::AmpersandAmpersand => "'&&'",
            TokenKind::PipePipe => "'||'",
            TokenKind::EqualEqual => "'=='",
            TokenKind::BangEqual => "'!='",
            TokenKind::LessEqual => "'<='",
            TokenKind::GreaterEqual => "'>='",
            TokenKind::LessLess => "'<<'",
            TokenKind::QuestionQuestion => "'??'",
            TokenKind::ColonColon => "'::'",
            TokenKind::LeftParen => "'('",
            TokenKind::RightParen => "')'",
            TokenKind::LeftBracket => "'['",
            TokenKind::RightBracket => "']'",
            TokenKind::LeftBrace => "'{'",
            TokenKind::RightBrace => "'}'",
            TokenKind::Semicolon => "';'",
            TokenKind::Comma => "','",
            TokenKind::Dot => "'.'",
            TokenKind::Colon => "':'",
            TokenKind::Question => "'?'",
            TokenKind::QuestionDot => "'?.'",
            TokenKind::EqualGreater => "'=>'",
            TokenKind::At => "'@'",
            TokenKind::Plus => "'+'",
            TokenKind::Minus => "'-'",
            TokenKind::Star => "'*'",
            TokenKind::Slash => "'/'",
            TokenKind::Percent => "'%'",
            TokenKind::Equal => "'='",
            TokenKind::Bang => "'!'",
            TokenKind::Ampersand => "'&'",
            TokenKind::Pipe => "'|'",
            TokenKind::Caret => "'^'",
            TokenKind::Tilde => "'~'",
            TokenKind::Less => "'<'",
            TokenKind::Greater => "'>'",
            TokenKind::Count => "count",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_keyword_reads_back_and_every_kind_has_a_name() {
        for &(text, kind) in KEYWORDS {
            assert_eq!(Tokens::keyword_kind(text), kind);
            assert!(Tokens::is_keyword(kind));
            assert_eq!(Tokens::name_of(kind), text);
        }

        assert_eq!(Tokens::keyword_kind("classy"), TokenKind::Identifier);
        assert_eq!(Tokens::keyword_kind(""), TokenKind::Identifier);
        for &kind in TokenKind::ALL {
            assert!(!Tokens::name_of(kind).is_empty());
        }
    }

    #[test]
    fn signal_is_a_name_and_the_numbers_after_it_stay() {
        // ASLX stores operators by their token's number: `signal` went, its 17 stays unused.
        assert_eq!(Tokens::keyword_kind("signal"), TokenKind::Identifier);
        assert_eq!(TokenKind::Removed17 as u8, 17);
        assert_eq!(TokenKind::Extends as u8, 18);
    }

    #[test]
    fn punctuation_takes_the_first_that_fits() {
        assert_eq!(Tokens::match_punctuation("<<=x"), (TokenKind::LessLessEqual, 3));
        assert_eq!(Tokens::match_punctuation("?.5"), (TokenKind::Question, 1));
        assert_eq!(Tokens::match_punctuation("?.a"), (TokenKind::QuestionDot, 2));
        assert_eq!(Tokens::match_punctuation("#"), (TokenKind::Unknown, 0));
        for &(kind, _) in Tokens::punctuation() {
            assert!(Tokens::is_punctuation(kind));
        }
    }
}
