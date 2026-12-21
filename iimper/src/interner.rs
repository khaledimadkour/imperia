use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Symbol(u32);

#[derive(Debug, Default)]
pub struct Interner {
    symbol_count: u32,
    indices: HashMap<Arc<str>, Symbol>,
}

pub type SharedInterner = Rc<RefCell<Interner>>;

impl Interner {
    pub fn shared() -> SharedInterner {
        Rc::new(RefCell::new(Self::default()))
    }

    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(symbol) = self.indices.get(text) {
            return *symbol;
        }

        let symbol = Symbol(self.symbol_count);
        self.symbol_count = self
            .symbol_count
            .checked_add(1)
            .expect("symbol table exceeds u32 capacity");
        self.indices.insert(Arc::from(text), symbol);
        symbol
    }

    pub fn lookup(&self, text: &str) -> Option<Symbol> {
        self.indices.get(text).copied()
    }
}
