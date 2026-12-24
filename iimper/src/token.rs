use std::{
    any::Any,
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use ordered_float::OrderedFloat;

use crate::{
    Interpreter,
    callable::CallableObject,
    class::{NativeClass, NativeInstance},
    datatype::{DataType, Path as TypePath, PrimitiveDataType},
    error::ExecOutcome,
    interner::Symbol,
    token_type::TokenType,
};

/// A Token is the set of lexical tokens that are in the Imperia programming language
#[derive(Debug, Clone)]
pub struct Token {
    token_type: TokenType,
    lexeme: Rc<str>,
    literal: Option<Object>,
    line: u32,
    column: u32,
    offset: usize,
    length: usize,
    source: Option<Arc<SourceFile>>,
    symbol: Option<Symbol>,
}

impl Token {
    pub fn new(token_type: TokenType, lexeme: String, literal: Option<Object>, line: u32) -> Self {
        let length = lexeme.len();
        Self {
            token_type,
            lexeme: Rc::from(lexeme),
            literal,
            line,
            column: 0,
            offset: 0,
            length,
            source: None,
            symbol: None,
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
            lexeme: Rc::from(lexeme),
            literal,
            line,
            column,
            offset,
            length,
            source: None,
            symbol: None,
        }
    }

    /// Builds a synthetic identifier token with no source span.
    pub fn identifier(name: impl Into<String>) -> Self {
        Self::new(TokenType::Identifier, name.into(), None, 0)
    }

    /// Sets the interned symbol for this token.
    pub(crate) fn with_symbol(mut self, symbol: Symbol) -> Self {
        self.symbol = Some(symbol);
        self
    }

    /// Sets the source file for this token.
    pub fn with_source(mut self, source: Arc<SourceFile>) -> Self {
        self.source = Some(source);
        self
    }

    // Getters for the Token fields
    #[allow(dead_code)]
    pub fn offset(&self)     -> usize                    { self.offset          }
    pub fn token_type(&self) -> TokenType                { self.token_type      }
    pub fn lexeme(&self)     -> &str                     { &self.lexeme         }
    pub fn literal(&self)    -> &Option<Object>          { &self.literal        }
    pub fn line(&self)       -> u32                      { self.line            }
    pub fn column(&self)     -> u32                      { self.column          }
    pub fn length(&self)     -> usize                    { self.length          }
    pub fn source(&self)     -> Option<&Arc<SourceFile>> { self.source.as_ref() }
    pub fn symbol(&self)     -> Option<Symbol>           { self.symbol          }

    /// Returns the interned symbol for this token, panicking if it is not set.
    pub fn interned_symbol(&self) -> Symbol {
        self.symbol().expect("token must have an interned symbol")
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

#[derive(Clone)]
pub struct ForeignValue {
    value: Rc<dyn Any>,
}

impl ForeignValue {
    /// Stores a handle whose payload remains alive while any `ForeignValue`
    /// clone is reachable from an `Object`.
    pub fn new<T: Any>(value: T) -> Self {
        Self {
            value: Rc::new(value),
        }
    }

    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.value.downcast_ref()
    }

    /// Returns a stable identity for the shared foreign payload.
    pub(crate) fn identity(&self) -> usize {
        Rc::as_ptr(&self.value) as *const () as usize
    }
}

impl std::fmt::Debug for ForeignValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("<foreign>")
    }
}

impl PartialEq for ForeignValue {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.value, &other.value)
    }
}

/// Runtime value representation shared by the tree-walker and future backends.
///
/// Equality is value-based for primitives and enums, structural for arrays and
/// tuples, identity-based for instances and foreign handles, and always false
/// for callables.
#[derive(Debug, Clone)]
pub enum Object {
    String(String),
    Char(char),
    Integer(i64),
    Float(ordered_float::OrderedFloat<f64>),
    Boolean(bool),
    Array(Rc<RefCell<Vec<Object>>>),
    Tuple(Rc<RefCell<Vec<Object>>>),
    Map(Rc<RefCell<Vec<(Object, Object)>>>),
    Callable(CallableObject),
    Instance(Box<NativeInstance>),
    EnumType(Rc<EnumDef>),
    EnumConstructor(Rc<EnumDef>, String),
    EnumValue(Rc<EnumValue>),
    Foreign(ForeignValue),
    Void,
}

