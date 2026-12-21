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
    token::{Object, Token},
};

#[derive(Clone)]
pub struct NativeClass {
    data: Rc<ClassData>,
}

pub struct ClassData {
    pub name: String,
    pub fields: Vec<String>,
    pub methods: HashMap<String, Function>,
    pub supertypes: Vec<NativeClass>,
    all_fields: Vec<String>,
}

impl NativeClass {
    pub fn new(
        name: String,
        fields: Vec<String>,
        methods: HashMap<String, Function>,
        supertypes: Vec<NativeClass>,
    ) -> Self {
        let mut all_fields = fields.clone();
        for supertype in &supertypes {
            for field in supertype.all_fields_ref() {
                if !all_fields.contains(field) {
                    all_fields.push(field.clone());
                }
            }
        }

        Self {
            data: Rc::new(ClassData {
                name,
                fields,
                methods,
                supertypes,
                all_fields,
            }),
        }
    }
}

impl NativeClass {
    pub fn find_method(&self, name: &str) -> Option<&Function> {
        if let Some(method) = self.methods.get(name) {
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

    pub fn has_field(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f == name) || self.supertypes.iter().any(|s| s.has_field(name))
    }

    pub fn all_fields(&self) -> Vec<String> {
        self.all_fields.clone()
    }

    fn all_fields_ref(&self) -> &[String] {
        &self.all_fields
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_fields_are_cached_in_declaration_order() {
        let base = NativeClass::new(
            "Base".to_string(),
            vec!["base".to_string(), "shared".to_string()],
            HashMap::new(),
            vec![],
        );
        let child = NativeClass::new(
            "Child".to_string(),
            vec!["child".to_string(), "shared".to_string()],
            HashMap::new(),
            vec![base],
        );

        assert_eq!(child.all_fields(), ["child", "shared", "base"]);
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
        if let Some(initializer) = self.find_method("init") {
            return initializer.arity();
        }
        0
    }

    fn call(
        &self,
        interpreter: &mut crate::interpreter::Interpreter,
        arguments: Vec<crate::token::Object>,
    ) -> Result<crate::token::Object, crate::error::ExecOutcome> {
        let instance = NativeInstance::new(self.clone());
        if let Some(initializer) = self.find_method("init") {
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

#[derive(Clone)]
pub struct NativeInstance {
    pub class: NativeClass,
    pub fields: Rc<RefCell<HashMap<String, Object>>>,
}

impl NativeInstance {
    pub fn new(class: NativeClass) -> Self {
        let mut fields = HashMap::new();
        for field in class.all_fields_ref() {
            fields.insert(field.clone(), Object::Void);
        }
        Self {
            class,
            fields: Rc::new(RefCell::new(fields)),
        }
    }

    pub fn get(&self, name: &Token) -> Result<Object, ExecOutcome> {
        if let Some(value) = self.fields.borrow().get(name.lexeme()) {
            return Ok(value.clone());
        }
        if let Some(method) = self.class.find_method(name.lexeme()) {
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

    pub fn set(&self, name: &Token, value: Object) -> Result<(), ExecOutcome> {
        let mut fields = self.fields.borrow_mut();
        if !fields.contains_key(name.lexeme()) && !self.class.has_field(name.lexeme()) {
            return Err(Diagnostic::Runtime(RuntimeError::new(
                name.clone(),
                &format!("Undefined property '{}'.", name.lexeme()),
            ))
            .into());
        }
        fields.insert(name.lexeme().to_string(), value);
        Ok(())
    }

    pub fn get_field(&self, name: &str) -> Option<Object> {
        self.fields.borrow().get(name).cloned()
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
