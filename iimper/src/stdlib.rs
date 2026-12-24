use std::{
    any::Any,
    cell::RefCell,
    fmt::{Debug, Display},
    rc::Rc,
};

use crate::{
    callable::{Callable, CallableObject},
    error::ExecOutcome,
    interpreter::Interpreter,
    token::{Object, Token},
};

/// Built-in constructor for the `Map<K, V>` collection type.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MapConstructor;

impl Callable for MapConstructor {
    fn arity(&self) -> usize {
        0
    }

    fn call(
        &self,
        interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome> {
        if !arguments.is_empty() {
            let token = interpreter
                .current_call_token()
                .cloned()
                .unwrap_or_else(|| Token::identifier("Map"));
            return Err(Interpreter::runtime_error(
                &token,
                format!(
                    "Expected 0 argument(s) for 'Map' but got {}.",
                    arguments.len()
                ),
            ));
        }
        Ok(Object::map())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Display for MapConstructor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Map")
    }
}

pub(crate) fn map_constructor() -> Object {
    Object::Callable(CallableObject {
        func: Rc::new(MapConstructor),
    })
}

fn str_methods() -> &'static [&'static str] {
    &[
        "len",
        "is_empty",
        "trim",
        "trim_start",
        "trim_end",
        "upper",
        "lower",
        "contains",
        "starts_with",
        "ends_with",
        "replace",
        "split",
        "index_of",
        "repeat",
        "chars",
    ]
}

fn array_methods() -> &'static [&'static str] {
    &[
        "len", "is_empty", "push", "pop", "contains", "index_of", "join", "reverse", "remove",
        "clear",
    ]
}

fn tuple_methods() -> &'static [&'static str] {
    &["len", "is_empty"]
}

fn map_methods() -> &'static [&'static str] {
    &[
        "len",
        "is_empty",
        "set",
        "get",
        "get_or",
        "contains_key",
        "remove",
        "keys",
        "values",
        "entries",
        "clear",
    ]
}

fn receiver_methods(object: &Object) -> Option<&'static [&'static str]> {
    match object {
        Object::String(_) => Some(str_methods()),
        Object::Array(_) => Some(array_methods()),
        Object::Tuple(_) => Some(tuple_methods()),
        Object::Map(_) => Some(map_methods()),
        _ => None,
    }
}

/// Returns the built-in type name for values that expose standard-library methods.
pub(crate) fn receiver_kind(object: &Object) -> Option<&'static str> {
    match object {
        Object::String(_) => Some("Str"),
        Object::Array(_) => Some("Array"),
        Object::Tuple(_) => Some("Tuple"),
        Object::Map(_) => Some("Map"),
        _ => None,
    }
}

pub(crate) fn bind_method(object: Object, name: &Token) -> Option<Object> {
    let is_method = receiver_methods(&object).is_some_and(|methods| methods.contains(&name.lexeme()));
    if !is_method {
        return None;
    }
    Some(Object::Callable(CallableObject {
        func: Rc::new(BoundBuiltinMethod {
            receiver: object,
            name: name.lexeme().to_owned(),
            token: name.clone(),
        }),
    }))
}

struct BoundBuiltinMethod {
    receiver: Object,
    name: String,
    token: Token,
}

impl BoundBuiltinMethod {
    fn fail<T>(&self, message: impl AsRef<str>) -> Result<T, ExecOutcome> {
        Err(Interpreter::runtime_error(&self.token, message))
    }