impl PartialEq for Object {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::String(left), Self::String(right)) => left == right,
            (Self::Char(left), Self::Char(right)) => left == right,
            (Self::Integer(left), Self::Integer(right)) => left == right,
            (Self::Float(left), Self::Float(right)) => left == right,
            (Self::Boolean(left), Self::Boolean(right)) => left == right,
            (Self::Array(left), Self::Array(right)) => *left.borrow() == *right.borrow(),
            (Self::Tuple(left), Self::Tuple(right)) => *left.borrow() == *right.borrow(),
            (Self::Map(left), Self::Map(right)) => {
                let left = left.borrow();
                let right = right.borrow();
                left.len() == right.len()
                    && left.iter().all(|(left_key, left_value)| {
                        right.iter().any(|(right_key, right_value)| {
                            left_key == right_key && left_value == right_value
                        })
                    })
            }
            (Self::Callable(_), Self::Callable(_)) => false,
            (Self::Instance(left), Self::Instance(right)) => left == right,
            (Self::EnumType(left), Self::EnumType(right)) => left == right,
            (
                Self::EnumConstructor(left_def, left_variant),
                Self::EnumConstructor(right_def, right_variant),
            ) => left_def == right_def && left_variant == right_variant,
            (Self::EnumValue(left), Self::EnumValue(right)) => left == right,
            (Self::Foreign(left), Self::Foreign(right)) => left == right,
            (Self::Void, Self::Void) => true,
            _ => false,
        }
    }
}

pub(crate) trait CastContext {
    fn alias(&self, name: &str) -> Option<(Vec<String>, DataType)>;
    fn lookup_named(&self, path: &TypePath) -> Result<Object, ExecOutcome>;
    fn current_self(&self) -> Option<Object>;
}

