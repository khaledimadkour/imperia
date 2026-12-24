use std::{
    any::Any,
    fmt::{Debug, Display},
    hash::{Hash, Hasher},
    rc::Rc,
};

use crate::{error::ExecOutcome, interpreter::Interpreter, token::Object};

/// Represents a callable entity in the interpreter, such as a function or method.
pub trait Callable: Debug + Display + Any {
    fn arity(&self) -> usize;
    fn call(
        &self,
        interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome>;
    fn as_any(&self) -> &dyn Any;
}

/// Represents a callable object that wraps a function implementing the Callable trait.
#[derive(Clone)]
pub struct CallableObject {
    pub func: Rc<dyn Callable>,
}

impl CallableObject {
    /// Returns a stable identity for the underlying callable allocation.
    pub(crate) fn identity(&self) -> usize {
        Rc::as_ptr(&self.func) as *const () as usize
    }
}

impl Debug for CallableObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Callable")
    }
}

impl PartialEq for CallableObject {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

impl Eq for CallableObject {}

impl Hash for CallableObject {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Rc::as_ptr(&self.func).hash(state);
    }
}
