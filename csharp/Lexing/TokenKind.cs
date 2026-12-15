#nullable enable
namespace ASL.Lexing;

/// <summary>Every kind of token the language has.</summary>
/// <remarks>
/// Written out in the same order as the spellings in <see cref="Tokens"/>, which is the single place
/// the language's vocabulary is written down. Transcribing a hundred and eighty entries by hand is a way to
/// introduce a typo that shows up only as one keyword mysteriously lexing as an identifier.
/// </remarks>
public enum TokenKind : byte
{
    /// <summary>end of file.</summary>
    EndOfFile,

    /// <summary>unknown token.</summary>
    Unknown,

    /// <summary>identifier.</summary>
    Identifier,

    /// <summary>integer literal.</summary>
    IntLiteral,

    /// <summary>float literal.</summary>
    FloatLiteral,

    /// <summary>double literal.</summary>
    DoubleLiteral,

    /// <summary>string literal.</summary>
    StringLiteral,

    /// <summary>character literal.</summary>
    CharLiteral,

    /// <summary>element text.</summary>
    TagText,

    /// <summary>interpolated string: <c>$"hp {hp}"</c>, holes and all.</summary>
    InterpolatedString,

    /// <summary>The <c>module</c> keyword.</summary>
    Module,

    /// <summary>The <c>import</c> keyword.</summary>
    Import,

    /// <summary>The <c>class</c> keyword.</summary>
    Class,

    /// <summary>The <c>struct</c> keyword.</summary>
    Struct,

    /// <summary>The <c>interface</c> keyword.</summary>
    Interface,

    /// <summary>The <c>enum</c> keyword.</summary>
    Enum,

    /// <summary>The <c>flags</c> keyword.</summary>
    Flags,

    /// <summary>The <c>extends</c> keyword. (17 is no token: ASLX stores operators by their token's number, and it
    /// was the <c>signal</c> keyword's, which the language no longer has.)</summary>
    Extends = 18,

    /// <summary>The <c>implements</c> keyword.</summary>
    Implements,

    /// <summary>The <c>operator</c> keyword.</summary>
    Operator,

    /// <summary>The <c>implicit</c> keyword.</summary>
    Implicit,

    /// <summary>The <c>explicit</c> keyword.</summary>
    Explicit,

    /// <summary>The <c>public</c> keyword.</summary>
    Public,

    /// <summary>The <c>private</c> keyword.</summary>
    Private,

    /// <summary>The <c>protected</c> keyword.</summary>
    Protected,

    /// <summary>The <c>internal</c> keyword.</summary>
    Internal,

    /// <summary>The <c>static</c> keyword.</summary>
    Static,

    /// <summary>The <c>abstract</c> keyword.</summary>
    Abstract,

    /// <summary>The <c>extern</c> keyword.</summary>
    Extern,

    /// <summary>The <c>virtual</c> keyword.</summary>
    Virtual,

    /// <summary>The <c>override</c> keyword.</summary>
    Override,

    /// <summary>The <c>final</c> keyword.</summary>
    Final,

    /// <summary>The <c>const</c> keyword.</summary>
    Const,

    /// <summary>The <c>ref</c> keyword.</summary>
    Ref,

    /// <summary>The <c>out</c> keyword.</summary>
    Out,

    /// <summary>The <c>if</c> keyword.</summary>
    If,

    /// <summary>The <c>else</c> keyword.</summary>
    Else,

    /// <summary>The <c>for</c> keyword.</summary>
    For,

    /// <summary>The <c>foreach</c> keyword.</summary>
    Foreach,

    /// <summary>The <c>in</c> keyword.</summary>
    In,

    /// <summary>The <c>while</c> keyword.</summary>
    While,

    /// <summary>The <c>do</c> keyword.</summary>
    Do,

    /// <summary>The <c>switch</c> keyword.</summary>
    Switch,

    /// <summary>The <c>case</c> keyword.</summary>
    Case,

    /// <summary>The <c>default</c> keyword.</summary>
    Default,

    /// <summary>The <c>break</c> keyword.</summary>
    Break,

    /// <summary>The <c>continue</c> keyword.</summary>
    Continue,

    /// <summary>The <c>return</c> keyword.</summary>
    Return,

    /// <summary>The <c>yield</c> keyword.</summary>
    Yield,

    /// <summary>The <c>async</c> keyword.</summary>
    Async,

    /// <summary>The <c>await</c> keyword.</summary>
    Await,

    /// <summary>The <c>try</c> keyword.</summary>
    Try,

    /// <summary>The <c>catch</c> keyword.</summary>
    Catch,

    /// <summary>The <c>finally</c> keyword.</summary>
    Finally,

    /// <summary>The <c>throw</c> keyword.</summary>
    Throw,

    /// <summary>The <c>using</c> keyword.</summary>
    Using,

    /// <summary>The <c>self</c> keyword.</summary>
    Self,

    /// <summary>The <c>super</c> keyword.</summary>
    Super,

    /// <summary>The <c>new</c> keyword.</summary>
    New,

    /// <summary>The <c>null</c> keyword.</summary>
    Null,

    /// <summary>The <c>true</c> keyword.</summary>
    True,

    /// <summary>The <c>false</c> keyword.</summary>
    False,

    /// <summary>The <c>is</c> keyword.</summary>
    Is,

    /// <summary>The <c>typeof</c> keyword.</summary>
    Typeof,

    /// <summary>The <c>as</c> keyword.</summary>
    As,

