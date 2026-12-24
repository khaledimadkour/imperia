use ordered_float::OrderedFloat;
use std::{
    any::Any,
    collections::HashMap,
    fmt::{Debug, Display},
    rc::Rc,
};

use crate::{
    callable::Callable,
    datatype::{DataType, PrimitiveDataType},
    error::{Diagnostic, ExecOutcome, RuntimeError},
    interpreter::Interpreter,
    token::{ForeignValue, Object, Token},
};

/// A Rust value that can be handed to Imperia.
pub trait IntoObject {
    fn datatype() -> DataType;
    fn into_object(self) -> Result<Object, String>;
}

/// A Rust value that can be received from Imperia.
pub trait FromObject: Sized {
    fn datatype() -> DataType;
    fn from_object(object: Object) -> Result<Self, String>;
}

fn token(lexeme: &str) -> Token {
    Token::identifier(lexeme.to_string())
}

fn primitive(lexeme: &str, primitive: PrimitiveDataType) -> DataType {
    DataType::Primitive(token(lexeme), primitive)
}

fn type_name(object: &Object) -> &'static str {
    match object {
        Object::String(_) => "Str",
        Object::Char(_) => "Char",
        Object::Integer(_) => "Int",
        Object::Float(_) => "Float",
        Object::Boolean(_) => "Bool",
        Object::Array(_) => "Array",
        Object::Tuple(_) => "Tuple",
        Object::Map(_) => "Map",
        Object::Callable(_) => "Function",
        Object::Instance(_) => "Instance",
        Object::EnumType(_) => "Enum",
        Object::EnumConstructor(_, _) => "EnumConstructor",
        Object::EnumValue(_) => "EnumValue",
        Object::Foreign(_) => "Foreign",
        Object::Void => "Void",
    }
}

impl IntoObject for Object {
    fn datatype() -> DataType {
        DataType::Named(
            token("Unknown"),
            crate::datatype::Path {
                segments: vec![token("Unknown")],
            },
            vec![],
        )
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(self)
    }
}

impl FromObject for Object {
    fn datatype() -> DataType {
        <Object as IntoObject>::datatype()
    }

    fn from_object(object: Object) -> Result<Self, String> {
        Ok(object)
    }
}

impl IntoObject for ForeignValue {
    fn datatype() -> DataType {
        primitive("Foreign", PrimitiveDataType::Foreign)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Foreign(self))
    }
}

impl FromObject for ForeignValue {
    fn datatype() -> DataType {
        primitive("Foreign", PrimitiveDataType::Foreign)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Foreign(value) => Ok(value),
            other => Err(format!(
                "Expected Foreign argument, got {}.",
                type_name(&other)
            )),
        }
    }
}

impl IntoObject for () {
    fn datatype() -> DataType {
        primitive("Void", PrimitiveDataType::Void)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Void)
    }
}

impl FromObject for () {
    fn datatype() -> DataType {
        primitive("Void", PrimitiveDataType::Void)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Void => Ok(()),
            other => Err(format!(
                "Expected Void argument, got {}.",
                type_name(&other)
            )),
        }
    }
}

impl IntoObject for bool {
    fn datatype() -> DataType {
        primitive("Bool", PrimitiveDataType::Bool)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Boolean(self))
    }
}

impl FromObject for bool {
    fn datatype() -> DataType {
        primitive("Bool", PrimitiveDataType::Bool)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Boolean(value) => Ok(value),
            other => Err(format!(
                "Expected Bool argument, got {}.",
                type_name(&other)
            )),
        }
    }
}

impl IntoObject for i64 {
    fn datatype() -> DataType {
        primitive("Int", PrimitiveDataType::Int)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Integer(self))
    }
}

impl FromObject for i64 {
    fn datatype() -> DataType {
        primitive("Int", PrimitiveDataType::Int)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Integer(value) => Ok(value),
            Object::Float(value) => Ok(value.into_inner() as i64),
            Object::Char(value) => Ok(value as u32 as i64),
            Object::Boolean(value) => Ok(if value { 1 } else { 0 }),
            other => Err(format!("Expected Int argument, got {}.", type_name(&other))),
        }
    }
}

impl IntoObject for i32 {
    fn datatype() -> DataType {
        <i64 as IntoObject>::datatype()
    }

    fn into_object(self) -> Result<Object, String> {
        (self as i64).into_object()
    }
}

impl FromObject for i32 {
    fn datatype() -> DataType {
        <i64 as FromObject>::datatype()
    }

