use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Represents a symbol in the interner, which is a unique identifier for a string.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Symbol(u32);

impl Symbol {
    pub fn index(self) -> u32 {
        self.0
    }
}

/// Represents an interner that manages the mapping between strings and unique symbols.
#[derive(Debug, Default)]
pub struct Interner {
    symbol_count: u32,
    symbols: Vec<Rc<str>>,
    indices: HashMap<Rc<str>, Symbol>,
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
        let text = Rc::<str>::from(text);
        self.symbols.push(Rc::clone(&text));
        self.indices.insert(text, symbol);
        symbol
    }

    pub fn lookup(&self, text: &str) -> Option<Symbol> {
        self.indices.get(text).copied()
    }

    pub fn resolve(&self, symbol: Symbol) -> &str {
        self.symbols
            .get(symbol.0 as usize)
            .map(Rc::as_ref)
            .expect("symbol does not belong to this interner")
    }
}
