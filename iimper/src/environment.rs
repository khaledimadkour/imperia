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
    storage: Storage,
    /// Marks the frame that owns the `Self` binding (slot 0).
    method_frame: bool,
}

/// A scope is either a slot-indexed local frame or a named scope.
///
/// Function and block scopes are [`Storage::Slots`]: the resolver assigns
/// each local an index, so lookups are a vector access. Global, module and
/// REPL root scopes are [`Storage::Names`]: they are looked up by symbol
/// because their contents are populated dynamically.
#[derive(Debug)]
enum Storage {
    Slots {
        values: Vec<Option<Object>>,
        constants: HashSet<usize>,
    },
    Names {
        values: HashMap<Symbol, Object>,
        constants: HashSet<Symbol>,
    },
}

impl Env {
    pub fn new(enclosing: Env) -> Self {
        Self::with_storage(
            Some(enclosing),
            Storage::Slots {
                values: Vec::new(),
                constants: HashSet::new(),
            },
        )
    }

    pub(crate) fn new_root() -> Self {
        Self::with_storage(
            None,
            Storage::Names {
                values: HashMap::new(),
                constants: HashSet::new(),
            },
        )
    }

    fn with_storage(enclosing: Option<Env>, storage: Storage) -> Self {
        Self(Rc::new(RefCell::new(Environment {
            enclosing,
            storage,
            method_frame: false,
        })))
    }

    /// A call frame for a bound method: slot 0 is reserved for `Self`.
    pub fn new_method(enclosing: Env) -> Self {
        let env = Self::new(enclosing);
        env.0.borrow_mut().method_frame = true;
        env
    }

    /// Finds the lexically enclosing method receiver, if any.
    pub fn get_self(&self) -> Option<Object> {
        let mut env = self.clone();
        loop {
            let parent = {
                let inner = env.0.borrow();
                if inner.method_frame
                    && let Storage::Slots { values, .. } = &inner.storage
                {
                    return values.first().cloned().flatten();
                }
                inner.enclosing.clone()
            };
            env = parent?;
        }
    }

    pub fn get_symbol(&self, symbol: Symbol) -> Option<Object> {
        let mut env = self.clone();
        loop {
            let parent = {
                let inner = env.0.borrow();
                if let Storage::Names { values, .. } = &inner.storage
                    && let Some(value) = values.get(&symbol)
                {
                    return Some(value.clone());
                }
                inner.enclosing.clone()
            };
            env = parent?;
        }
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

    /// Reads a resolved local at `distance` frames up. Frames that use named
    /// storage are addressed by `symbol`, slot frames by `index`.
    pub fn get_at(&self, distance: usize, index: usize, symbol: Symbol) -> Option<Object> {
        let target = self.ancestor(distance)?;
        let inner = target.0.borrow();
        match &inner.storage {
            Storage::Slots { values, .. } => values.get(index).cloned().flatten(),
            Storage::Names { values, .. } => values.get(&symbol).cloned(),
        }
    }

    pub fn define_symbol(&self, symbol: Symbol, value: Object) {
        let mut env = self.clone();
        loop {
            let parent = {
                let mut inner = env.0.borrow_mut();
                if let Storage::Names { values, constants } = &mut inner.storage {
                    constants.remove(&symbol);
                    values.insert(symbol, value);
                    return;
                }
                inner.enclosing.clone()
            };
            match parent {
                Some(parent) => env = parent,
                None => return,
            }
        }
    }

    pub fn define_token(&self, name: &Token, value: Object) {
        self.define_symbol(
            name.symbol().expect("token must have an interned symbol"),
            value,
        );
    }

    /// Defines a resolved local in the current frame.
    pub fn define_at(&self, index: usize, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        match &mut inner.storage {
            Storage::Slots { values, constants } => {
                if values.len() <= index {
                    values.resize(index + 1, None);
                }
                values[index] = Some(value);
                constants.remove(&index);
            }
            Storage::Names { values, constants } => {
                constants.remove(&symbol);
                values.insert(symbol, value);
            }
        }
    }

    pub fn define_const_symbol(&self, symbol: Symbol, value: Object) {
        let mut env = self.clone();
        loop {
            let parent = {
                let mut inner = env.0.borrow_mut();
                if let Storage::Names { values, constants } = &mut inner.storage {
                    values.insert(symbol, value);
                    constants.insert(symbol);
                    return;
                }
                inner.enclosing.clone()
            };
            match parent {
                Some(parent) => env = parent,
                None => return,
            }
        }
    }

    pub fn define_const_token(&self, name: &Token, value: Object) {
        self.define_const_symbol(
            name.symbol().expect("token must have an interned symbol"),
            value,
        );
    }

    pub fn define_const_at(&self, index: usize, symbol: Symbol, value: Object) {
        let mut inner = self.0.borrow_mut();
        match &mut inner.storage {
            Storage::Slots { values, constants } => {
                if values.len() <= index {
                    values.resize(index + 1, None);
                }
                values[index] = Some(value);
                constants.insert(index);
            }
            Storage::Names { values, constants } => {
                values.insert(symbol, value);
                constants.insert(symbol);
            }
        }
    }

    pub fn assign_symbol(&self, symbol: Symbol, value: Object) -> Result<(), AssignError> {
        let mut env = self.clone();
        loop {
            let parent = {
                let mut inner = env.0.borrow_mut();
                if let Storage::Names { values, constants } = &mut inner.storage {
                    if constants.contains(&symbol) {
                        return Err(AssignError::Constant);
                    }
                    if let Some(slot) = values.get_mut(&symbol) {
                        *slot = value;
                        return Ok(());
                    }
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
        let inner = target.0.borrow();
        match &inner.storage {
            Storage::Names { values, .. } => values.get(&symbol).cloned(),
            Storage::Slots { .. } => None,
        }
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
        let Storage::Names { values, constants } = &mut inner.storage else {
            return Err(AssignError::NotFound);
        };
        if !values.contains_key(&symbol) {
            return Err(AssignError::NotFound);
        }
        if constants.contains(&symbol) {
            return Err(AssignError::Constant);
        }
        values.insert(symbol, value);
        Ok(())
    }

    /// Assigns a resolved local at `distance` frames up.
    pub fn assign_at(
        &self,
        distance: usize,
        index: usize,
        symbol: Symbol,
        value: Object,
    ) -> Result<(), AssignError> {
        let Some(target) = self.ancestor(distance) else {
            return Err(AssignError::NotFound);
        };
        let mut inner = target.0.borrow_mut();
        match &mut inner.storage {
            Storage::Slots { values, constants } => {
                let Some(slot) = values.get_mut(index) else {
                    return Err(AssignError::NotFound);
                };
                if slot.is_none() {
                    return Err(AssignError::NotFound);
                }
                if constants.contains(&index) {
                    return Err(AssignError::Constant);
                }
                *slot = Some(value);
                Ok(())
            }
            Storage::Names { values, constants } => {
                if !values.contains_key(&symbol) {
                    return Err(AssignError::NotFound);
                }
                if constants.contains(&symbol) {
                    return Err(AssignError::Constant);
                }
                values.insert(symbol, value);
                Ok(())
            }
        }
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
