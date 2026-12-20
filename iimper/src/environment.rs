use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::{
    error::AssignError,
    token::Object
};

#[derive(Clone, Debug)]
pub struct Env(Rc<RefCell<Environment>>);

#[derive(Debug)]
struct Environment {
    enclosing: Option<Env>,
    values: HashMap<String, Object>,
    constants: HashSet<String>,
}

impl Env {
    pub fn new(enclosing: Option<Env>) -> Self {
        Self(Rc::new(RefCell::new(Environment {
            enclosing,
            values: HashMap::new(),
            constants: HashSet::new(),
        })))
    }

    pub fn get(&self, name: &str) -> Option<Object> {
        let parent = {
            let inner = self.0.borrow();
            if let Some(v) = inner.values.get(name) {
                return Some(v.clone());
            }
            inner.enclosing.clone()
        };
        parent.and_then(|p| p.get(name))
    }

    pub fn define(&self, name: impl Into<String>, value: Object) {
        let name = name.into();
        let mut inner = self.0.borrow_mut();
        inner.constants.remove(&name);
        inner.values.insert(name, value);
    }

    pub fn define_const(&self, name: impl Into<String>, value: Object) {
        let name = name.into();
        let mut inner = self.0.borrow_mut();
        inner.values.insert(name.clone(), value);
        inner.constants.insert(name);
    }

    pub fn assign(&self, name: &str, value: Object) -> Result<(), AssignError> {
        let mut env = self.clone();
        loop {
            let parent = {
                let mut inner = env.0.borrow_mut();
                if inner.constants.contains(name) {
                    return Err(AssignError::Constant);
                }
                if let Some(slot) = inner.values.get_mut(name) {
                    *slot = value;
                    return Ok(());
                }
                inner.enclosing.clone()
            };
            env = parent.ok_or(AssignError::NotFound)?;
        }
    }

    pub fn ancestor(&self, distance: usize) -> Option<Env> {
        let mut env = self.clone();
        for _ in 0..distance {
            let parent = env.0.borrow().enclosing.clone()?;
            env = parent;
        }
        Some(env)
    }

    pub fn get_at(&self, distance: usize, name: &str) -> Option<Object> {
        let target = self.ancestor(distance)?;
        target.0.borrow().values.get(name).cloned()
    }

    pub fn assign_at(&self, distance: usize, name: &str, value: Object) -> Result<(), AssignError> {
        let Some(target) = self.ancestor(distance) else {
            return Err(AssignError::NotFound);
        };
        let mut inner = target.0.borrow_mut();
        if !inner.values.contains_key(name) {
            return Err(AssignError::NotFound);
        }
        if inner.constants.contains(name) {
            return Err(AssignError::Constant);
        }
        inner.values.insert(name.to_string(), value);
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/environment.rs"]
mod tests;
