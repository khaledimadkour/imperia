use std::sync::Arc;

use crate::token::{Object, SourceFile, Token};

/// Represents the location of an error in the source code, including line, column, length, and optional source file.
#[derive(Debug)]
pub struct ErrorLocation {
    pub(crate) line: u32,
    pub(crate) column: u32,
    pub(crate) length: usize,
    pub(crate) source: Option<Arc<SourceFile>>,
}

impl From<Token> for ErrorLocation {
    fn from(token: Token) -> Self {
        Self {
            line: token.line(),
            column: token.column(),
            length: token.length(),
            source: token.source().cloned(),
        }
    }
}

#[derive(Debug)]
pub enum Diagnostic {
    Runtime(RuntimeError),
    Parse(ParseError),
    Type(TypeError),
}

#[derive(Debug)]
pub enum ControlFlowSignal {
    Return(Object),
    Continue,
    Break,
}

#[derive(Debug)]
pub enum ExecOutcome {
    Diagnostic(Diagnostic),
    ControlFlow(ControlFlowSignal),
}

impl From<Diagnostic> for ExecOutcome {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Diagnostic(diagnostic)
    }
}

impl From<RuntimeError> for ExecOutcome {
    fn from(error: RuntimeError) -> Self {
        Self::Diagnostic(Diagnostic::Runtime(error))
    }
}

impl From<TypeError> for ExecOutcome {
    fn from(error: TypeError) -> Self {
        Self::Diagnostic(Diagnostic::Type(error))
    }
}

impl From<ParseError> for ExecOutcome {
    fn from(error: ParseError) -> Self {
        Self::Diagnostic(Diagnostic::Parse(error))
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RuntimeError {}

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(token) = &self.token {
            write!(
                formatter,
                "{} at {}:{}",
                self.message,
                token.line(),
                token.column()
            )
        } else {
            formatter.write_str(&self.message)
        }
    }
}

impl std::error::Error for ParseError {}

impl std::fmt::Display for TypeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TypeError {}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Runtime(error) => error.fmt(formatter),
            Self::Parse(error) => error.fmt(formatter),
            Self::Type(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Diagnostic {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Runtime(error) => Some(error),
            Self::Parse(error) => Some(error),
            Self::Type(error) => Some(error),
        }
    }
}

/// Represents a runtime error that occurs during the execution of the interpreter, including its location, message, and optional payload.
#[derive(Debug)]
pub struct RuntimeError {
    pub name: ErrorLocation,
    pub message: String,
    pub payload: Option<Box<Object>>,
}

impl RuntimeError {
    pub fn new(name: Token, message: &str) -> Self {
        Self {
            name: name.into(),
            message: message.to_string(),
            payload: None,
        }
    }

    pub fn raise(name: Token, message: &str, payload: Object) -> Self {
        Self {
            name: name.into(),
            message: message.to_string(),
            payload: Some(Box::new(payload)),
        }
    }
}

/// Represents a parse error that occurs during the parsing phase of the interpreter, including the token where the error occurred and an error message.
#[derive(Debug)]
pub struct ParseError {
    pub token: Option<Token>,
    pub message: String,
}

impl ParseError {
    pub fn new(token: Option<Token>, message: impl Into<String>) -> Self {
        Self {
            token,
            message: message.into(),
        }
    }
}

/// Represents a type error that occurs during type checking in the interpreter, including its location and an error message.
#[derive(Debug)]
pub struct TypeError {
    pub name: ErrorLocation,
    pub message: String,
}

impl TypeError {
    pub fn new(name: Token, message: &str) -> Self {
        Self {
            name: name.into(),
            message: message.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AssignError {
    NotFound,
    Constant,
}
