use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::interner::Symbol;
use crate::{
    error::AssignError,
    token::{Object, Token},
};

#[derive(Clone, Debug)]
pub struct Env(Rc<RefCell<Environment>>);

#[derive(Debug)]
struct Environment {
    enclosing: Option<Env>,
    values: HashMap<Symbol, Object>,
    constants: HashSet<Symbol>,
}

impl Env {
    pub fn new(enclosing: Env) -> Self {
        Self::with_enclosing(Some(enclosing))
    }

    pub(crate) fn new_root() -> Self {
        Self::with_enclosing(None)
    }

    fn with_enclosing(enclosing: Option<Env>) -> Self {
        Self(Rc::new(RefCell::new(Environment {
            enclosing,
            values: HashMap::new(),
            constants: HashSet::new(),
        })))
    }

    pub fn get_symbol(&self, symbol: Symbol) -> Option<Object> {
        let parent = {
            let inner = self.0.borrow();
            if let Some(v) = inner.values.get(&symbol) {
                return Some(v.clone());
            }
            inner.enclosing.clone()
        };
        parent.and_then(|parent| parent.get_symbol(symbol))
    }

    pub fn get_token(&self, name: &Token) -> Option<Object> {
        self.get_symbol(name.symbol().expect("token must have an interned symbol"))
    }

    pub fn get_token_at(&self, distance: usize, name: &Token) -> Option<Object> {
        self.get_symbol_at(
            distance,
            name.symbol().expect("token must have an interned symbol"),
        )
    }

    pub fn define_symbol(&self, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        inner.constants.remove(&symbol);
        inner.values.insert(symbol, value);
    }

    pub fn define_token(&self, name: &Token, value: Object) {
        self.define_symbol(
            name.symbol().expect("token must have an interned symbol"),
            value,
        );
    }

    pub fn define_const_symbol(&self, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        inner.values.insert(symbol, value);
        inner.constants.insert(symbol);
    }

    pub fn define_const_token(&self, name: &Token, value: Object) {
        self.define_const_symbol(
            name.symbol().expect("token must have an interned symbol"),
            value,
        );
    }

    pub fn assign_symbol(&self, symbol: Symbol, value: Object) -> Result<(), AssignError> {
        let mut env = self.clone();
        loop {
            let parent = {
                let mut inner = env.0.borrow_mut();
                if inner.constants.contains(&symbol) {
                    return Err(AssignError::Constant);
                }
                if let Some(slot) = inner.values.get_mut(&symbol) {
                    *slot = value;
                    return Ok(());
                }
                inner.enclosing.clone()
            };
            env = parent.ok_or(AssignError::NotFound)?;
        }
    }

    pub fn assign_token(&self, name: &Token, value: Object) -> Result<(), AssignError> {
        self.assign_symbol(
            name.symbol().expect("token must have an interned symbol"),
            value,
        )
    }

    pub fn ancestor(&self, distance: usize) -> Option<Env> {
        let mut env = self.clone();
        for _ in 0..distance {
            let parent = env.0.borrow().enclosing.clone()?;
            env = parent;
        }
        Some(env)
    }

    pub fn get_symbol_at(&self, distance: usize, symbol: Symbol) -> Option<Object> {
        let target = self.ancestor(distance)?;
        target.0.borrow().values.get(&symbol).cloned()
    }

    pub fn assign_symbol_at(
        &self,
        distance: usize,
        symbol: Symbol,
        value: Object,
    ) -> Result<(), AssignError> {
        let Some(target) = self.ancestor(distance) else {
            return Err(AssignError::NotFound);
        };
        let mut inner = target.0.borrow_mut();
        if !inner.values.contains_key(&symbol) {
            return Err(AssignError::NotFound);
        }
        if inner.constants.contains(&symbol) {
            return Err(AssignError::Constant);
        }
        inner.values.insert(symbol, value);
        Ok(())
    }

    pub fn assign_token_at(
        &self,
        distance: usize,
        name: &Token,
        value: Object,
    ) -> Result<(), AssignError> {
        self.assign_symbol_at(
            distance,
            name.symbol().expect("token must have an interned symbol"),
            value,
        )
    }
}

#[cfg(test)]
#[path = "tests/environment.rs"]
mod tests;
