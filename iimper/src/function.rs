use std::{any::Any, fmt::Debug, fmt::Display};

use crate::{
    callable::Callable,
    class::NativeInstance,
    datatype::DataType,
    environment::Env,
    error::{Error, RuntimeError},
    statement,
    statement::{Param, Statement},
    token::Object,
};

#[derive(Clone)]
pub struct Function {
    pub declaration: statement::Function,
    pub closure: Env,
    pub is_initializer: bool,
}

impl Function {
    pub fn bind(&self, instance: NativeInstance) -> Self {
        let environment = Env::new(Some(self.closure.clone()));
        environment.define("Self".to_string(), Object::Instance(instance));
        Function {
            declaration: self.declaration.clone(),
            closure: environment,
            is_initializer: self.is_initializer,
        }
    }

    fn is_self_param(param: &Param) -> bool {
        matches!(param.datatype, DataType::SelfType(_)) || param.name.lexeme() == "Self"
    }

    fn bound_self(&self) -> Result<Object, Error> {
        self.closure.get("Self").ok_or_else(|| {
            Error::Runtime(Box::new(RuntimeError::new(
                self.declaration.name.clone(),
                "Undefined 'Self'.",
            )))
        })
    }
}

impl Callable for Function {
    fn arity(&self) -> usize {
        self.declaration
            .params
            .iter()
            .filter(|param| !Self::is_self_param(param))
            .count()
    }

    fn call(
        &self,
        interpreter: &mut crate::interpreter::Interpreter,
        arguments: Vec<crate::token::Object>,
    ) -> Result<crate::token::Object, Error> {
        let environment: Env = Env::new(Some(self.closure.clone()));
        let mut argument_index = 0;
        for param in &self.declaration.params {
            if Self::is_self_param(param) {
                continue;
            }
            let Some(argument) = arguments.get(argument_index) else {
                return Err(Error::Runtime(Box::new(RuntimeError::new(
                    self.declaration.name.clone(),
                    "Wrong number of arguments.",
                ))));
            };
            environment.define(param.name.lexeme().clone(), argument.clone());
            argument_index += 1;
        }
        if argument_index != arguments.len() {
            return Err(Error::Runtime(Box::new(RuntimeError::new(
                self.declaration.name.clone(),
                "Wrong number of arguments.",
            ))));
        }

        let result = match self.declaration.body.as_ref() {
            Statement::Block(block) => interpreter.execute_block(block, environment),
            Statement::Expr(expr) => interpreter.evaluate_in_env(&expr.expression, environment),
            _ => Err(Error::Runtime(Box::new(RuntimeError::new(
                self.declaration.name.clone(),
                "Expect block.",
            )))),
        };

        match result {
            Ok(value) => {
                if self.is_initializer {
                    self.bound_self()
                } else {
                    Ok(value)
                }
            }
            Err(Error::ReturnSignal(value)) => {
                if self.is_initializer {
                    self.bound_self()
                } else {
                    Ok(*value)
                }
            }
            Err(e) => Err(e),
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Debug for Function {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<fn {}>", self.declaration.name.lexeme())
    }
}

impl Display for Function {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<fn {}>", self.declaration.name.lexeme())
    }
}

impl PartialEq for Function {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}
