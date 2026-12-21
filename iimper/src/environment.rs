use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::interner::{SharedInterner, Symbol};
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
    interner: SharedInterner,
}

impl Env {
    pub fn new(enclosing: Env) -> Self {
        let interner = enclosing.0.borrow().interner.clone();
        Self::with_enclosing(Some(enclosing), interner)
    }

    pub(crate) fn new_root(interner: SharedInterner) -> Self {
        Self::with_enclosing(None, interner)
    }

    fn with_enclosing(enclosing: Option<Env>, interner: SharedInterner) -> Self {
        Self(Rc::new(RefCell::new(Environment {
            enclosing,
            values: HashMap::new(),
            constants: HashSet::new(),
            interner,
        })))
    }

    pub fn get(&self, name: &str) -> Option<Object> {
        let symbol = self.0.borrow().interner.borrow().lookup(name)?;
        self.get_symbol(symbol)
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
        self.get_symbol(self.symbol_for(name))
    }

    pub fn get_token_at(&self, distance: usize, name: &Token) -> Option<Object> {
        self.get_symbol_at(distance, self.symbol_for(name))
    }

    pub fn define(&self, name: impl Into<String>, value: Object) {
        let name = name.into();
        let symbol = self.0.borrow().interner.borrow_mut().intern(&name);
        self.define_symbol(symbol, value);
    }

    pub fn define_symbol(&self, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        inner.constants.remove(&symbol);
        inner.values.insert(symbol, value);
    }

    pub fn define_token(&self, name: &Token, value: Object) {
        self.define_symbol(self.symbol_for(name), value);
    }

    pub fn define_const(&self, name: impl Into<String>, value: Object) {
        let name = name.into();
        let symbol = self.0.borrow().interner.borrow_mut().intern(&name);
        self.define_const_symbol(symbol, value);
    }

    pub fn define_const_symbol(&self, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        inner.values.insert(symbol, value);
        inner.constants.insert(symbol);
    }

    pub fn define_const_token(&self, name: &Token, value: Object) {
        self.define_const_symbol(self.symbol_for(name), value);
    }

    pub fn assign(&self, name: &str, value: Object) -> Result<(), AssignError> {
        let symbol = self
            .0
            .borrow()
            .interner
            .borrow()
            .lookup(name)
            .ok_or(AssignError::NotFound)?;
        self.assign_symbol(symbol, value)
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
        self.assign_symbol(self.symbol_for(name), value)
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
        let symbol = self.0.borrow().interner.borrow().lookup(name)?;
        self.get_symbol_at(distance, symbol)
    }

    pub fn get_symbol_at(&self, distance: usize, symbol: Symbol) -> Option<Object> {
        let target = self.ancestor(distance)?;
        target.0.borrow().values.get(&symbol).cloned()
    }

    pub fn assign_at(&self, distance: usize, name: &str, value: Object) -> Result<(), AssignError> {
        let symbol = self
            .0
            .borrow()
            .interner
            .borrow()
            .lookup(name)
            .ok_or(AssignError::NotFound)?;
        self.assign_symbol_at(distance, symbol, value)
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
        self.assign_symbol_at(distance, self.symbol_for(name), value)
    }

    fn symbol_for(&self, token: &Token) -> Symbol {
        token
            .symbol()
            .unwrap_or_else(|| self.0.borrow().interner.borrow_mut().intern(token.lexeme()))
    }
}

#[cfg(test)]
#[path = "tests/environment.rs"]
mod tests;
