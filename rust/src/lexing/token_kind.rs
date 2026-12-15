//! `Self` is not a name Rust allows for a member, so the `self` keyword's kind is `Self_` (its
//! `name()` is still "Self").

crate::asl_named_enum! {
    /// Every kind of token the language has.
    ///
    /// Written out in the same order as the spellings in [`Tokens`](crate::lexing::tokens::Tokens), which is the single place
    /// the language's vocabulary is written down. Transcribing a hundred and eighty entries by hand is a way to
    /// introduce a typo that shows up only as one keyword mysteriously lexing as an identifier.
    pub enum TokenKind: u8 {

        /// end of file.
        EndOfFile,

        /// unknown token.
        Unknown,

        /// identifier.
        Identifier,

        /// integer literal.
        IntLiteral,

        /// float literal.
        FloatLiteral,

        /// double literal.
        DoubleLiteral,

        /// string literal.
        StringLiteral,

        /// character literal.
        CharLiteral,

        /// element text.
        TagText,

        /// interpolated string: `$"hp {hp}"`, holes and all.
        InterpolatedString,

        /// The `module` keyword.
        Module,

        /// The `import` keyword.
        Import,

        /// The `class` keyword.
        Class,

        /// The `struct` keyword.
        Struct,

        /// The `interface` keyword.
        Interface,

        /// The `enum` keyword.
        Enum,

        /// The `flags` keyword.
        Flags,

        /// No token: 17 was the `signal` keyword's, which the language no longer has. Kept as a member so the kinds after
        /// it keep their numbers (ASLX stores operators by their token's number); named "17", as C# prints a number its
        /// enum has no name for.
        Removed17 as "17",

        /// The `extends` keyword.
        Extends,

        /// The `implements` keyword.
        Implements,

        /// The `operator` keyword.
        Operator,

        /// The `implicit` keyword.
        Implicit,

        /// The `explicit` keyword.
        Explicit,

        /// The `public` keyword.
        Public,

        /// The `private` keyword.
        Private,

        /// The `protected` keyword.
        Protected,

        /// The `internal` keyword.
        Internal,

        /// The `static` keyword.
        Static,

        /// The `abstract` keyword.
        Abstract,

        /// The `extern` keyword.
        Extern,

        /// The `virtual` keyword.
        Virtual,

        /// The `override` keyword.
        Override,

        /// The `final` keyword.
        Final,

        /// The `const` keyword.
        Const,

        /// The `ref` keyword.
        Ref,

        /// The `out` keyword.
        Out,

        /// The `if` keyword.
        If,

        /// The `else` keyword.
        Else,

        /// The `for` keyword.
        For,

        /// The `foreach` keyword.
        Foreach,

        /// The `in` keyword.
        In,

        /// The `while` keyword.
        While,

        /// The `do` keyword.
        Do,

        /// The `switch` keyword.
        Switch,

        /// The `case` keyword.
        Case,

        /// The `default` keyword.
        Default,

        /// The `break` keyword.
        Break,

        /// The `continue` keyword.
        Continue,

        /// The `return` keyword.
        Return,

        /// The `yield` keyword.
        Yield,

        /// The `async` keyword.
        Async,

        /// The `await` keyword.
        Await,

        /// The `try` keyword.
        Try,

        /// The `catch` keyword.
        Catch,

        /// The `finally` keyword.
        Finally,

        /// The `throw` keyword.
        Throw,

        /// The `using` keyword.
        Using,

        /// The `self` keyword.
        Self_ as "Self",

        /// The `super` keyword.
        Super,

        /// The `new` keyword.
        New,

        /// The `null` keyword.
        Null,

        /// The `true` keyword.
        True,

        /// The `false` keyword.
        False,

        /// The `is` keyword.
        Is,

        /// The `typeof` keyword.
        Typeof,

        /// The `as` keyword.
        As,

        /// The `let` keyword: a local whose type is inferred.
        Let,

        /// The `any` keyword.
        Any,

        /// The `object` keyword: anything, used once it is known what.
        ObjectKeyword,

        /// The `void` keyword.
        Void,

        /// The `bool` keyword.
        Bool,

        /// The `char` keyword.
        Char,

        /// The `byte` keyword.
        Byte,

        /// The `int` keyword.
        Int,

        /// The `long` keyword.
        Long,

        /// The `float` keyword.
        Float,

        /// The `double` keyword.
        Double,

        /// The `string` keyword.
        String,

        /// The `<<=` operator.
        LessLessEqual,

        /// The `>>=` operator.
        GreaterGreaterEqual,

        /// The `...` operator.
        Ellipsis,

        /// The `??=` operator.
        QuestionQuestionEqual,

        /// The `+=` operator.
        PlusEqual,

        /// The `-=` operator.
        MinusEqual,

        /// The `*=` operator.
        StarEqual,

        /// The `/=` operator.
        SlashEqual,

        /// The `%=` operator.
        PercentEqual,

        /// The `&=` operator.
        AmpersandEqual,

        /// The `|=` operator.
        PipeEqual,

        /// The `^=` operator.
        CaretEqual,

        /// The `++` operator.
        PlusPlus,

        /// The `--` operator.
        MinusMinus,

        /// The `&&` operator.
        AmpersandAmpersand,

        /// The `||` operator.
        PipePipe,

        /// The `==` operator.
        EqualEqual,

        /// The `!=` operator.
        BangEqual,

        /// The `<=` operator.
        LessEqual,

        /// The `>=` operator.
        GreaterEqual,

        /// The `<<` operator.
        LessLess,

        /// The `??` operator.
        QuestionQuestion,

        /// The `::` operator.
        ColonColon,

        /// The `(` operator.
        LeftParen,

        /// The `)` operator.
        RightParen,

        /// The `[` operator.
        LeftBracket,

        /// The `]` operator.
        RightBracket,

        /// The `{` operator.
        LeftBrace,

        /// The `}` operator.
        RightBrace,

        /// The `;` operator.
        Semicolon,

        /// The `,` operator.
        Comma,

        /// The `.` operator.
        Dot,

        /// The `:` operator.
        Colon,

        /// The `?` operator.
        Question,

        /// The `?.` operator.
        QuestionDot,

        /// The `=>` arrow.
        EqualGreater,

        /// The `@` operator.
        At,

        /// The `+` operator.
        Plus,

        /// The `-` operator.
        Minus,

        /// The `*` operator.
        Star,

        /// The `/` operator.
        Slash,

        /// The `%` operator.
        Percent,

        /// The `=` operator.
        Equal,

        /// The `!` operator.
        Bang,

        /// The `&` operator.
        Ampersand,

        /// The `|` operator.
        Pipe,

        /// The `^` operator.
        Caret,

        /// The `~` operator.
        Tilde,

        /// The `<` operator.
        Less,

        /// The `>` operator.
        Greater,

        /// The `>>>=` operator: an unsigned right shift, assigned.
        GreaterGreaterGreaterEqual,

        /// The `>>>` operator, an unsigned right shift: three `>` tokens
        /// the parser joins, never lexed as one (it would swallow the close of nested generics).
        GreaterGreaterGreater,

        /// How many kinds there are.
        Count,
    }
}
