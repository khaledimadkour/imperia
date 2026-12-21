use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use crate::{callable::CallableObject, class::NativeInstance, token_type::TokenType};

/// A Token is the set of lexical tokens that are in the Imperia programming language
#[derive(Debug, Clone)]
pub struct Token {
    token_type: TokenType,
    lexeme: String,
    literal: Option<Object>,
    line: u32,
    column: u32,
    offset: usize,
    length: usize,
    source: Option<Arc<SourceFile>>,
}

impl Token {
    pub fn new(token_type: TokenType, lexeme: String, literal: Option<Object>, line: u32) -> Self {
        let length = lexeme.len();
        Self {
            token_type,
            lexeme,
            literal,
            line,
            column: 0,
            offset: 0,
            length,
            source: None,
        }
    }

    /// Constructs a token with a UTF-8 byte offset and length.
    pub fn with_span(
        token_type: TokenType,
        lexeme: String,
        literal: Option<Object>,
        line: u32,
        column: u32,
        offset: usize,
        length: usize,
    ) -> Self {
        Self {
            token_type,
            lexeme,
            literal,
            line,
            column,
            offset,
            length,
            source: None,
        }
    }

    pub fn with_source(mut self, source: Arc<SourceFile>) -> Self {
        self.source = Some(source);
        self
    }

    pub fn source(&self) -> Option<&Arc<SourceFile>> {
        self.source.as_ref()
    }

    pub fn token_type(&self) -> TokenType {
        self.token_type
    }

    pub fn lexeme(&self) -> &str {
        &self.lexeme
    }

    pub fn literal(&self) -> &Option<Object> {
        &self.literal
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn column(&self) -> u32 {
        self.column
    }

    /// Returns the token's UTF-8 byte offset within its source.
    #[allow(dead_code)]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the token's UTF-8 byte length.
    pub fn length(&self) -> usize {
        self.length
    }
}

impl PartialEq for Token {
    fn eq(&self, other: &Self) -> bool {
        self.token_type == other.token_type
            && self.lexeme == other.lexeme
            && self.literal == other.literal
            && self.line == other.line
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:?} {} {:?}",
            self.token_type, self.lexeme, self.literal
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDef {
    pub name: String,
    pub variants: HashMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumValue {
    pub enum_name: String,
    pub variant: String,
    pub fields: Vec<Object>,
}

/// Datatype for all primitive datatypes, similar to Java's Object
#[derive(Debug, PartialEq, Clone)]
pub enum Object {
    String(String),
    Char(char),
    Integer(i64),
    Float(ordered_float::OrderedFloat<f64>),
    Boolean(bool),
    Array(Rc<RefCell<Vec<Object>>>),
    Tuple(Rc<RefCell<Vec<Object>>>),
    Callable(CallableObject),
    Instance(Box<NativeInstance>),
    EnumType(Rc<EnumDef>),
    EnumConstructor(Rc<EnumDef>, String),
    EnumValue(Rc<EnumValue>),
    Void,
}

impl std::fmt::Display for Object {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Object::String(s) => write!(f, "{}", s),
            Object::Char(c) => write!(f, "{}", c),
            Object::Integer(i) => write!(f, "{}", i),
            Object::Float(fl) => write!(f, "{}", fl),
            Object::Boolean(b) => write!(f, "{}", b),
            Object::Array(a) => {
                let values: Vec<String> = a.borrow().iter().map(|v| v.to_string()).collect();
                write!(f, "[{}]", values.join(", "))
            }
            Object::Tuple(t) => {
                let values: Vec<String> = t.borrow().iter().map(|v| v.to_string()).collect();
                if values.len() == 1 {
                    write!(f, "({},)", values[0])
                } else {
                    write!(f, "({})", values.join(", "))
                }
            }
            Object::Callable(c) => write!(f, "{:?}", c),
            Object::Instance(i) => write!(f, "{:?}", i),
            Object::EnumType(e) => write!(f, "{}", e.name),
            Object::EnumConstructor(e, variant) => write!(f, "{}.{}", e.name, variant),
            Object::EnumValue(v) => {
                if v.fields.is_empty() {
                    write!(f, "{}.{}", v.enum_name, v.variant)
                } else {
                    let values: Vec<String> = v.fields.iter().map(|v| v.to_string()).collect();
                    write!(f, "{}.{}({})", v.enum_name, v.variant, values.join(", "))
                }
            }
            Object::Void => write!(f, "Void"),
        }
    }
}

impl From<String> for Object {
    fn from(value: String) -> Self {
        Object::String(value)
    }
}

impl From<char> for Object {
    fn from(value: char) -> Self {
        Object::Char(value)
    }
}

impl From<i64> for Object {
    fn from(value: i64) -> Self {
        Object::Integer(value)
    }
}

impl From<ordered_float::OrderedFloat<f64>> for Object {
    fn from(value: ordered_float::OrderedFloat<f64>) -> Self {
        Object::Float(value)
    }
}

impl From<bool> for Object {
    fn from(value: bool) -> Self {
        Object::Boolean(value)
    }
}

impl From<()> for Object {
    fn from(_: ()) -> Self {
        Object::Void
    }
}

impl Object {
    pub fn array(elements: Vec<Object>) -> Self {
        Object::Array(Rc::new(RefCell::new(elements)))
    }

    pub fn tuple(elements: Vec<Object>) -> Self {
        Object::Tuple(Rc::new(RefCell::new(elements)))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
        }
    }
}

#[cfg(test)]
#[path = "tests/token.rs"]
mod tests;