    fn expect_string<'a>(&self, arguments: &'a [Object], index: usize) -> Result<&'a str, ExecOutcome> {
        match arguments.get(index) {
            Some(Object::String(value)) => Ok(value),
            Some(other) => self.fail(format!(
                "Method '{}' expects a Str argument, got '{}'.",
                self.name,
                other.object_type_name()
            )),
            None => self.fail("Missing argument."),
        }
    }

    fn expect_int(&self, arguments: &[Object], index: usize) -> Result<i64, ExecOutcome> {
        match arguments.get(index) {
            Some(Object::Integer(value)) => Ok(*value),
            Some(other) => self.fail(format!(
                "Method '{}' expects an Int argument, got '{}'.",
                self.name,
                other.object_type_name()
            )),
            None => self.fail("Missing argument."),
        }
    }

    fn call_string(&self, text: &str, arguments: &[Object]) -> Result<Object, ExecOutcome> {
        match self.name.as_str() {
            "len" => Ok(Object::Integer(text.chars().count() as i64)),
            "is_empty" => Ok(Object::Boolean(text.is_empty())),
            "trim" => Ok(Object::String(text.trim().to_owned())),
            "trim_start" => Ok(Object::String(text.trim_start().to_owned())),
            "trim_end" => Ok(Object::String(text.trim_end().to_owned())),
            "upper" => Ok(Object::String(text.to_uppercase())),
            "lower" => Ok(Object::String(text.to_lowercase())),
            "contains" => {
                let needle = self.expect_string(arguments, 0)?;
                Ok(Object::Boolean(text.contains(needle)))
            }
            "starts_with" => {
                let prefix = self.expect_string(arguments, 0)?;
                Ok(Object::Boolean(text.starts_with(prefix)))
            }
            "ends_with" => {
                let suffix = self.expect_string(arguments, 0)?;
                Ok(Object::Boolean(text.ends_with(suffix)))
            }
            "replace" => {
                let from = self.expect_string(arguments, 0)?;
                let to = self.expect_string(arguments, 1)?;
                Ok(Object::String(text.replace(from, to)))
            }
            "split" => {
                let separator = self.expect_string(arguments, 0)?;
                Ok(Object::array(
                    text.split(separator)
                        .map(|part| Object::String(part.to_owned()))
                        .collect(),
                ))
            }
            "index_of" => {
                let needle = self.expect_string(arguments, 0)?;
                let position = match text.find(needle) {
                    Some(byte_index) => text[..byte_index].chars().count() as i64,
                    None => -1,
                };
                Ok(Object::Integer(position))
            }
            "repeat" => {
                let count = self.expect_int(arguments, 0)?;
                let count = usize::try_from(count)
                    .map_err(|_| Interpreter::runtime_error(&self.token, "Repeat count cannot be negative."))?;
                Ok(Object::String(text.repeat(count)))
            }
            "chars" => Ok(Object::array(text.chars().map(Object::Char).collect())),
            _ => self.fail(format!("Undefined method '{}' on type 'Str'.", self.name)),
        }
    }

    fn call_array(
        &self,
        elements: &Rc<RefCell<Vec<Object>>>,
        arguments: &[Object],
    ) -> Result<Object, ExecOutcome> {
        match self.name.as_str() {
            "len" => Ok(Object::Integer(elements.borrow().len() as i64)),
            "is_empty" => Ok(Object::Boolean(elements.borrow().is_empty())),
            "push" => {
                let Some(value) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                elements.borrow_mut().push(value.clone());
                Ok(Object::Void)
            }
            "pop" => {
                let value = elements.borrow_mut().pop();
                match value {
                    Some(value) => Ok(value),
                    None => self.fail("Cannot pop from an empty array."),
                }
            }
            "contains" => {
                let Some(value) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                Ok(Object::Boolean(
                    elements.borrow().iter().any(|element| element == value),
                ))
            }
            "index_of" => {
                let Some(value) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                let position = elements
                    .borrow()
                    .iter()
                    .position(|element| element == value)
                    .map(|index| index as i64)
                    .unwrap_or(-1);
                Ok(Object::Integer(position))
            }
            "join" => {
                let separator = self.expect_string(arguments, 0)?;
                let joined = elements
                    .borrow()
                    .iter()
                    .map(|element| element.to_string())
                    .collect::<Vec<_>>()
                    .join(separator);
                Ok(Object::String(joined))
            }
            "reverse" => {
                elements.borrow_mut().reverse();
                Ok(Object::Void)
            }
            "remove" => {
                let index = self.expect_int(arguments, 0)?;
                let mut values = elements.borrow_mut();
                let position = Object::normalize_index(values.len(), index, &self.token)?;
                Ok(values.remove(position))
            }
            "clear" => {
                elements.borrow_mut().clear();
                Ok(Object::Void)
            }
            _ => self.fail(format!("Undefined method '{}' on type 'Array'.", self.name)),
        }
    }

    fn call_tuple(
        &self,
        elements: &Rc<RefCell<Vec<Object>>>,
        _arguments: &[Object],
    ) -> Result<Object, ExecOutcome> {
        match self.name.as_str() {
            "len" => Ok(Object::Integer(elements.borrow().len() as i64)),
            "is_empty" => Ok(Object::Boolean(elements.borrow().is_empty())),
            _ => self.fail(format!("Undefined method '{}' on type 'Tuple'.", self.name)),
        }
    }

    fn call_map(
        &self,
        entries: &Rc<RefCell<Vec<(Object, Object)>>>,
        arguments: &[Object],
    ) -> Result<Object, ExecOutcome> {
        match self.name.as_str() {
            "len" => Ok(Object::Integer(entries.borrow().len() as i64)),
            "is_empty" => Ok(Object::Boolean(entries.borrow().is_empty())),
            "set" => {
                let (Some(key), Some(value)) = (arguments.first(), arguments.get(1)) else {
                    return self.fail("Missing argument.");
                };
                let mut entries = entries.borrow_mut();
                if let Some(index) = entries
                    .iter()
                    .position(|(existing, _)| existing == key)
                {
                    entries[index].1 = value.clone();
                } else {
                    entries.push((key.clone(), value.clone()));
                }
                Ok(Object::Void)
            }
            "get" => {
                let Some(key) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                let found = entries
                    .borrow()
                    .iter()
                    .find(|(existing, _)| existing == key)
                    .map(|(_, value)| value.clone());
                match found {
                    Some(value) => Ok(value),
                    None => self.fail(format!("Key '{}' not found in map.", key)),
                }
            }
            "get_or" => {
                let (Some(key), Some(default)) = (arguments.first(), arguments.get(1)) else {
                    return self.fail("Missing argument.");
                };
                let found = entries
                    .borrow()
                    .iter()
                    .find(|(existing, _)| existing == key)
                    .map(|(_, value)| value.clone());
                Ok(found.unwrap_or_else(|| default.clone()))
            }
            "contains_key" => {
                let Some(key) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                Ok(Object::Boolean(
                    entries
                        .borrow()
                        .iter()
                        .any(|(existing, _)| existing == key),
                ))
            }
            "remove" => {
                let Some(key) = arguments.first() else {
                    return self.fail("Missing argument.");
                };
                let mut entries = entries.borrow_mut();
                let Some(index) = entries
                    .iter()
                    .position(|(existing, _)| existing == key)
                else {
                    return self.fail(format!("Key '{}' not found in map.", key));
                };
                Ok(entries.remove(index).1)
            }
            "keys" => Ok(Object::array(
                entries
                    .borrow()
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect(),
            )),
            "values" => Ok(Object::array(
                entries
                    .borrow()
                    .iter()
                    .map(|(_, value)| value.clone())
                    .collect(),
            )),
            "entries" => Ok(Object::array(
                entries
                    .borrow()
                    .iter()
                    .map(|(key, value)| Object::tuple(vec![key.clone(), value.clone()]))
                    .collect(),
            )),
            "clear" => {
                entries.borrow_mut().clear();
                Ok(Object::Void)
            }
            _ => self.fail(format!("Undefined method '{}' on type 'Map'.", self.name)),
        }
    }
}

