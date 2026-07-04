use crate::token_type::TokenType;

/// A Token is the set of lexical tokens that are in the Imperia programming language 
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    token_type: TokenType,
    lexeme:     String,
    literal:    Option<Object>,
    line:       u32
}

impl Token {
    pub fn new(token_type: TokenType, lexeme: String, literal: Option<Object>, line: u32) -> Self {
        Self {
            token_type,
            lexeme,
            literal,
            line,
        }
    }

    pub fn token_type(&self) -> TokenType {
        self.token_type
    }

    pub fn line(&self) -> u32 {
        self.line
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} {} {:?}", self.token_type, self.lexeme, self.literal)
    }
}

/// Datatype for all primitive datatypes, similar to Java's Object
#[derive(Debug, PartialEq, Clone)]
pub enum Object {
    String(String),
    Char(char),
    Integer(i64),
    Float(ordered_float::OrderedFloat<f64>),
    Boolean(bool),
    Void,
} 

impl std::fmt::Display for Object {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Object::String(s)  => write!(f, "{}", s),
            Object::Char(c)    => write!(f, "{}", c),
            Object::Integer(i) => write!(f, "{}", i),
            Object::Float(fl)  => write!(f, "{}", fl),
            Object::Boolean(b) => write!(f, "{}", b),
            Object::Void       => write!(f, "Void"),
        }
    }
}