    fn from_object(object: Object) -> Result<Self, String> {
        i64::from_object(object).map(|value| value as i32)
    }
}

impl IntoObject for usize {
    fn datatype() -> DataType {
        <i64 as IntoObject>::datatype()
    }

    fn into_object(self) -> Result<Object, String> {
        (self as i64).into_object()
    }
}

impl FromObject for usize {
    fn datatype() -> DataType {
        <i64 as FromObject>::datatype()
    }

    fn from_object(object: Object) -> Result<Self, String> {
        let value = i64::from_object(object)?;
        usize::try_from(value).map_err(|_| format!("Expected a non-negative Int, got {}.", value))
    }
}

impl IntoObject for f64 {
    fn datatype() -> DataType {
        primitive("Float64", PrimitiveDataType::Float64)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Float(OrderedFloat(self)))
    }
}

impl FromObject for f64 {
    fn datatype() -> DataType {
        primitive("Float64", PrimitiveDataType::Float64)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Float(value) => Ok(value.into_inner()),
            Object::Integer(value) => Ok(value as f64),
            other => Err(format!(
                "Expected Float argument, got {}.",
                type_name(&other)
            )),
        }
    }
}

impl IntoObject for char {
    fn datatype() -> DataType {
        primitive("Char", PrimitiveDataType::Char)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::Char(self))
    }
}

impl FromObject for char {
    fn datatype() -> DataType {
        primitive("Char", PrimitiveDataType::Char)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::Char(value) => Ok(value),
            Object::String(value) if value.chars().count() == 1 => {
                Ok(value.chars().next().unwrap())
            }
            other => Err(format!(
                "Expected Char argument, got {}.",
                type_name(&other)
            )),
        }
    }
}

impl IntoObject for String {
    fn datatype() -> DataType {
        primitive("Str", PrimitiveDataType::Str)
    }

    fn into_object(self) -> Result<Object, String> {
        Ok(Object::String(self))
    }
}

impl FromObject for String {
    fn datatype() -> DataType {
        primitive("Str", PrimitiveDataType::Str)
    }

    fn from_object(object: Object) -> Result<Self, String> {
        match object {
            Object::String(value) => Ok(value),
            Object::Char(value) => Ok(value.to_string()),
            other => Err(format!("Expected Str argument, got {}.", type_name(&other))),
        }
    }
}

impl<T: IntoObject> IntoObject for Result<T, String> {
    fn datatype() -> DataType {
        T::datatype()
    }

    fn into_object(self) -> Result<Object, String> {
        self?.into_object()
    }
}

impl<T: IntoObject> IntoObject for Result<T, ExecOutcome> {
    fn datatype() -> DataType {
        T::datatype()
    }

    fn into_object(self) -> Result<Object, String> {
        match self {
            Ok(value) => value.into_object(),
            Err(ExecOutcome::Diagnostic(diagnostic)) => Err(diagnostic.to_string()),
            Err(ExecOutcome::ControlFlow(_)) => {
                Err("Native functions cannot return control-flow signals.".to_string())
            }
        }
    }
}

/// A Rust closure that can be registered as an Imperia function.
pub trait NativeFn<Args, R> {
    fn param_types() -> Vec<DataType>;
    fn return_type() -> DataType;
    fn invoke(
        &self,
        interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, String>;
}

macro_rules! impl_native_fn {
    ($($arg:ident),*) => {
        impl<F, R, $($arg),*> NativeFn<($($arg,)*), R> for F
        where
            F: Fn($($arg),*) -> R + 'static,
            $($arg: FromObject,)*
            R: IntoObject,
        {
            fn param_types() -> Vec<DataType> {
                vec![$($arg::datatype()),*]
            }

            fn return_type() -> DataType {
                R::datatype()
            }

            #[allow(unused_mut, unused_variables, non_snake_case)]
            fn invoke(&self, _interpreter: &mut Interpreter, arguments: Vec<Object>) -> Result<Object, String> {
                let mut arguments = arguments.into_iter();
                $(
                    let $arg = match arguments.next() {
                        Some(argument) => $arg::from_object(argument)?,
                        None => return Err("Missing argument.".to_string()),
                    };
                )*
                let result = self($($arg),*);
                result.into_object()
            }
        }
    };
}

impl_native_fn!();
impl_native_fn!(A);
impl_native_fn!(A, B);
impl_native_fn!(A, B, C);
impl_native_fn!(A, B, C, D);
impl_native_fn!(A, B, C, D, E);
impl_native_fn!(A, B, C, D, E, G);

/// Internal error returned by a native function implementation.
///
/// Ordinary native callbacks report a message that is located at the Imperia
/// call site. Native plugins may instead preserve a structured diagnostic
/// produced while the plugin called back into a script callable.
#[derive(Debug)]
pub(crate) enum NativeCallError {
    Message(String),
    Diagnostic(Diagnostic),
}

impl From<String> for NativeCallError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

type Callback =
    Rc<dyn Fn(&mut Interpreter, Vec<Object>) -> Result<Object, NativeCallError>>;

#[derive(Clone)]
pub struct NativeFunction {
    pub name: String,
    pub params: Vec<DataType>,
    pub ret: DataType,
    callback: Callback,
}

impl NativeFunction {
    fn token(&self) -> Token {
        Token::identifier(self.name.clone())
    }

