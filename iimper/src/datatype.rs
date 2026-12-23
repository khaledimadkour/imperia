use crate::token::Token;

/// Represents a data type in the interpreter, which can be a primitive type, array, tuple, named type, function type, or self type.
#[derive(PartialEq, Clone, Debug)]
pub enum DataType {
    Primitive(Token, PrimitiveDataType),
    Array(Token, Box<DataType>),
    Tuple(Token, Vec<DataType>),
    Named(Token, Path, Vec<DataType>),
    Function(Token, Vec<DataType>, Option<Box<DataType>>),
    SelfType(Token),
}

impl DataType {
    pub fn get_token(&self) -> &Token {
        match self {
            DataType::Primitive(token, _) => token,
            DataType::Array(token, _) => token,
            DataType::Tuple(token, _) => token,
            DataType::Named(token, _, _) => token,
            DataType::Function(token, _, _) => token,
            DataType::SelfType(token) => token,
        }
    }
}

/// Represents a primitive data type in the interpreter, such as string, integer, float, boolean, etc.
#[derive(PartialEq, Clone, Debug)]
pub enum PrimitiveDataType {
    Str,
    Int,
    Int64,
    Float,
    Float64,
    Bool,
    Void,
    Char,
    Foreign,
    Value,
}

/// Represents a path in the type system, consisting of segments that can be used to refer to types or modules.
#[derive(PartialEq, Clone, Debug)]
pub struct Path {
    pub segments: Vec<Token>,
}

impl Path {
    pub fn dotted(&self) -> String {
        dotted(&self.segments)
    }

    pub fn slashed(&self) -> String {
        slashed(&self.segments)
    }
}

/// Joins path segments with `.` for display and symbol keys.
pub fn dotted(segments: &[Token]) -> String {
    join(segments, ".")
}

/// Joins path segments with `/` for module file lookup.
pub fn slashed(segments: &[Token]) -> String {
    join(segments, "/")
}

fn join(segments: &[Token], separator: &str) -> String {
    segments
        .iter()
        .map(Token::lexeme)
        .collect::<Vec<_>>()
        .join(separator)
}