    /// <summary>The <c>let</c> keyword: a local whose type is inferred.</summary>
    Let,

    /// <summary>The <c>any</c> keyword.</summary>
    Any,

    /// <summary>The <c>object</c> keyword: anything, used once it is known what.</summary>
    ObjectKeyword,

    /// <summary>The <c>void</c> keyword.</summary>
    Void,

    /// <summary>The <c>bool</c> keyword.</summary>
    Bool,

    /// <summary>The <c>char</c> keyword.</summary>
    Char,

    /// <summary>The <c>byte</c> keyword.</summary>
    Byte,

    /// <summary>The <c>int</c> keyword.</summary>
    Int,

    /// <summary>The <c>long</c> keyword.</summary>
    Long,

    /// <summary>The <c>float</c> keyword.</summary>
    Float,

    /// <summary>The <c>double</c> keyword.</summary>
    Double,

    /// <summary>The <c>string</c> keyword.</summary>
    String,

    /// <summary>The <c>&lt;&lt;=</c> operator.</summary>
    LessLessEqual,

    /// <summary>The <c>&gt;&gt;=</c> operator.</summary>
    GreaterGreaterEqual,

    /// <summary>The <c>...</c> operator.</summary>
    Ellipsis,

    /// <summary>The <c>??=</c> operator.</summary>
    QuestionQuestionEqual,

    /// <summary>The <c>+=</c> operator.</summary>
    PlusEqual,

    /// <summary>The <c>-=</c> operator.</summary>
    MinusEqual,

    /// <summary>The <c>*=</c> operator.</summary>
    StarEqual,

    /// <summary>The <c>/=</c> operator.</summary>
    SlashEqual,

    /// <summary>The <c>%=</c> operator.</summary>
    PercentEqual,

    /// <summary>The <c>&amp;=</c> operator.</summary>
    AmpersandEqual,

    /// <summary>The <c>|=</c> operator.</summary>
    PipeEqual,

    /// <summary>The <c>^=</c> operator.</summary>
    CaretEqual,

    /// <summary>The <c>++</c> operator.</summary>
    PlusPlus,

    /// <summary>The <c>--</c> operator.</summary>
    MinusMinus,

    /// <summary>The <c>&amp;&amp;</c> operator.</summary>
    AmpersandAmpersand,

    /// <summary>The <c>||</c> operator.</summary>
    PipePipe,

    /// <summary>The <c>==</c> operator.</summary>
    EqualEqual,

    /// <summary>The <c>!=</c> operator.</summary>
    BangEqual,

    /// <summary>The <c>&lt;=</c> operator.</summary>
    LessEqual,

    /// <summary>The <c>&gt;=</c> operator.</summary>
    GreaterEqual,

    /// <summary>The <c>&lt;&lt;</c> operator.</summary>
    LessLess,

    /// <summary>The <c>??</c> operator.</summary>
    QuestionQuestion,

    /// <summary>The <c>::</c> operator.</summary>
    ColonColon,

    /// <summary>The <c>(</c> operator.</summary>
    LeftParen,

    /// <summary>The <c>)</c> operator.</summary>
    RightParen,

    /// <summary>The <c>[</c> operator.</summary>
    LeftBracket,

    /// <summary>The <c>]</c> operator.</summary>
    RightBracket,

    /// <summary>The <c>{</c> operator.</summary>
    LeftBrace,

    /// <summary>The <c>}</c> operator.</summary>
    RightBrace,

    /// <summary>The <c>;</c> operator.</summary>
    Semicolon,

    /// <summary>The <c>,</c> operator.</summary>
    Comma,

    /// <summary>The <c>.</c> operator.</summary>
    Dot,

    /// <summary>The <c>:</c> operator.</summary>
    Colon,

    /// <summary>The <c>?</c> operator.</summary>
    Question,

    /// <summary>The <c>?.</c> operator.</summary>
    QuestionDot,

    /// <summary>The <c>=&gt;</c> arrow.</summary>
    EqualGreater,

    /// <summary>The <c>@</c> operator.</summary>
    At,

    /// <summary>The <c>+</c> operator.</summary>
    Plus,

    /// <summary>The <c>-</c> operator.</summary>
    Minus,

    /// <summary>The <c>*</c> operator.</summary>
    Star,

    /// <summary>The <c>/</c> operator.</summary>
    Slash,

    /// <summary>The <c>%</c> operator.</summary>
    Percent,

    /// <summary>The <c>=</c> operator.</summary>
    Equal,

    /// <summary>The <c>!</c> operator.</summary>
    Bang,

    /// <summary>The <c>&amp;</c> operator.</summary>
    Ampersand,

    /// <summary>The <c>|</c> operator.</summary>
    Pipe,

    /// <summary>The <c>^</c> operator.</summary>
    Caret,

    /// <summary>The <c>~</c> operator.</summary>
    Tilde,

    /// <summary>The <c>&lt;</c> operator.</summary>
    Less,

    /// <summary>The <c>&gt;</c> operator.</summary>
    Greater,

    /// <summary>The <c>&gt;&gt;&gt;=</c> operator: an unsigned right shift, assigned.</summary>
    GreaterGreaterGreaterEqual,

    /// <summary>The <c>&gt;&gt;&gt;</c> operator, an unsigned right shift: three <c>&gt;</c> tokens
    /// the parser joins, never lexed as one (it would swallow the close of nested generics).</summary>
    GreaterGreaterGreater,

    /// <summary>How many kinds there are.</summary>
    Count,
}
