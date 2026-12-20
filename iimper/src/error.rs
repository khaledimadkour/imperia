use crate::token::{Object, Token};

#[derive(Debug)]
pub enum Error {
    RuntimeError(RuntimeError),
    ParseError(ParseError),
    TypeError(TypeError),
    ReturnSignal(Object),
    ContinueSignal,
    BreakSignal,
}

impl Error {
    pub fn to_string(&self) -> String {
        match self {
            Error::RuntimeError(_runtime_error) => format!("RuntimeError"),
            Error::ParseError(_parse_error) => format!("ParseError"),
            Error::TypeError(_type_error) => format!("TypeError"),
            Error::ReturnSignal(_) | Error::ContinueSignal | Error::BreakSignal => format!(""),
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