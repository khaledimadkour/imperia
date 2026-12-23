use std::{
    any::Any,
    cell::RefCell,
    collections::HashMap,
    fmt::{Debug, Display},
    ops::Deref,
    rc::Rc,
};

use crate::{
    callable::Callable,
    error::{Diagnostic, ExecOutcome, RuntimeError},
    function::Function,
    interner::Symbol,
    token::{Object, Token},
};

/// Represents a native class in the interpreter, which can be instantiated and called.
#[derive(Clone)]
pub struct NativeClass {
    data: Rc<ClassData>,
}

/// Represents the data associated with a native class, including its name, fields, methods, supertypes, and initializer.
pub struct ClassData {
    pub name: String,
    pub fields: Vec<Symbol>,
    pub methods: HashMap<Symbol, Function>,
    pub supertypes: Vec<NativeClass>,
    all_fields: Vec<Symbol>,
    initializer: Option<Function>,
}

impl NativeClass {
    pub fn new(
        name: String,
        fields: Vec<Symbol>,
        methods: HashMap<Symbol, Function>,
        supertypes: Vec<NativeClass>,
    ) -> Self {
        let mut all_fields = fields.clone();
        for supertype in &supertypes {
            for field in supertype.all_fields_ref() {
                if !all_fields.contains(field) {
                    all_fields.push(*field);
                }
            }
        }
        let initializer = methods
            .values()
            .find(|method| method.is_initializer())
            .cloned();

        Self {
            data: Rc::new(ClassData {
                name,
                fields,
                methods,
                supertypes,
                all_fields,
                initializer,
            }),
        }
    }
}

impl NativeClass {
    pub fn find_method(&self, name: Symbol) -> Option<&Function> {
        if let Some(method) = self.methods.get(&name) {
            return Some(method);
        }
        for supertype in &self.supertypes {
            if let Some(method) = supertype.find_method(name) {
                return Some(method);
            }
        }
        None
    }

    pub fn matches_name(&self, name: &str) -> bool {
        self.name == name
            || self
                .supertypes
                .iter()
                .any(|supertype| supertype.matches_name(name))
    }

    pub fn has_field(&self, name: Symbol) -> bool {
        self.fields.contains(&name)
            || self
                .supertypes
                .iter()
                .any(|supertype| supertype.has_field(name))
    }

    pub fn all_fields(&self) -> Vec<Symbol> {
        self.all_fields.clone()
    }

    fn all_fields_ref(&self) -> &[Symbol] {
        &self.all_fields
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interner::Interner;

    #[test]
    fn inherited_fields_are_cached_in_declaration_order() {
        let mut interner = Interner::default();
        let base = interner.intern("base");
        let shared = interner.intern("shared");
        let child = interner.intern("child");

        let base_class = NativeClass::new(
            "Base".to_string(),
            vec![base, shared],
            HashMap::new(),
            vec![],
        );
        let child_class = NativeClass::new(
            "Child".to_string(),
            vec![child, shared],
            HashMap::new(),
            vec![base_class],
        );

        assert_eq!(child_class.all_fields(), [child, shared, base]);
    }
}

impl Deref for NativeClass {
    type Target = ClassData;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl Callable for NativeClass {
    fn arity(&self) -> usize {
        self.initializer
            .as_ref()
            .map_or(0, |initializer| initializer.arity())
    }

    fn call(
        &self,
        interpreter: &mut crate::interpreter::Interpreter,
        arguments: Vec<crate::token::Object>,
    ) -> Result<crate::token::Object, crate::error::ExecOutcome> {
        let instance = NativeInstance::new(self.clone());
        if let Some(initializer) = &self.initializer {
            initializer
                .bind(instance.clone())
                .call(interpreter, arguments)?;
        }
        Ok(crate::token::Object::Instance(Box::new(instance)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Debug for NativeClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}

impl Display for NativeClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}

impl PartialEq for NativeClass {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// Represents an instance of a native class, holding its class and field values.
#[derive(Clone)]
pub struct NativeInstance {
    pub class: NativeClass,
    pub fields: Rc<RefCell<HashMap<Symbol, Object>>>,
}

impl NativeInstance {
    pub fn new(class: NativeClass) -> Self {
        let mut fields = HashMap::new();
        for field in class.all_fields_ref() {
            fields.insert(*field, Object::Void);
        }
        Self {
            class,
            fields: Rc::new(RefCell::new(fields)),
        }
    }

    pub fn get(&self, name: &Token) -> Result<Object, ExecOutcome> {
        let symbol = name
            .interned_symbol();
        if let Some(value) = self.get_symbol(symbol) {
            return Ok(value);
        }
        if let Some(method) = self.class.find_method(symbol) {
            let bound = method.bind(self.clone());
            return Ok(Object::Callable(crate::callable::CallableObject {
                func: Rc::new(bound),
            }));
        }
        Err(Diagnostic::Runtime(RuntimeError::new(
            name.clone(),
            &format!("Undefined property '{}'.", name.lexeme()),
        ))
        .into())
    }

    pub fn get_symbol(&self, symbol: Symbol) -> Option<Object> {
        self.fields.borrow().get(&symbol).cloned()
    }

    pub fn set(&self, name: &Token, value: Object) -> Result<(), ExecOutcome> {
        let symbol = name
            .interned_symbol();
        if !self.fields.borrow().contains_key(&symbol) && !self.class.has_field(symbol) {
            return Err(Diagnostic::Runtime(RuntimeError::new(
                name.clone(),
                &format!("Undefined property '{}'.", name.lexeme()),
            ))
            .into());
        }
        self.set_symbol(symbol, value);
        Ok(())
    }

    pub fn set_symbol(&self, symbol: Symbol, value: Object) {
        self.fields.borrow_mut().insert(symbol, value);
    }

    pub fn get_field(&self, symbol: Symbol) -> Option<Object> {
        self.fields.borrow().get(&symbol).cloned()
    }
}

impl Debug for NativeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} instance", self.class.name)
    }
}

impl Display for NativeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} instance", self.class.name)
    }
}

impl PartialEq for NativeInstance {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.fields, &other.fields)
    }
}
