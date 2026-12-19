use crate::token::Token;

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
            DataType::Primitive(token, _)    => token,
            DataType::Array    (token, _)    => token,
            DataType::Tuple    (token, _)    => token,
            DataType::Named    (token, _, _) => token,
            DataType::Function (token, _, _) => token,
            DataType::SelfType (token)       => token,
        }
    }
}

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
}

#[derive(PartialEq, Clone, Debug)]
pub struct Path {
    pub segments: Vec<Token>,
}