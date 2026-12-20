use crate::token::{Object, Token};

#[derive(Debug)]
pub enum Error {
    Runtime(Box<RuntimeError>),
    Parse(ParseError),
    Type(Box<TypeError>),
    ReturnSignal(Box<Object>),
    ContinueSignal,
    BreakSignal,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Runtime(_) => formatter.write_str("RuntimeError"),
            Error::Parse(_) => formatter.write_str("ParseError"),
            Error::Type(_) => formatter.write_str("TypeError"),
            Error::ReturnSignal(_) | Error::ContinueSignal | Error::BreakSignal => Ok(()),
        }
    }
}

#[derive(Debug)]
pub struct RuntimeError {
    pub name: Token,
    pub message: String,
    pub payload: Option<Object>,
}
impl RuntimeError {
    pub fn new(name: Token, message: &str) -> Self {
        Self {
            name,
            message: message.to_string(),
            payload: None,
        }
    }
    pub fn raise(name: Token, message: &str, payload: Object) -> Self {
        Self {
            name,
            message: message.to_string(),
            payload: Some(payload),
        }
    }
}

#[derive(Debug)]
pub struct ParseError {}

#[derive(Debug)]
pub struct TypeError {
    pub name: Token,
    pub message: String,
}
impl TypeError {
    pub fn new(name: Token, message: &str) -> Self {
        Self {
            name,
            message: message.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AssignError {
    NotFound,
    Constant,
}
