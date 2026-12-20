use std::{
    any::Any,
    hash::{Hash, Hasher},
    fmt::{Debug, Display},
    sync::Arc
};

use crate::{
    error::Error,
    interpreter::Interpreter,
    token::Object
};

pub trait Callable: Debug + Display + Any {
    fn arity(&self) -> usize;
    fn call(&self, interpreter: &mut Interpreter, arguments: Vec<Object>) -> Result<Object, Error>;
    fn as_any(&self) -> &dyn Any;
}

#[derive(Clone)]
pub struct CallableObject {
    pub func: Arc<dyn Callable>,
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
        Arc::as_ptr(&self.func).hash(state);
    }
}
