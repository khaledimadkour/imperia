use std::{any::Any, fmt::Debug, fmt::Display, ops::Deref, rc::Rc};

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

/// Represents a function in the interpreter, which can be called and may have a closure environment.
#[derive(Clone)]
pub struct Function {
    data: Rc<FunctionData>,
    pub closure: Env,
}

/// Represents the data associated with a function, including its declaration and whether it is an initializer.
pub struct FunctionData {
    declaration: Rc<statement::Function>,
    is_initializer: bool,
}

impl Function {
    pub fn new(declaration: Rc<statement::Function>, closure: Env, is_initializer: bool) -> Self {
        Self {
            data: Rc::new(FunctionData {
                declaration,
                is_initializer,
            }),
            closure,
        }
    }

    pub fn is_initializer(&self) -> bool {
        self.is_initializer
    }

    fn is_self_param(param: &Param) -> bool {
        matches!(param.datatype, DataType::SelfType(_)) || param.name.lexeme() == "Self"
    }

    pub fn bind(&self, receiver: NativeInstance) -> BoundMethod {
        BoundMethod {
            receiver,
            method: self.clone(),
        }
    }

    fn call_with_receiver(
        &self,
        interpreter: &mut crate::interpreter::Interpreter,
        arguments: Vec<Object>,
        receiver: Option<&NativeInstance>,
    ) -> Result<Object, ExecOutcome> {
        let environment: Env = match receiver {
            Some(_) => Env::new_method(self.closure.clone()),
            None => Env::new(self.closure.clone()),
        };
        if let Some(receiver) = receiver {
            environment.define_at(
                0,
                interpreter.self_symbol(),
                Object::Instance(Box::new(receiver.clone())),
            );
        }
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
            let symbol = param
                .name
                .interned_symbol();
            environment.define_at(
                param
                    .slot
                    .get()
                    .expect("parameter must have a resolved slot"),
                symbol,
                argument.clone(),
            );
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
            receiver
                .cloned()
                .map(|receiver| Object::Instance(Box::new(receiver)))
                .ok_or_else(|| {
                    Diagnostic::Runtime(RuntimeError::new(
                        self.declaration.name.clone(),
                        "Initializer called without a receiver.",
                    ))
                    .into()
                })
        } else {
            Ok(value)
        }
    }
}

impl Deref for Function {
    type Target = FunctionData;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

/// Represents a method that has been bound to a specific instance, allowing it to be called with that instance as the receiver.
pub struct BoundMethod {
    receiver: NativeInstance,
    method: Function,
}

impl Callable for BoundMethod {
    fn arity(&self) -> usize {
        self.method.arity()
    }

    fn call(
        &self,
        interpreter: &mut crate::interpreter::Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome> {
        self.method
            .call_with_receiver(interpreter, arguments, Some(&self.receiver))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Debug for BoundMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<bound {}>", self.method.declaration.name.lexeme())
    }
}

impl Display for BoundMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<bound {}>", self.method.declaration.name.lexeme())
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
        self.call_with_receiver(interpreter, arguments, None)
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
