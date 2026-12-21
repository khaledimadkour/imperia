use std::{collections::HashMap, sync::OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    // Single-character tokens
    LeftParen,    // (
    RightParen,   // )
    LeftBracket,  // [
    RightBracket, // ]
    LeftBrace,    // {
    RightBrace,   // }
    Comma,        // ,
    Semicolon,    // ;
    Colon,        // :
    Question,     // ?

    // One or two character tokens
    Dot,            // .
    DotDot,         // ..
    Bang,           // !
    BangEqual,      // !=
    Equal,          // =
    EqualEqual,     // ==
    Plus,           // +
    PlusEqual,      // +=
    Minus,          // -
    MinusEqual,     // -=
    Slash,          // /
    SlashEqual,     // /=
    Percent,        // %
    PercentEqual,   // %=
    Ampersand,      // &
    AmpersandEqual, // &=
    Pipe,           // |
    PipeEqual,      // |=
    Caret,          // ^
    CaretEqual,     // ^=

    // One to three character tokens
    Greater,             // >
    GreaterEqual,        // >=
    GreaterGreater,      // >>
    GreaterGreaterEqual, // >>=
    Lesser,              // <
    LesserEqual,         // <=
    LesserLesser,        // <<
    LesserLesserEqual,   // <<=
    Star,                // *
    StarEqual,           // *=
    StarStar,            // **
    StarStarEqual,       // **=

    // Literals
    Identifier, // main
    String,     // "apples"
    Integer,    // 91
    Char,       // 'k'
    Float,      // 3.14

    // Keywords
    Program,
    Library,
    Or,
    And,
    Not,
    If,
    Else,
    Str,
    CharTerm, // Char (the type keyword, not the literal)
    Int,
    Int64,
    FloatTerm, // Float (the type keyword, not the literal)
    Float64,
    Bool,
    Null,
    Void,
    ForeignTerm,
    ValueTerm,
    Let,
    Const,
    Proclaim,
    Case,
    When,
    Otherwise,
    For,
    While,
    In,
    Do,
    Try,
    Catch,
    Return,
    Break,
    Continue,
    Public,
    Private,
    Invoke,
    As,
    Func,
    Pure,
    Impure,
    Class,
    Trait,
    Enum,
    Struct,
    True,
    False,
    SelfTerm,
    Alias,
    Raise,
    Underscore,

    TemplateStart,
    TemplateText,
    TemplateEnd,
    InterpolationStart,
    InterpolationEnd,

    // Special Tokens
    Eof,
}

fn keywords() -> &'static HashMap<&'static str, TokenType> {
    static KEYWORDS: OnceLock<HashMap<&'static str, TokenType>> = OnceLock::new();
    KEYWORDS.get_or_init(|| {
        HashMap::from([
            ("Program", TokenType::Program),
            ("Library", TokenType::Library),
            ("Or", TokenType::Or),
            ("And", TokenType::And),
            ("Not", TokenType::Not),
            ("If", TokenType::If),
            ("Else", TokenType::Else),
            ("Str", TokenType::Str),
            ("Int", TokenType::Int),
            ("Int64", TokenType::Int64),
            ("Float", TokenType::FloatTerm),
            ("Float64", TokenType::Float64),
            ("Bool", TokenType::Bool),
            ("Void", TokenType::Void),
            ("Foreign", TokenType::ForeignTerm),
            ("Value", TokenType::ValueTerm),
            ("Const", TokenType::Const),
            ("Proclaim", TokenType::Proclaim),
            ("Case", TokenType::Case),
            ("When", TokenType::When),
            ("Otherwise", TokenType::Otherwise),
            ("For", TokenType::For),
            ("While", TokenType::While),
            ("In", TokenType::In),
            ("Do", TokenType::Do),
            ("Try", TokenType::Try),
            ("Catch", TokenType::Catch),
            ("Return", TokenType::Return),
            ("Break", TokenType::Break),
            ("Continue", TokenType::Continue),
            ("Public", TokenType::Public),
            ("Private", TokenType::Private),
            ("Invoke", TokenType::Invoke),
            ("As", TokenType::As),
            ("Func", TokenType::Func),
            ("Pure", TokenType::Pure),
            ("Impure", TokenType::Impure),
            ("Class", TokenType::Class),
            ("Trait", TokenType::Trait),
            ("Enum", TokenType::Enum),
            ("Struct", TokenType::Struct),
            ("True", TokenType::True),
            ("False", TokenType::False),
            ("Null", TokenType::Null),
            ("Char", TokenType::CharTerm),
            ("Let", TokenType::Let),
            ("Self", TokenType::SelfTerm),
            ("Alias", TokenType::Alias),
            ("Raise", TokenType::Raise),
            ("_", TokenType::Underscore),
        ])
    })
}

pub fn get_keyword(keyword: &str) -> Option<TokenType> {
    keywords().get(keyword).copied()
}
