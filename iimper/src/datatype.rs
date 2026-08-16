use crate::token::Token;

#[derive(PartialEq, Clone, Debug)]
pub enum DataType {
    Primitive(PrimitiveDataType),
    Array(Box<DataType>),
    Tuple(Vec<DataType>),
    Named(Path, Vec<DataType>),
    Function(Vec<DataType>, Option<Box<DataType>>),
    SelfType,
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