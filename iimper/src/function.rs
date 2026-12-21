use std::{any::Any, fmt::Debug, fmt::Display};

use crate::{
    callable::Callable,
    class::NativeInstance,
    datatype::DataType,
    environment::Env,
    error::{ControlFlowSignal, Diagnostic, ExecOutcome, RuntimeError},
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
        environment.define("Self".to_string(), Object::Instance(Box::new(instance)));
        Function {
            declaration: self.declaration.clone(),
            closure: environment,
            is_initializer: self.is_initializer,
        }
    }

    fn is_self_param(param: &Param) -> bool {
        matches!(param.datatype, DataType::SelfType(_)) || param.name.lexeme() == "Self"
    }

    fn bound_self(&self) -> Result<Object, Diagnostic> {
        self.closure.get("Self").ok_or_else(|| {
            Diagnostic::Runtime(RuntimeError::new(
                self.declaration.name.clone(),
                "Undefined 'Self'.",
            ))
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
    ) -> Result<crate::token::Object, ExecOutcome> {
        let environment: Env = Env::new(Some(self.closure.clone()));
        let mut argument_index = 0;
        for param in &self.declaration.params {
            if Self::is_self_param(param) {
                continue;
            }
            let Some(argument) = arguments.get(argument_index) else {
                return Err(Diagnostic::Runtime(RuntimeError::new(
                    self.declaration.name.clone(),
                    "Wrong number of arguments.",
                ))
                .into());
            };
            environment.define(param.name.lexeme().to_owned(), argument.clone());
            argument_index += 1;
        }
        if argument_index != arguments.len() {
            return Err(Diagnostic::Runtime(RuntimeError::new(
                self.declaration.name.clone(),
                "Wrong number of arguments.",
            ))
            .into());
        }

        let result = match self.declaration.body.as_ref() {
            Statement::Block(block) => interpreter.execute_block(block, environment),
            Statement::Expr(expr) => interpreter.evaluate_in_env(&expr.expression, environment),
            _ => Err(Diagnostic::Runtime(RuntimeError::new(
                self.declaration.name.clone(),
                "Expect block.",
            ))
            .into()),
        };

        let value = match result {
            Ok(value) => value,
            Err(ExecOutcome::ControlFlow(ControlFlowSignal::Return(value))) => value,
            Err(ExecOutcome::ControlFlow(
                ControlFlowSignal::Break | ControlFlowSignal::Continue,
            )) => {
                return Err(Diagnostic::Runtime(RuntimeError::new(
                    self.declaration.name.clone(),
                    "Loop control signal escaped function.",
                ))
                .into());
            }
            Err(error) => return Err(error),
        };
        if self.is_initializer {
            self.bound_self().map_err(Into::into)
        } else {
            Ok(value)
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