fn write_joined(
    f: &mut std::fmt::Formatter<'_>,
    values: &[Object],
    separator: &str,
) -> std::fmt::Result {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            write!(f, "{separator}")?;
        }
        write!(f, "{value}")?;
    }
    Ok(())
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
                write!(f, "[")?;
                write_joined(f, &a.borrow(), ", ")?;
                write!(f, "]")
            }
            Object::Tuple(t) => {
                let values = t.borrow();
                write!(f, "(")?;
                write_joined(f, &values, ", ")?;
                if values.len() == 1 {
                    write!(f, ",")?;
                }
                write!(f, ")")
            }
            Object::Map(entries) => {
                write!(f, "{{")?;
                for (index, (key, value)) in entries.borrow().iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}: {}", key, value)?;
                }
                write!(f, "}}")
            }
            Object::Callable(c) => write!(f, "{:?}", c),
            Object::Instance(i) => write!(f, "{:?}", i),
            Object::EnumType(e) => write!(f, "{}", e.name),
            Object::EnumConstructor(e, variant) => write!(f, "{}.{}", e.name, variant),
            Object::EnumValue(v) => {
                write!(f, "{}.{}", v.enum_name, v.variant)?;
                if v.fields.is_empty() {
                    return Ok(());
                }
                write!(f, "(")?;
                write_joined(f, &v.fields, ", ")?;
                write!(f, ")")
            }
            Object::Foreign(_) => write!(f, "<foreign>"),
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

    pub fn map() -> Self {
        Object::Map(Rc::new(RefCell::new(Vec::new())))
    }

    pub fn map_entries(entries: Vec<(Object, Object)>) -> Self {
        Object::Map(Rc::new(RefCell::new(entries)))
    }

    fn cast_failed(token: &Token, target: &str) -> ExecOutcome {
        Interpreter::type_error_at(token, &format!("Cannot cast value to {}.", target))
    }

    fn cast_to_str(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::String(_) => Ok(value),
            Object::Char(c) => Ok(Object::String(c.to_string())),
            Object::Integer(i) => Ok(Object::String(i.to_string())),
            Object::Float(f) => Ok(Object::String(f.to_string())),
            Object::Boolean(b) => Ok(Object::String(b.to_string())),
            _ => Err(Self::cast_failed(token, "Str")),
        }
    }

    fn cast_to_int(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Integer(_) => Ok(value),
            Object::Char(c) => Ok(Object::Integer(c as u32 as i64)),
            Object::Float(f) => Ok(Object::Integer(f.floor() as i64)),
            Object::Boolean(b) => Ok(Object::Integer(if b { 1 } else { 0 })),
            _ => Err(Self::cast_failed(token, "Int")),
        }
    }

    fn cast_to_float(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Float(_) => Ok(value),
            Object::Integer(i) => Ok(Object::Float(OrderedFloat(i as f64))),
            Object::Char(c) => Ok(Object::Float(OrderedFloat(c as u32 as f64))),
            Object::Boolean(b) => Ok(Object::Float(OrderedFloat(if b { 1.0 } else { 0.0 }))),
            _ => Err(Self::cast_failed(token, "Float")),
        }
    }

    fn cast_to_bool(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Boolean(_) => Ok(value),
            Object::Integer(i) => Ok(Object::Boolean(i != 0)),
            Object::Float(f) => Ok(Object::Boolean(f.into_inner() != 0.0)),
            Object::Char(c) => Ok(Object::Boolean(c != '\0')),
            Object::String(s) => Ok(Object::Boolean(!s.is_empty())),
            _ => Err(Self::cast_failed(token, "Bool")),
        }
    }

    fn cast_to_char(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Char(_) => Ok(value),
            Object::Integer(i) => {
                let code = u32::try_from(i).map_err(|_| Self::cast_failed(token, "Char"))?;
                char::from_u32(code)
                    .map(Object::Char)
                    .ok_or_else(|| Self::cast_failed(token, "Char"))
            }
            Object::Float(f) => {
                let number = f.into_inner();
                if !number.is_finite() || number < 0.0 || number > u32::MAX as f64 {
                    return Err(Self::cast_failed(token, "Char"));
                }
                char::from_u32(number.floor() as u32)
                    .map(Object::Char)
                    .ok_or_else(|| Self::cast_failed(token, "Char"))
            }
            Object::String(s) => {
                let mut chars = s.chars();
                let Some(c) = chars.next() else {
                    return Err(Self::cast_failed(token, "Char"));
                };
                if chars.next().is_some() {
                    return Err(Self::cast_failed(token, "Char"));
                }
                Ok(Object::Char(c))
            }
            _ => Err(Self::cast_failed(token, "Char")),
        }
    }

    fn cast_to_void(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Void => Ok(Object::Void),
            _ => Err(Self::cast_failed(token, "Void")),
        }
    }

    fn cast_to_foreign(value: Object, token: &Token) -> Result<Object, ExecOutcome> {
        match value {
            Object::Foreign(_) => Ok(value),
            _ => Err(Self::cast_failed(token, "Foreign")),
        }
    }

    pub(crate) fn cast(
        value: Object,
        datatype: &DataType,
        token: &Token,
        context: &impl CastContext,
    ) -> Result<Object, ExecOutcome> {
        Self::cast_inner(value, datatype, token, context, &mut HashSet::new())
    }

    fn cast_inner(
        value: Object,
        datatype: &DataType,
        token: &Token,
        context: &impl CastContext,
        seen: &mut HashSet<String>,
    ) -> Result<Object, ExecOutcome> {
        match datatype {
            DataType::Primitive(_, primitive) => match primitive {
                PrimitiveDataType::Str => Self::cast_to_str(value, token),
                PrimitiveDataType::Int | PrimitiveDataType::Int64 => {
                    Self::cast_to_int(value, token)
                }
                PrimitiveDataType::Float | PrimitiveDataType::Float64 => {
                    Self::cast_to_float(value, token)
                }
                PrimitiveDataType::Bool => Self::cast_to_bool(value, token),
                PrimitiveDataType::Char => Self::cast_to_char(value, token),
                PrimitiveDataType::Void => Self::cast_to_void(value, token),
                PrimitiveDataType::Foreign => Self::cast_to_foreign(value, token),
                PrimitiveDataType::Value => Ok(value),
            },
            DataType::Array(_, inner) => match value {
                Object::Array(elements) => {
                    let values = elements.borrow().clone();
                    let converted = values
                        .into_iter()
                        .map(|element| Self::cast_inner(element, inner, token, context, seen))
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(Object::array(converted))
                }
                _ => Err(Interpreter::type_error_at(
                    token,
                    "Cannot cast value to array.",
                )),
            },
            DataType::Tuple(_, datatypes) => match value {
                Object::Tuple(elements) => {
                    let values = elements.borrow().clone();
                    if values.len() != datatypes.len() {
                        return Err(Interpreter::type_error_at(
                            token,
                            "Tuple cast arity mismatch.",
                        ));
                    }
                    let converted = values
                        .into_iter()
                        .zip(datatypes)
                        .map(|(element, datatype)| {
                            Self::cast_inner(element, datatype, token, context, seen)
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(Object::tuple(converted))
                }
                _ => Err(Interpreter::type_error_at(
                    token,
                    "Cannot cast value to tuple.",
                )),
            },
            DataType::Function(_, params, _) => match value {
                Object::Callable(callable) if callable.func.arity() == params.len() => {
                    Ok(Object::Callable(callable))
                }
                _ => Err(Interpreter::type_error_at(
                    token,
                    "Cannot cast value to function.",
                )),
            },
            DataType::SelfType(_) => match value {
                Object::Instance(instance) => {
                    let Some(Object::Instance(self_instance)) = context.current_self() else {
                        return Err(Interpreter::type_error_at(
                            token,
                            "Cannot cast value to Self outside instance method.",
                        ));
                    };
                    if instance.class.matches_name(&self_instance.class.name) {
                        Ok(Object::Instance(instance))
                    } else {
                        Err(Interpreter::type_error_at(
                            token,
                            "Cannot cast value to Self.",
                        ))
                    }
                }
                _ => Err(Interpreter::type_error_at(
                    token,
                    "Cannot cast value to Self.",
                )),
            },
            DataType::Named(_, path, args) => {
                if path.segments.len() == 1
                    && path.segments[0].lexeme() == "Map"
                {
                    if args.len() != 2 {
                        return Err(Interpreter::type_error_at(
                            token,
                            "Map cast expects two type arguments.",
                        ));
                    }
                    let Object::Map(entries) = value else {
                        return Err(Interpreter::type_error_at(
                            token,
                            "Cannot cast value to Map.",
                        ));
                    };
                    let entries = entries.borrow().clone();
                    let mut converted = Vec::with_capacity(entries.len());
                    for (key, entry_value) in entries {
                        let key = Self::cast_inner(key, &args[0], token, context, seen)?;
                        let entry_value =
                            Self::cast_inner(entry_value, &args[1], token, context, seen)?;
                        converted.push((key, entry_value));
                    }
                    return Ok(Object::map_entries(converted));
                }
                if let Some(last) = path.segments.last() {
                    let name = last.lexeme().to_owned();
                    if let Some((params, target)) = context.alias(&name) {
                        if !seen.insert(name.clone()) {
                            return Err(Interpreter::type_error_at(token, "Cyclic alias in cast."));
                        }
                        let parameters = params
                            .into_iter()
                            .zip(args.iter().cloned())
                            .collect::<HashMap<_, _>>();
                        let target = Self::substitute_datatype(&target, &parameters);
                        let result = Self::cast_inner(value, &target, token, context, seen);
                        seen.remove(&name);
                        return result;
                    }
                }
                let target = context.lookup_named(path)?;
                match (target, value) {
                    (Object::Callable(callable), Object::Instance(instance)) => {
                        if let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() {
                            if instance.class.matches_name(&class.name) {
                                Ok(Object::Instance(instance))
                            } else {
                                Err(Interpreter::type_error_at(
                                    token,
                                    &format!("Cannot cast value to '{}'.", class.name),
                                ))
                            }
                        } else {
                            Err(Interpreter::type_error_at(
                                token,
                                "Cannot cast value to named type.",
                            ))
                        }
                    }
                    (Object::EnumType(definition), Object::EnumValue(value)) => {
                        if value.enum_name == definition.name {
                            Ok(Object::EnumValue(value))
                        } else {
                            Err(Interpreter::type_error_at(
                                token,
                                &format!("Cannot cast value to '{}'.", definition.name),
                            ))
                        }
                    }
                    (Object::EnumType(definition), Object::EnumConstructor(_, _)) => {
                        Ok(Object::EnumValue(Rc::new(EnumValue {
                            enum_name: definition.name.clone(),
                            variant: String::new(),
                            fields: vec![],
                        })))
                    }
                    (Object::Callable(callable), Object::Callable(function)) => {
                        if callable
                            .func
                            .as_any()
                            .downcast_ref::<NativeClass>()
                            .is_some()
                        {
                            Ok(Object::Callable(function))
                        } else {
                            Err(Interpreter::type_error_at(
                                token,
                                "Cannot cast value to named type.",
                            ))
                        }
                    }
                    _ => Err(Interpreter::type_error_at(
                        token,
                        "Cannot cast value to named type.",
                    )),
                }
            }
        }
    }

    fn substitute_datatype(
        datatype: &DataType,
        parameters: &HashMap<String, DataType>,
    ) -> DataType {
        match datatype {
            DataType::Primitive(token, primitive) => {
                DataType::Primitive(token.clone(), primitive.clone())
            }
            DataType::Array(token, inner) => DataType::Array(
                token.clone(),
                Box::new(Self::substitute_datatype(inner, parameters)),
            ),
            DataType::Tuple(token, elements) => DataType::Tuple(
                token.clone(),
                elements
                    .iter()
                    .map(|element| Self::substitute_datatype(element, parameters))
                    .collect(),
            ),
            DataType::Function(token, params, returns) => DataType::Function(
                token.clone(),
                params
                    .iter()
                    .map(|param| Self::substitute_datatype(param, parameters))
                    .collect(),
                returns
                    .as_ref()
                    .map(|returns| Box::new(Self::substitute_datatype(returns, parameters))),
            ),
            DataType::SelfType(token) => DataType::SelfType(token.clone()),
            DataType::Named(token, path, args) => {
                if path.segments.len() == 1
                    && let Some(replacement) = parameters.get(path.segments[0].lexeme())
                {
                    return replacement.clone();
                }
                DataType::Named(
                    token.clone(),
                    path.clone(),
                    args.iter()
                        .map(|arg| Self::substitute_datatype(arg, parameters))
                        .collect(),
                )
            }
        }
    }

    pub fn tuple(elements: Vec<Object>) -> Self {
        Object::Tuple(Rc::new(RefCell::new(elements)))
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Object::Void => false,
            Object::Integer(i) => *i != 0,
            Object::Float(f) => f.into_inner() != 0.0,
            Object::Boolean(b) => *b,
            _ => true,
        }
    }

    pub fn is_equal(&self, right: &Object) -> bool {
        self == right
    }

    pub fn object_type_name(&self) -> String {
        match self {
            Object::String(_) => "Str".to_string(),
            Object::Char(_) => "Char".to_string(),
            Object::Integer(_) => "Int".to_string(),
            Object::Float(_) => "Float".to_string(),
            Object::Boolean(_) => "Bool".to_string(),
            Object::Array(_) => "Array".to_string(),
            Object::Tuple(_) => "Tuple".to_string(),
            Object::Map(_) => "Map".to_string(),
            Object::Callable(_) => "Function".to_string(),
            Object::Instance(instance) => instance.class.name.clone(),
            Object::EnumType(definition) => definition.name.clone(),
            Object::EnumConstructor(definition, variant) => {
                format!("{}.{}", definition.name, variant)
            }
            Object::EnumValue(value) => value.enum_name.clone(),
            Object::Foreign(_) => "Foreign".to_string(),
            Object::Void => "Void".to_string(),
        }
    }

    pub fn index_object(&self, index: i64, token: &Token) -> Result<Object, ExecOutcome> {
        match self {
            Object::Array(elements) => {
                let elements = elements.borrow();
                let position = Self::normalize_index(elements.len(), index, token)?;
                Ok(elements[position].clone())
            }
            Object::Tuple(elements) => {
                let elements = elements.borrow();
                let position = Self::normalize_index(elements.len(), index, token)?;
                Ok(elements[position].clone())
            }
            Object::String(value) => {
                let chars: Vec<char> = value.chars().collect();
                let position = Self::normalize_index(chars.len(), index, token)?;
                Ok(Object::Char(chars[position]))
            }
            _ => Err(Interpreter::runtime_error(
                token,
                "Indexing must be on arrays, tuples, or strings only.",
            )),
        }
    }

    pub fn normalize_index(len: usize, index: i64, token: &Token) -> Result<usize, ExecOutcome> {
        let adjusted = if index < 0 { len as i64 + index } else { index };
        if adjusted < 0 || adjusted >= len as i64 {
            return Err(Interpreter::runtime_error(token, "Index out of bounds."));
        }
        Ok(adjusted as usize)
    }

    pub(crate) fn binary_operation(
        operator: TokenType,
        left: Object,
        right: Object,
        token: &Token,
    ) -> Result<Object, ExecOutcome> {
        let left_type = left.object_type_name();
        let right_type = right.object_type_name();
        let binary_error = || {
            Interpreter::type_error_at(
                token,
                &format!(
                    "Operator '{}' cannot be applied to '{}' and '{}'.",
                    token.lexeme(),
                    left_type,
                    right_type
                ),
            )
        };
        let result = match operator {
            TokenType::Pipe => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a | b),
                _ => return Err(binary_error()),
            },
            TokenType::Caret => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a ^ b),
                _ => return Err(binary_error()),
            },
            TokenType::Ampersand => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a & b),
                _ => return Err(binary_error()),
            },
            TokenType::EqualEqual => Object::Boolean(left.is_equal(&right)),
            TokenType::BangEqual => Object::Boolean(!left.is_equal(&right)),
            TokenType::Lesser
            | TokenType::LesserEqual
            | TokenType::Greater
            | TokenType::GreaterEqual => {
                let comparison = match (&left, &right) {
                    (Object::Integer(a), Object::Integer(b)) => a.cmp(b),
                    (Object::Float(a), Object::Float(b)) => a.cmp(b),
                    (Object::Integer(a), Object::Float(b)) => OrderedFloat(*a as f64).cmp(b),
                    (Object::Float(a), Object::Integer(b)) => a.cmp(&OrderedFloat(*b as f64)),
                    (Object::Char(a), Object::Char(b)) => a.cmp(b),
                    _ => return Err(binary_error()),
                };
                let value = match operator {
                    TokenType::Lesser => comparison.is_lt(),
                    TokenType::LesserEqual => comparison.is_le(),
                    TokenType::Greater => comparison.is_gt(),
                    TokenType::GreaterEqual => comparison.is_ge(),
                    _ => false,
                };
                Object::Boolean(value)
            }
            TokenType::LesserLesser | TokenType::GreaterGreater => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => {
                    let Ok(shift) = u32::try_from(*b) else {
                        return Err(Interpreter::runtime_error(
                            token,
                            "Shift amount out of range.",
                        ));
                    };
                    if operator == TokenType::LesserLesser {
                        let result = a.checked_shl(shift).ok_or_else(|| {
                            Interpreter::runtime_error(token, "Shift amount out of range.")
                        })?;
                        Object::Integer(result)
                    } else {
                        let result = a.checked_shr(shift).ok_or_else(|| {
                            Interpreter::runtime_error(token, "Shift amount out of range.")
                        })?;
                        Object::Integer(result)
                    }
                }
                _ => {
                    return Err(Interpreter::type_error_at(
                        token,
                        &format!(
                            "Operator '{}' requires Int operands, got '{}' and '{}'.",
                            token.lexeme(),
                            left_type,
                            right_type
                        ),
                    ));
                }
            },
            TokenType::Plus => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a + b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a + OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) + b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_add(*b)),
                (Object::String(a), Object::String(b)) => Object::String(format!("{}{}", a, b)),
                (Object::String(a), Object::Char(b)) => Object::String(format!("{}{}", a, b)),
                (Object::Char(a), Object::String(b)) => Object::String(format!("{}{}", a, b)),
                (Object::Char(a), Object::Char(b)) => Object::String(format!("{}{}", a, b)),
                _ => return Err(binary_error()),
            },
            TokenType::Minus => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a - b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a - OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) - b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_sub(*b)),
                _ => return Err(binary_error()),
            },
            TokenType::Star => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a * b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a * OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) * b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_mul(*b)),
                _ => return Err(binary_error()),
            },
            TokenType::Slash => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a / b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a / OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) / b)
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b == 0 {
                        return Err(Interpreter::runtime_error(token, "Division by zero."));
                    }
                    let value = a
                        .checked_div(*b)
                        .ok_or_else(|| Interpreter::runtime_error(token, "Integer overflow."))?;
                    Object::Integer(value)
                }
                _ => return Err(binary_error()),
            },
            TokenType::Percent => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a % b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a % OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) % b)
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b == 0 {
                        return Err(Interpreter::runtime_error(token, "Division by zero."));
                    }
                    let value = a
                        .checked_rem(*b)
                        .ok_or_else(|| Interpreter::runtime_error(token, "Integer overflow."))?;
                    Object::Integer(value)
                }
                _ => return Err(binary_error()),
            },
            TokenType::StarStar => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(a.into_inner().powf(b.into_inner())))
                }
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(OrderedFloat(a.into_inner().powf(*b as f64)))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat((*a as f64).powf(b.into_inner())))
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b < 0 {
                        Object::Float(OrderedFloat((*a as f64).powf(*b as f64)))
                    } else {
                        let exponent = u32::try_from(*b).map_err(|_| {
                            Interpreter::runtime_error(token, "Exponent out of range.")
                        })?;
                        Object::Integer(a.wrapping_pow(exponent))
                    }
                }
                _ => return Err(binary_error()),
            },
            _ => {
                return Err(Interpreter::type_error_at(
                    token,
                    &format!("Unsupported binary operator '{}'.", token.lexeme()),
                ));
            }
        };
        Ok(result)
    }
}

pub fn slice_range(
    len: usize,
    start: Option<i64>,
    end: Option<i64>,
    token: &Token,
) -> Result<(usize, usize), ExecOutcome> {
    let normalize = |value: i64| -> Result<usize, ExecOutcome> {
        let adjusted = if value < 0 { len as i64 + value } else { value };
        if adjusted < 0 || adjusted > len as i64 {
            return Err(Interpreter::runtime_error(
                token,
                "Slice index out of bounds.",
            ));
        }
        Ok(adjusted as usize)
    };
    let start = match start {
        Some(value) => normalize(value)?,
        None => 0,
    };
    let end = match end {
        Some(value) => normalize(value)?,
        None => len,
    };
    if start > end {
        Ok((start, start))
    } else {
        Ok((start, end))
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