    fn location(&self, interpreter: &Interpreter) -> Token {
        interpreter
            .current_call_token()
            .cloned()
            .unwrap_or_else(|| self.token())
    }
}

impl Callable for NativeFunction {
    fn arity(&self) -> usize {
        self.params.len()
    }

    fn call(
        &self,
        interpreter: &mut Interpreter,
        arguments: Vec<Object>,
    ) -> Result<Object, ExecOutcome> {
        if arguments.len() != self.params.len() {
            return Err(Diagnostic::Runtime(RuntimeError::new(
                self.location(interpreter),
                &format!(
                    "Expected {} argument(s) but got {}.",
                    self.params.len(),
                    arguments.len()
                ),
            ))
            .into());
        }
        match (self.callback)(interpreter, arguments) {
            Ok(value) => Ok(value),
            Err(NativeCallError::Message(message)) => {
                Err(Diagnostic::Runtime(RuntimeError::new(
                    self.location(interpreter),
                    &message,
                ))
                .into())
            }
            Err(NativeCallError::Diagnostic(diagnostic)) => Err(diagnostic.into()),
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Debug for NativeFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<native fn {}>", self.name)
    }
}

impl Display for NativeFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<native fn {}>", self.name)
    }
}

#[derive(Clone)]
pub struct NativeConst {
    pub name: String,
    pub value: Object,
    pub datatype: DataType,
}

impl Debug for NativeConst {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} = {}", self.name, self.value)
    }
}

/// A compiled-in module. Modules may contain functions, constants, and
/// other modules.
#[derive(Clone)]
pub struct Module {
    name: String,
    functions: Vec<NativeFunction>,
    consts: Vec<NativeConst>,
    modules: Vec<Module>,
}

impl Debug for Module {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Module({})", self.name)
    }
}

impl Module {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            functions: vec![],
            consts: vec![],
            modules: vec![],
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn functions(&self) -> &[NativeFunction] {
        &self.functions
    }

    pub fn consts(&self) -> &[NativeConst] {
        &self.consts
    }

    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// Registers a function, inferring its Imperia signature from the Rust
    /// closure's argument and return types.
    pub fn func<F, Args, R>(&mut self, name: &str, function: F) -> &mut Self
    where
        F: NativeFn<Args, R> + 'static,
        Args: 'static,
        R: 'static,
    {
        self.functions.push(NativeFunction {
            name: name.to_string(),
            params: F::param_types(),
            ret: F::return_type(),
            callback: Rc::new(move |interpreter, arguments| {
                function
                    .invoke(interpreter, arguments)
                    .map_err(NativeCallError::Message)
            }),
        });
        self
    }

    pub fn raw_func<F>(
        &mut self,
        name: &str,
        params: Vec<DataType>,
        ret: DataType,
        callback: F,
    ) -> &mut Self
    where
        F: Fn(&mut Interpreter, Vec<Object>) -> Result<Object, String> + 'static,
    {
        self.raw_func_structured(name, params, ret, move |interpreter, arguments| {
            callback(interpreter, arguments).map_err(NativeCallError::Message)
        })
    }

    pub(crate) fn raw_func_structured<F>(
        &mut self,
        name: &str,
        params: Vec<DataType>,
        ret: DataType,
        callback: F,
    ) -> &mut Self
    where
        F: Fn(&mut Interpreter, Vec<Object>) -> Result<Object, NativeCallError> + 'static,
    {
        self.functions.push(NativeFunction {
            name: name.to_string(),
            params,
            ret,
            callback: Rc::new(callback),
        });
        self
    }

    /// Registers a constant.
    pub fn constant<T: IntoObject>(&mut self, name: &str, value: T) -> &mut Self {
        let datatype = T::datatype();
        if let Ok(value) = value.into_object() {
            self.consts.push(NativeConst {
                name: name.to_string(),
                value,
                datatype,
            });
        }
        self
    }

