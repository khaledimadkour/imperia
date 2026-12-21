use std::{
    any::Any,
    fmt::{Debug, Display},
    hash::{Hash, Hasher},
    rc::Rc,
};

use crate::{error::ExecOutcome, interpreter::Interpreter, token::Object};

pub trait Callable: Debug + Display + Any {
    fn arity(&self) -> usize;
    fn call(
        &self,
        interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome>;
    fn as_any(&self) -> &dyn Any;
}

#[derive(Clone)]
pub struct CallableObject {
    pub func: Rc<dyn Callable>,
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