impl Callable for BoundBuiltinMethod {
    fn arity(&self) -> usize {
        match (
            receiver_kind(&self.receiver).unwrap_or(""),
            self.name.as_str(),
        ) {
            ("Str", "replace") => 2,
            ("Str", "contains" | "starts_with" | "ends_with" | "split" | "index_of" | "repeat") => {
                1
            }
            ("Array", "push" | "contains" | "index_of" | "join" | "remove") => 1,
            ("Map", "set" | "get_or") => 2,
            ("Map", "get" | "contains_key" | "remove") => 1,
            _ => 0,
        }
    }

    fn call(
        &self,
        _interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome> {
        if arguments.len() != self.arity() {
            return self.fail(format!(
                "Expected {} argument(s) but got {}.",
                self.arity(),
                arguments.len()
            ));
        }
        match &self.receiver {
            Object::String(text) => self.call_string(text, &arguments),
            Object::Array(elements) => self.call_array(elements, &arguments),
            Object::Tuple(elements) => self.call_tuple(elements, &arguments),
            Object::Map(entries) => self.call_map(entries, &arguments),
            other => self.fail(format!(
                "Method '{}' is not available on type '{}'.",
                self.name,
                other.object_type_name()
            )),
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Debug for BoundBuiltinMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "<bound {}>", self.name)
    }
}

impl Display for BoundBuiltinMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "<bound {}>", self.name)
    }
}