    /// Registers a nested module.
    #[allow(dead_code)]
    pub fn module(&mut self, module: Module) -> &mut Self {
        self.modules.push(module);
        self
    }

    /// Flattens this module and all nested modules into `out`, keyed by
    /// dotted name (for example `Math` or `Math.Trig`).
    pub fn flatten(&self, prefix: &str, out: &mut HashMap<String, Module>) {
        let full = if prefix.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", prefix, self.name)
        };
        out.insert(full.clone(), self.clone());
        for nested in &self.modules {
            nested.flatten(&full, out);
        }
    }
}

/// The modules shipped with the interpreter.
pub fn builtin_modules() -> Vec<Module> {
    vec![math_module(), io_module(), time_module()]
}

fn math_module() -> Module {
    let mut math = Module::new("Math");
    math.constant("PI", std::f64::consts::PI)
        .constant("E", std::f64::consts::E)
        .constant("TAU", std::f64::consts::TAU)
        .constant("INFINITY", f64::INFINITY)
        .constant("NAN", f64::NAN)
        .func("sqrt", |x: f64| x.sqrt())
        .func("abs", |x: f64| x.abs())
        .func("floor", |x: f64| x.floor() as i64)
        .func("ceil", |x: f64| x.ceil() as i64)
        .func("round", |x: f64| x.round() as i64)
        .func("trunc", |x: f64| x.trunc() as i64)
        .func("pow", |base: f64, exponent: f64| base.powf(exponent))
        .func("min", |a: f64, b: f64| a.min(b))
        .func("max", |a: f64, b: f64| a.max(b))
        .func("clamp", |x: f64, low: f64, high: f64| x.clamp(low, high))
        .func("hypot", |a: f64, b: f64| a.hypot(b))
        .func("sin", |x: f64| x.sin())
        .func("cos", |x: f64| x.cos())
        .func("tan", |x: f64| x.tan())
        .func("asin", |x: f64| x.asin())
        .func("acos", |x: f64| x.acos())
        .func("atan", |x: f64| x.atan())
        .func("atan2", |y: f64, x: f64| y.atan2(x))
        .func("ln", |x: f64| x.ln())
        .func("log10", |x: f64| x.log10())
        .func("log2", |x: f64| x.log2())
        .func("exp", |x: f64| x.exp())
        .func("gcd", |a: i64, b: i64| gcd(a, b))
        .func("is_prime", |n: i64| is_prime(n));
    math
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

fn is_prime(n: i64) -> bool {
    if n < 2 {
        return false;
    }
    if n % 2 == 0 {
        return n == 2;
    }
    let mut divisor = 3;
    while divisor * divisor <= n {
        if n % divisor == 0 {
            return false;
        }
        divisor += 2;
    }
    true
}

fn io_module() -> Module {
    let mut io = Module::new("IO");
    io.func("write", |text: String| {
        use std::io::Write;
        print!("{}", text);
        let _ = std::io::stdout().flush();
    })
    .func("write_line", |text: String| {
        use std::io::Write;
        println!("{}", text);
        let _ = std::io::stdout().flush();
    })
    .func("read_line", || {
        use std::io::BufRead;
        let mut line = String::new();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(_) => line.trim_end_matches(['\n', '\r']).to_string(),
            Err(_) => String::new(),
        }
    })
    .func("read_file", |path: String| {
        std::fs::read_to_string(&path).map_err(|error| format!("Cannot read '{}': {}", path, error))
    })
    .func("write_file", |path: String, contents: String| {
        std::fs::write(&path, contents)
            .map(|_| ())
            .map_err(|error| format!("Cannot write '{}': {}", path, error))
    })
    .func("exists", |path: String| {
        std::path::Path::new(&path).exists()
    })
    .func("remove", |path: String| {
        std::fs::remove_file(&path)
            .map(|_| ())
            .map_err(|error| format!("Cannot remove '{}': {}", path, error))
    });
    io
}

fn time_module() -> Module {
    let mut time = Module::new("Time");
    time.func("now", || unix_duration().as_secs() as i64)
        .func("millis", || unix_duration().as_millis() as i64)
        .func("nanos", || unix_duration().as_nanos() as i64)
        .func("sleep", |millis: i64| {
            if millis > 0 {
                std::thread::sleep(std::time::Duration::from_millis(millis as u64));
            }
        });
    time
}

fn unix_duration() -> std::time::Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}
