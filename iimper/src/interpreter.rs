use ordered_float::OrderedFloat;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use crate::{
    Imperia,
    callable::CallableObject,
    class::{NativeClass, NativeInstance},
    datatype::{DataType, Path as TypePath, PrimitiveDataType},
    environment::Env,
    error::{Error, ParseError, RuntimeError, TypeError, AssignError},
    expression::{self, Expression, InterpolationPart},
    function::Function,
    native::{self, Module},
    pattern::Pattern,
    statement::{self, Block, CatchClause},
    token::{EnumDef, EnumValue, Object, Token},
    token_type::TokenType,
};

#[derive(Debug)]
pub struct Interpreter {
    environment: Env,
    pub locals: HashMap<ExprId, usize>,
    globals: Env,
    aliases: HashMap<String, (Vec<String>, DataType)>,
    pending_consts: HashMap<String, PendingConst>,
    config: Config,
    library_roots: Vec<PathBuf>,
    native_modules: HashMap<String, Module>,
    module_asts: HashMap<PathBuf, Vec<statement::Statement>>,
    module_values: HashMap<PathBuf, Object>,
    loading_modules: Vec<PathBuf>,
    library_sources: HashMap<PathBuf, String>,
}

#[derive(Debug)]
enum PendingConst {
    Unresolved(DataType, Arc<Expression>, Token),
    Evaluating,
    Done,
}

enum Target {
    Local(usize, String, Token),
    Global(String, Token),
    Field(NativeInstance, Token),
    Index(Object, i64, Token),
}

impl Interpreter {
    pub fn new(print_expressions: bool) -> Self {
        let globals = Env::new(None);
        let mut native_modules = HashMap::new();
        for module in native::builtin_modules() {
            module.flatten("", &mut native_modules);
        }
        let mut library_roots = vec![];
        if let Ok(directory) = std::env::current_dir() {
            library_roots.push(directory);
        }
        if let Ok(paths) = std::env::var("IMPERIA_PATH") {
            for entry in paths.split(':').filter(|entry| !entry.is_empty()) {
                library_roots.push(PathBuf::from(entry));
            }
        }
        Self {
            environment: globals.clone(),
            locals: HashMap::new(),
            globals,
            aliases: HashMap::new(),
            pending_consts: HashMap::new(),
            config: Config {
                print_expressions,
                is_program: false,
            },
            library_roots,
            native_modules,
            module_asts: HashMap::new(),
            module_values: HashMap::new(),
            loading_modules: vec![],
            library_sources: HashMap::new(),
        }
    }

    pub fn add_library_root(&mut self, directory: PathBuf) {
        if !self.library_roots.contains(&directory) {
            self.library_roots.insert(0, directory);
        }
    }

    fn native_path(name: &str) -> PathBuf {
        PathBuf::from(format!("native:{}", name))
    }

    fn native_module_name(path: &Path) -> Option<String> {
        path.to_string_lossy()
            .strip_prefix("native:")
            .map(|name| name.to_string())
    }

    fn find_native_module(&self, name: &str) -> Option<(String, Module)> {
        if let Some(module) = self.native_modules.get(name) {
            return Some((name.to_string(), module.clone()));
        }
        for (key, module) in &self.native_modules {
            if key.eq_ignore_ascii_case(name) {
                return Some((key.clone(), module.clone()));
            }
        }
        None
    }

    /// Resolves an `Invoke` path to either a compiled-in module or an
    /// Imperia library file.
    pub fn find_library(&self, segments: &[Token]) -> Option<PathBuf> {
        let name = segments
            .iter()
            .map(|token| token.lexeme().clone())
            .collect::<Vec<_>>()
            .join(".");
        if let Some((canonical, _)) = self.find_native_module(&name) {
            return Some(Self::native_path(&canonical));
        }
        if !name.contains('.') {
            let mut matches: Vec<String> = self
                .native_modules
                .keys()
                .filter(|key| {
                    key.rsplit('.')
                        .next()
                        .is_some_and(|last| last.eq_ignore_ascii_case(&name))
                })
                .cloned()
                .collect();
            matches.sort();
            if let Some(canonical) = matches.first() {
                return Some(Self::native_path(canonical));
            }
        }
        let relative = segments
            .iter()
            .map(|token| token.lexeme().clone())
            .collect::<Vec<_>>()
            .join("/");
        let mut roots = self.library_roots.clone();
        for source in self.module_asts.keys() {
            if let Some(parent) = source.parent() {
                if !parent.as_os_str().is_empty() {
                    roots.push(parent.to_path_buf());
                }
            }
        }
        let mut seen = HashSet::new();
        for root in roots {
            if !seen.insert(root.clone()) {
                continue;
            }
            let candidates = [
                root.join(format!("{}.impr", relative)),
                root.join(&relative).join("mod.impr"),
                root.join("lib").join(format!("{}.impr", relative)),
            ];
            for candidate in candidates {
                if candidate.is_file() {
                    return Some(candidate.canonicalize().unwrap_or(candidate));
                }
            }
        }
        None
    }

    /// Reads (and caches) a library's source text.
    pub fn module_source(&mut self, path: &PathBuf) -> Option<String> {
        if let Some(source) = self.library_sources.get(path) {
            return Some(source.clone());
        }
        if Self::native_module_name(path).is_some() {
            return Some(String::new());
        }
        let source = fs::read_to_string(path).ok()?;
        self.library_sources.insert(path.clone(), source.clone());
        Some(source)
    }

    /// Parses (and caches) a library's AST. The resolver and the
    /// interpreter share these exact AST nodes so resolved local slots line
    /// up at runtime.
    pub fn module_ast(
        &mut self,
        path: &PathBuf,
        imperia: &mut Imperia,
    ) -> Option<Vec<statement::Statement>> {
        if let Some(ast) = self.module_asts.get(path) {
            return Some(ast.clone());
        }
        let ast = if let Some(name) = Self::native_module_name(path) {
            let module = self.native_modules.get(&name)?.clone();
            self.native_module_ast(&module, &name)
        } else {
            let source = self.module_source(path)?;
            let lexer =
                crate::lexer::Lexer::new(source.chars().collect(), &path.display().to_string());
            let tokens = lexer.scan_tokens(imperia);
            let mut parser = crate::parser::Parser::new(tokens);
            parser.parse(imperia).ok()?
        };
        self.module_asts.insert(path.clone(), ast.clone());
        Some(ast)
    }

    fn native_module_ast(&self, module: &Module, full_name: &str) -> Vec<statement::Statement> {
        let public = Token::new(TokenType::Public, "Public".to_string(), None, 0);
        let mut statements = vec![statement::Statement::Library(Token::new(
            TokenType::Library,
            module.name().to_string(),
            None,
            0,
        ))];
        for function in module.functions() {
            let params = function
                .params
                .iter()
                .enumerate()
                .map(|(index, datatype)| statement::Param {
                    name: Token::new(TokenType::Identifier, format!("arg{}", index), None, 0),
                    datatype: datatype.clone(),
                })
                .collect();
            statements.push(statement::Statement::FunctionSig(statement::FunctionSig {
                visibility: Some(public.clone()),
                purity: None,
                name: Token::new(TokenType::Identifier, function.name.clone(), None, 0),
                generics: vec![],
                params,
                return_type: Some(function.ret.clone()),
            }));
        }
        for constant in module.consts() {
            statements.push(statement::Statement::Const(statement::Const {
                visibility: Some(public.clone()),
                name: Token::new(TokenType::Identifier, constant.name.clone(), None, 0),
                datatype: constant.datatype.clone(),
                value: Arc::new(Expression::Literal(expression::LiteralExpr {
                    value: Some(constant.value.clone()),
                })),
            }));
        }
        for nested in module.modules() {
            let mut segments: Vec<Token> = full_name
                .split('.')
                .map(|part| Token::new(TokenType::Identifier, part.to_string(), None, 0))
                .collect();
            segments.push(Token::new(
                TokenType::Identifier,
                nested.name().to_string(),
                None,
                0,
            ));
            statements.push(statement::Statement::Invoke(statement::Invoke {
                path: TypePath { segments },
                alias: Some(Token::new(
                    TokenType::Identifier,
                    nested.name().to_string(),
                    None,
                    0,
                )),
            }));
        }
        statements
    }

    fn native_module_value(&mut self, name: &str) -> Option<Object> {
        let module = self.native_modules.get(name)?.clone();
        let mut fields = vec![];
        for function in module.functions() {
            fields.push(function.name.clone());
        }
        for constant in module.consts() {
            fields.push(constant.name.clone());
        }
        for nested in module.modules() {
            fields.push(nested.name().to_string());
        }
        let class = NativeClass {
            name: name.to_string(),
            fields,
            methods: HashMap::new(),
            supertypes: vec![],
        };
        let instance = NativeInstance::new(class);
        for function in module.functions() {
            let token = Token::new(TokenType::Identifier, function.name.clone(), None, 0);
            instance
                .set(
                    &token,
                    Object::Callable(CallableObject {
                        func: Arc::new(function.clone()),
                    }),
                )
                .ok();
        }
        for constant in module.consts() {
            let token = Token::new(TokenType::Identifier, constant.name.clone(), None, 0);
            instance.set(&token, constant.value.clone()).ok();
        }
        for nested in module.modules() {
            let full = format!("{}.{}", name, nested.name());
            if let Some(value) = self.native_module_value(&full) {
                let token = Token::new(TokenType::Identifier, nested.name().to_string(), None, 0);
                instance.set(&token, value).ok();
            }
        }
        Some(Object::Instance(instance))
    }

    fn load_module_value(&mut self, path: &PathBuf) -> Result<Object, Error> {
        if let Some(value) = self.module_values.get(path) {
            return Ok(value.clone());
        }
        let token = Token::new(TokenType::Identifier, path.display().to_string(), None, 0);
        if self.loading_modules.iter().any(|pending| pending == path) {
            return Err(Self::runtime_error(&token, "Cyclic invoke."));
        }
        if let Some(name) = Self::native_module_name(path) {
            let value = self
                .native_module_value(&name)
                .ok_or_else(|| Self::runtime_error(&token, "Unknown native module."))?;
            self.module_values.insert(path.clone(), value.clone());
            return Ok(value);
        }
        let Some(ast) = self.module_asts.get(path).cloned() else {
            return Err(Self::runtime_error(&token, "Cannot load library."));
        };
        self.loading_modules.push(path.clone());
        let result = self.execute_module(&ast, path);
        self.loading_modules.pop();
        match result {
            Ok(value) => {
                self.module_values.insert(path.clone(), value.clone());
                Ok(value)
            }
            Err(error) => Err(error),
        }
    }

    fn execute_module(
        &mut self,
        ast: &[statement::Statement],
        path: &PathBuf,
    ) -> Result<Object, Error> {
        let module_env = Env::new(None);
        let saved_environment = std::mem::replace(&mut self.environment, module_env.clone());
        let saved_globals = std::mem::replace(&mut self.globals, module_env.clone());
        let saved_consts = std::mem::replace(&mut self.pending_consts, HashMap::new());
        let saved_program = self.config.is_program;
        let saved_print = self.config.print_expressions;
        self.config.print_expressions = false;
        self.prepare_pending_consts(ast);
        let ordered = Self::order_statements(ast);
        let mut outcome = Ok(());
        for statement_value in ordered {
            match self.execute(statement_value) {
                Ok(_) => (),
                Err(Error::ReturnSignal(_)) => (),
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            }
        }
        self.environment = saved_environment;
        self.globals = saved_globals;
        self.pending_consts = saved_consts;
        self.config.is_program = saved_program;
        self.config.print_expressions = saved_print;
        outcome?;
        Ok(self.build_module_namespace(ast, &module_env, path))
    }

    fn is_public_visibility(visibility: &Option<Token>) -> bool {
        matches!(
            visibility.as_ref().map(|token| token.token_type()),
            Some(TokenType::Public)
        )
    }

    fn build_module_namespace(
        &mut self,
        ast: &[statement::Statement],
        environment: &Env,
        path: &PathBuf,
    ) -> Object {
        let mut members: Vec<(String, Object)> = vec![];
        for statement_value in ast {
            let exported = match statement_value {
                statement::Statement::Function(function) => {
                    Self::is_public_visibility(&function.visibility)
                        .then(|| function.name.lexeme().clone())
                }
                statement::Statement::Const(constant) => {
                    Self::is_public_visibility(&constant.visibility)
                        .then(|| constant.name.lexeme().clone())
                }
                statement::Statement::Class(class) => Self::is_public_visibility(&class.visibility)
                    .then(|| class.name.lexeme().clone()),
                statement::Statement::Trait(trait_value) => {
                    Self::is_public_visibility(&trait_value.visibility)
                        .then(|| trait_value.name.lexeme().clone())
                }
                statement::Statement::Struct(struct_value) => {
                    Self::is_public_visibility(&struct_value.visibility)
                        .then(|| struct_value.name.lexeme().clone())
                }
                statement::Statement::Enum(enum_value) => {
                    Self::is_public_visibility(&enum_value.visibility)
                        .then(|| enum_value.name.lexeme().clone())
                }
                statement::Statement::Invoke(invoke) => invoke
                    .alias
                    .clone()
                    .or_else(|| invoke.path.segments.last().cloned())
                    .map(|alias| alias.lexeme().clone()),
                _ => None,
            };
            if let Some(name) = exported {
                if let Some(value) = environment.get(&name) {
                    if !members.iter().any(|(existing, _)| existing == &name) {
                        members.push((name, value));
                    }
                }
            }
        }
        Self::make_namespace(&path.to_string_lossy(), members)
    }

    fn make_namespace(name: &str, members: Vec<(String, Object)>) -> Object {
        let fields = members.iter().map(|(member, _)| member.clone()).collect();
        let class = NativeClass {
            name: name.to_string(),
            fields,
            methods: HashMap::new(),
            supertypes: vec![],
        };
        let instance = NativeInstance::new(class);
        for (member, value) in members {
            let token = Token::new(TokenType::Identifier, member, None, 0);
            instance.set(&token, value).ok();
        }
        Object::Instance(instance)
    }

    pub fn evaluate(&mut self, expression: &Arc<Expression>) -> Result<Object, Error> {
        expression.accept(self)
    }

    pub fn evaluate_in_env(
        &mut self,
        expression: &Arc<Expression>,
        environment: Env,
    ) -> Result<Object, Error> {
        let previous = std::mem::replace(&mut self.environment, environment);
        let result = self.evaluate(expression);
        self.environment = previous;
        result
    }

    pub fn execute_in_env(
        &mut self,
        statement: statement::Statement,
        environment: Env,
    ) -> Result<Object, Error> {
        let previous = std::mem::replace(&mut self.environment, environment);
        let result = self.execute(statement);
        self.environment = previous;
        result
    }

    pub fn interpret(
        &mut self,
        imperia: &mut Imperia,
        statements: Vec<statement::Statement>,
    ) -> Result<(), Error> {
        self.pending_consts.clear();
        self.prepare_pending_consts(&statements);
        let ordered = Self::order_statements(&statements);
        for stmnt in ordered {
            match self.execute(stmnt) {
                Ok(_) => (),
                Err(Error::RuntimeError(e)) => {
                    imperia.runtime_error(e);
                    self.config.is_program = false;
                    return Ok(());
                }
                Err(Error::TypeError(e)) => {
                    imperia.type_error(e);
                    self.config.is_program = false;
                    return Ok(());
                }
                Err(Error::ReturnSignal(_)) => (),
                Err(Error::BreakSignal) | Err(Error::ContinueSignal) => (),
                Err(Error::ParseError(e)) => return Err(Error::ParseError(e)),
            }
        }
        if self.config.is_program {
            if let Some(Object::Callable(callable)) = self.globals.get("main") {
                match callable.func.call(self, vec![]) {
                    Ok(_) => return Ok(()),
                    Err(Error::ReturnSignal(_)) => return Ok(()),
                    Err(Error::RuntimeError(e)) => {
                        imperia.runtime_error(e);
                        return Ok(());
                    }
                    Err(Error::TypeError(e)) => {
                        imperia.type_error(e);
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                };
            } else {
                return Err(Error::RuntimeError(RuntimeError::new(
                    Token::new(TokenType::EOF, "".to_string(), None, 1),
                    "Expect 'main' function in Program.",
                )));
            }
        }
        Ok(())
    }

    fn prepare_pending_consts(&mut self, statements: &[statement::Statement]) {
        for statement_value in statements {
            if let statement::Statement::Const(constant) = statement_value {
                self.pending_consts.insert(
                    constant.name.lexeme().clone(),
                    PendingConst::Unresolved(
                        constant.datatype.clone(),
                        constant.value.clone(),
                        constant.name.clone(),
                    ),
                );
            }
        }
    }

    fn order_statements(statements: &[statement::Statement]) -> Vec<statement::Statement> {
        let type_indices: HashMap<String, usize> = statements
            .iter()
            .enumerate()
            .filter_map(|(index, statement_value)| {
                type_declaration_name(statement_value).map(|name| (name, index))
            })
            .collect();
        let mut ordered = Vec::with_capacity(statements.len());
        let mut emitted = HashSet::new();
        let mut visiting = HashSet::new();
        for (index, statement_value) in statements.iter().enumerate() {
            if matches!(
                statement_value,
                statement::Statement::Program(_) | statement::Statement::Library(_)
            ) {
                if emitted.insert(index) {
                    ordered.push(statement_value.clone());
                }
            }
        }
        for index in 0..statements.len() {
            if type_declaration_name(&statements[index]).is_some() {
                emit_type_declaration(
                    index,
                    statements,
                    &type_indices,
                    &mut ordered,
                    &mut emitted,
                    &mut visiting,
                );
            }
        }
        for (index, statement_value) in statements.iter().enumerate() {
            if matches!(statement_value, statement::Statement::Alias(_)) && emitted.insert(index) {
                ordered.push(statement_value.clone());
            }
        }
        for (index, statement_value) in statements.iter().enumerate() {
            if matches!(statement_value, statement::Statement::Function(_)) && emitted.insert(index)
            {
                ordered.push(statement_value.clone());
            }
        }
        for (index, statement_value) in statements.iter().enumerate() {
            if emitted.insert(index) {
                ordered.push(statement_value.clone());
            }
        }
        ordered
    }

    fn is_equal(left: &Object, right: &Object) -> bool {
        left == right
    }

    fn is_truthy(object: &Object) -> bool {
        match object {
            Object::Void => false,
            Object::Integer(i) => *i != 0,
            Object::Float(f) => f.into_inner() != 0.0,
            Object::Boolean(b) => *b,
            _ => true,
        }
    }

    fn runtime_error(token: &Token, message: impl AsRef<str>) -> Error {
        Error::RuntimeError(RuntimeError::new(token.clone(), message.as_ref()))
    }

    fn type_error_at(token: &Token, message: &str) -> Error {
        Error::TypeError(TypeError::new(token.clone(), message))
    }

    fn object_type_name(object: &Object) -> String {
        match object {
            Object::String(_) => "Str".to_string(),
            Object::Char(_) => "Char".to_string(),
            Object::Integer(_) => "Int".to_string(),
            Object::Float(_) => "Float".to_string(),
            Object::Boolean(_) => "Bool".to_string(),
            Object::Array(_) => "Array".to_string(),
            Object::Tuple(_) => "Tuple".to_string(),
            Object::Callable(_) => "Function".to_string(),
            Object::Instance(instance) => instance.class.name.clone(),
            Object::EnumType(definition) => definition.name.clone(),
            Object::EnumConstructor(definition, variant) => {
                format!("{}.{}", definition.name, variant)
            }
            Object::EnumValue(value) => value.enum_name.clone(),
            Object::Void => "Void".to_string(),
        }
    }

    fn resolve_pending_const(
        &mut self,
        name: &Token,
        distance: Option<usize>,
    ) -> Result<Option<Object>, Error> {
        if !self.pending_consts.contains_key(name.lexeme()) {
            return Ok(None);
        }
        let target = match distance {
            Some(distance) => self.environment.ancestor(distance),
            None => Some(self.globals.clone()),
        };
        let Some(target) = target else {
            return Ok(None);
        };
        match self.pending_consts.remove(name.lexeme()) {
            Some(PendingConst::Done) => {
                self.pending_consts
                    .insert(name.lexeme().clone(), PendingConst::Done);
                Ok(target.get(name.lexeme()))
            }
            Some(PendingConst::Evaluating) => {
                self.pending_consts
                    .insert(name.lexeme().clone(), PendingConst::Evaluating);
                Err(Self::runtime_error(
                    name,
                    format!("Cyclic constant reference '{}'.", name.lexeme()),
                ))
            }
            Some(PendingConst::Unresolved(datatype, expression, token)) => {
                self.pending_consts
                    .insert(name.lexeme().clone(), PendingConst::Evaluating);
                let saved = std::mem::replace(&mut self.environment, target.clone());
                let value = self.evaluate(&expression);
                self.environment = saved;
                let value = match value {
                    Ok(value) => value,
                    Err(error) => {
                        self.pending_consts.insert(
                            name.lexeme().clone(),
                            PendingConst::Unresolved(datatype, expression, token),
                        );
                        return Err(error);
                    }
                };
                target.define_const(name.lexeme().clone(), value.clone());
                self.pending_consts
                    .insert(name.lexeme().clone(), PendingConst::Done);
                Ok(Some(value))
            }
            None => Ok(None),
        }
    }

    fn lookup_variable(
        &mut self,
        name: &Token,
        expression: &Arc<Expression>,
    ) -> Result<Object, Error> {
        let distance = self.locals.get(&ExprId::new(expression)).copied();
        if let Some(d) = distance {
            if let Some(value) = self.environment.get_at(d, name.lexeme()) {
                return Ok(value);
            }
            if let Some(value) = self.resolve_pending_const(name, Some(d))? {
                return Ok(value);
            }
            return Err(Self::runtime_error(
                name,
                format!("Undefined variable '{}'.", name.lexeme()),
            ));
        }
        if let Some(value) = self.resolve_pending_const(name, None)? {
            return Ok(value);
        }
        self.environment
            .get(name.lexeme())
            .or_else(|| self.globals.get(name.lexeme()))
            .ok_or_else(|| {
                Self::runtime_error(name, format!("Undefined variable '{}'.", name.lexeme()))
            })
    }

    fn print(&mut self, value: Object) {
        println!("{}", value.to_string());
    }

    pub fn execute_block(&mut self, block: &Block, environment: Env) -> Result<Object, Error> {
        let previous = std::mem::replace(&mut self.environment, environment);
        let mut result = Ok(Object::Void);
        for statement in block.statements.clone() {
            match self.execute(statement) {
                Ok(value) => result = Ok(value),
                Err(err) => {
                    result = Err(err);
                    break;
                }
            }
        }
        if result.is_ok() {
            if let Some(expr) = &block.trailing_expr {
                result = self.evaluate(expr);
            }
        }
        self.environment = previous;
        result
    }

    fn execute(&mut self, statement: statement::Statement) -> Result<Object, Error> {
        statement.accept(self)
    }

    pub fn resolve(&mut self, expr: &Arc<Expression>, depth: usize) {
        self.locals.insert(ExprId::new(expr), depth);
    }

    fn resolve_target(&mut self, target: &Arc<Expression>) -> Result<Target, Error> {
        match target.as_ref() {
            Expression::Variable(var) => {
                if let Some(depth) = self.locals.get(&ExprId::new(target)) {
                    Ok(Target::Local(
                        *depth,
                        var.name.lexeme().clone(),
                        var.name.clone(),
                    ))
                } else {
                    Ok(Target::Global(var.name.lexeme().clone(), var.name.clone()))
                }
            }
            Expression::Get(get) => {
                let object = self.evaluate(&get.object)?;
                if let Object::Instance(instance) = object {
                    Ok(Target::Field(instance, get.name.clone()))
                } else {
                    Err(Self::runtime_error(
                        &get.name,
                        "Only instances have properties.",
                    ))
                }
            }
            Expression::Index(index) => {
                let object = self.evaluate(&index.object)?;
                let index_value = self.evaluate(&index.index)?;
                let Object::Integer(position) = index_value else {
                    return Err(Self::runtime_error(
                        &index.bracket,
                        "Index must be integer.",
                    ));
                };
                match object {
                    Object::Array(_) | Object::Tuple(_) => {
                        Ok(Target::Index(object, position, index.bracket.clone()))
                    }
                    _ => Err(Self::runtime_error(
                        &index.bracket,
                        "Indexing must be on arrays and tuples only.",
                    )),
                }
            }
            _ => Err(Self::runtime_error(
                &Token::new(TokenType::EOF, "".to_string(), None, 1),
                "Invalid assignment target.",
            )),
        }
    }

    fn normalize_index(len: usize, index: i64, token: &Token) -> Result<usize, Error> {
        let adjusted = if index < 0 { len as i64 + index } else { index };
        if adjusted < 0 || adjusted >= len as i64 {
            return Err(Self::runtime_error(token, "Index out of bounds."));
        }
        Ok(adjusted as usize)
    }

    fn index_object(container: &Object, index: i64, token: &Token) -> Result<Object, Error> {
        match container {
            Object::Array(elements) => {
                let elements = elements.borrow();
                let position = Self::normalize_index(elements.len(), index, token)?;
                Ok(elements[position].clone())
            }
            Object::Tuple(elements) => {
                let elements = elements.borrow();
                let position = Self::normalize_index(elements.len(), index, token)?;
                Ok(elements[position].clone())
            }
            Object::String(value) => {
                let chars: Vec<char> = value.chars().collect();
                let position = Self::normalize_index(chars.len(), index, token)?;
                Ok(Object::Char(chars[position]))
            }
            _ => Err(Self::runtime_error(
                token,
                "Indexing must be on arrays, tuples, or strings only.",
            )),
        }
    }

    fn read_target(&self, target: &Target) -> Result<Object, Error> {
        match target {
            Target::Local(depth, name, token) => {
                self.environment.get_at(*depth, name).ok_or_else(|| {
                    Self::runtime_error(token, format!("Undefined variable '{}'.", name))
                })
            }
            Target::Global(name, token) => self.globals.get(name).ok_or_else(|| {
                Self::runtime_error(token, format!("Undefined variable '{}'.", name))
            }),
            Target::Field(instance, token) => instance.get(token),
            Target::Index(container, index, token) => Self::index_object(container, *index, token),
        }
    }

    fn write_target(&mut self, target: Target, value: Object) -> Result<(), Error> {
        match target {
            Target::Local(depth, name, token) => {
                match self.environment.assign_at(depth, &name, value) {
                    Ok(()) => Ok(()),
                    Err(AssignError::Constant) => {
                        Err(Self::runtime_error(&token, "Cannot assign to constant."))
                    }
                    Err(AssignError::NotFound) => Err(Self::runtime_error(
                        &token,
                        format!("Undefined variable '{}'.", name),
                    )),
                }
            }
            Target::Global(name, token) => match self.globals.assign(&name, value) {
                Ok(()) => Ok(()),
                Err(AssignError::Constant) => {
                    Err(Self::runtime_error(&token, "Cannot assign to constant."))
                }
                Err(AssignError::NotFound) => Err(Self::runtime_error(
                    &token,
                    format!("Undefined variable '{}'.", name),
                )),
            },
            Target::Field(instance, token) => instance.set(&token, value),
            Target::Index(container, index, token) => match container {
                Object::Array(elements) => {
                    let mut elements = elements.borrow_mut();
                    let position = Self::normalize_index(elements.len(), index, &token)?;
                    elements[position] = value;
                    Ok(())
                }
                Object::Tuple(elements) => {
                    let mut elements = elements.borrow_mut();
                    let position = Self::normalize_index(elements.len(), index, &token)?;
                    elements[position] = value;
                    Ok(())
                }
                _ => Err(Self::runtime_error(
                    &token,
                    "Indexing must be on arrays and tuples only.",
                )),
            },
        }
    }

    fn get_member(object: Object, name: &Token) -> Result<Object, Error> {
        match object {
            Object::Instance(instance) => instance.get(name),
            Object::EnumType(definition) => {
                let Some(field_count) = definition.variants.get(name.lexeme()) else {
                    return Err(Self::runtime_error(
                        name,
                        format!("Undefined variant '{}'.", name.lexeme()),
                    ));
                };
                if *field_count == 0 {
                    Ok(Object::EnumValue(Rc::new(EnumValue {
                        enum_name: definition.name.clone(),
                        variant: name.lexeme().clone(),
                        fields: vec![],
                    })))
                } else {
                    Ok(Object::EnumConstructor(definition, name.lexeme().clone()))
                }
            }
            _ => Err(Self::runtime_error(
                name,
                "Only instances and enums have properties.",
            )),
        }
    }

    fn lookup_path(&self, path: &TypePath) -> Result<Object, Error> {
        let Some(first) = path.segments.first() else {
            return Err(Self::runtime_error(
                &Token::new(TokenType::EOF, "".to_string(), None, 1),
                "Empty path.",
            ));
        };
        let mut current = self
            .environment
            .get(first.lexeme())
            .or_else(|| self.globals.get(first.lexeme()))
            .ok_or_else(|| {
                Self::runtime_error(first, format!("Undefined name '{}'.", first.lexeme()))
            })?;
        for segment in path.segments.iter().skip(1) {
            current = Self::get_member(current, segment)?;
        }
        Ok(current)
    }

    fn resolve_alias_path(&self, path: &TypePath, seen: &mut HashSet<String>) -> Option<TypePath> {
        if path.segments.len() == 1 {
            let name = path.segments[0].lexeme().clone();
            if let Some((_, target)) = self.aliases.get(&name) {
                if !seen.insert(name.clone()) {
                    return None;
                }
                return match target {
                    DataType::Named(_, target_path, _) => {
                        self.resolve_alias_path(target_path, seen)
                    }
                    _ => None,
                };
            }
        }
        Some(path.clone())
    }

    fn slice_range(
        len: usize,
        start: Option<i64>,
        end: Option<i64>,
        token: &Token,
    ) -> Result<(usize, usize), Error> {
        let normalize = |value: i64| -> Result<usize, Error> {
            let adjusted = if value < 0 { len as i64 + value } else { value };
            if adjusted < 0 || adjusted > len as i64 {
                return Err(Self::runtime_error(token, "Slice index out of bounds."));
            }
            Ok(adjusted as usize)
        };
        let start = match start {
            Some(value) => normalize(value)?,
            None => 0,
        };
        let end = match end {
            Some(value) => normalize(value)?,
            None => len,
        };
        if start > end {
            Ok((start, start))
        } else {
            Ok((start, end))
        }
    }

    fn substitute_datatype(
        datatype: &DataType,
        parameters: &HashMap<String, DataType>,
    ) -> DataType {
        match datatype {
            DataType::Primitive(token, primitive) => {
                DataType::Primitive(token.clone(), primitive.clone())
            }
            DataType::Array(token, inner) => DataType::Array(
                token.clone(),
                Box::new(Self::substitute_datatype(inner, parameters)),
            ),
            DataType::Tuple(token, elements) => DataType::Tuple(
                token.clone(),
                elements
                    .iter()
                    .map(|element| Self::substitute_datatype(element, parameters))
                    .collect(),
            ),
            DataType::Function(token, params, returns) => DataType::Function(
                token.clone(),
                params
                    .iter()
                    .map(|param| Self::substitute_datatype(param, parameters))
                    .collect(),
                returns
                    .as_ref()
                    .map(|returns| Box::new(Self::substitute_datatype(returns, parameters))),
            ),
            DataType::SelfType(token) => DataType::SelfType(token.clone()),
            DataType::Named(token, path, args) => {
                if path.segments.len() == 1 {
                    if let Some(replacement) = parameters.get(path.segments[0].lexeme()) {
                        return replacement.clone();
                    }
                }
                DataType::Named(
                    token.clone(),
                    path.clone(),
                    args.iter()
                        .map(|arg| Self::substitute_datatype(arg, parameters))
                        .collect(),
                )
            }
        }
    }

    fn cast_object(
        &self,
        value: Object,
        datatype: &DataType,
        token: &Token,
    ) -> Result<Object, Error> {
        let mut seen = HashSet::new();
        self.cast_object_inner(value, datatype, token, &mut seen)
    }

    fn cast_object_inner(
        &self,
        value: Object,
        datatype: &DataType,
        token: &Token,
        seen: &mut HashSet<String>,
    ) -> Result<Object, Error> {
        match datatype {
            DataType::Primitive(_, primitive) => match primitive {
                PrimitiveDataType::Str => match value {
                    Object::String(_) => Ok(value),
                    Object::Char(c) => Ok(Object::String(c.to_string())),
                    Object::Integer(i) => Ok(Object::String(i.to_string())),
                    Object::Float(f) => Ok(Object::String(f.to_string())),
                    Object::Boolean(b) => Ok(Object::String(b.to_string())),
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Str.")),
                },
                PrimitiveDataType::Int | PrimitiveDataType::Int64 => match value {
                    Object::Integer(_) => Ok(value),
                    Object::Char(c) => Ok(Object::Integer(c as u32 as i64)),
                    Object::Float(f) => Ok(Object::Integer(f.floor() as i64)),
                    Object::Boolean(b) => Ok(Object::Integer(if b { 1 } else { 0 })),
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Int.")),
                },
                PrimitiveDataType::Float | PrimitiveDataType::Float64 => match value {
                    Object::Float(_) => Ok(value),
                    Object::Integer(i) => Ok(Object::Float(OrderedFloat(i as f64))),
                    Object::Char(c) => Ok(Object::Float(OrderedFloat(c as u32 as f64))),
                    Object::Boolean(b) => {
                        Ok(Object::Float(OrderedFloat(if b { 1.0 } else { 0.0 })))
                    }
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Float.")),
                },
                PrimitiveDataType::Bool => match value {
                    Object::Boolean(_) => Ok(value),
                    Object::Integer(i) => Ok(Object::Boolean(i != 0)),
                    Object::Float(f) => Ok(Object::Boolean(f.into_inner() != 0.0)),
                    Object::Char(c) => Ok(Object::Boolean(c != '\0')),
                    Object::String(s) => Ok(Object::Boolean(!s.is_empty())),
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Bool.")),
                },
                PrimitiveDataType::Char => match value {
                    Object::Char(_) => Ok(value),
                    Object::Integer(i) => {
                        let code = u32::try_from(i).map_err(|_| {
                            Self::type_error_at(token, "Cannot cast value to Char.")
                        })?;
                        char::from_u32(code)
                            .map(Object::Char)
                            .ok_or_else(|| Self::type_error_at(token, "Cannot cast value to Char."))
                    }
                    Object::Float(f) => {
                        let number = f.into_inner();
                        if !number.is_finite() || number < 0.0 || number > u32::MAX as f64 {
                            return Err(Self::type_error_at(token, "Cannot cast value to Char."));
                        }
                        char::from_u32(number.floor() as u32)
                            .map(Object::Char)
                            .ok_or_else(|| Self::type_error_at(token, "Cannot cast value to Char."))
                    }
                    Object::String(s) => {
                        let mut chars = s.chars();
                        let Some(c) = chars.next() else {
                            return Err(Self::type_error_at(token, "Cannot cast value to Char."));
                        };
                        if chars.next().is_some() {
                            return Err(Self::type_error_at(token, "Cannot cast value to Char."));
                        }
                        Ok(Object::Char(c))
                    }
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Char.")),
                },
                PrimitiveDataType::Void => match value {
                    Object::Void => Ok(Object::Void),
                    _ => Err(Self::type_error_at(token, "Cannot cast value to Void.")),
                },
            },
            DataType::Array(_, inner) => match value {
                Object::Array(elements) => {
                    let values = elements.borrow().clone();
                    let mut converted = vec![];
                    for element in values {
                        converted.push(self.cast_object_inner(element, inner, token, seen)?);
                    }
                    Ok(Object::array(converted))
                }
                _ => Err(Self::type_error_at(token, "Cannot cast value to array.")),
            },
            DataType::Tuple(_, datatypes) => match value {
                Object::Tuple(elements) => {
                    let values = elements.borrow().clone();
                    if values.len() != datatypes.len() {
                        return Err(Self::type_error_at(token, "Tuple cast arity mismatch."));
                    }
                    let mut converted = vec![];
                    for (element, datatype) in values.into_iter().zip(datatypes.iter()) {
                        converted.push(self.cast_object_inner(element, datatype, token, seen)?);
                    }
                    Ok(Object::tuple(converted))
                }
                _ => Err(Self::type_error_at(token, "Cannot cast value to tuple.")),
            },
            DataType::Function(_, params, _) => match value {
                Object::Callable(callable) if callable.func.arity() == params.len() => {
                    Ok(Object::Callable(callable))
                }
                _ => Err(Self::type_error_at(token, "Cannot cast value to function.")),
            },
            DataType::SelfType(_) => match value {
                Object::Instance(instance) => {
                    let Some(Object::Instance(self_instance)) = self
                        .environment
                        .get("Self")
                        .or_else(|| self.globals.get("Self"))
                    else {
                        return Err(Self::type_error_at(
                            token,
                            "Cannot cast value to Self outside instance method.",
                        ));
                    };
                    if instance.class.matches_name(&self_instance.class.name) {
                        Ok(Object::Instance(instance))
                    } else {
                        Err(Self::type_error_at(token, "Cannot cast value to Self."))
                    }
                }
                _ => Err(Self::type_error_at(token, "Cannot cast value to Self.")),
            },
            DataType::Named(_, path, _) => {
                if let Some(last) = path.segments.last() {
                    let name = last.lexeme().clone();
                    if let Some((params, target)) = self.aliases.get(&name) {
                        if !seen.insert(name.clone()) {
                            return Err(Self::type_error_at(token, "Cyclic alias in cast."));
                        }
                        let mut map = HashMap::new();
                        let args = match datatype {
                            DataType::Named(_, _, args) => args.clone(),
                            _ => vec![],
                        };
                        for (param, arg) in params.iter().zip(args.iter()) {
                            map.insert(param.clone(), arg.clone());
                        }
                        let target = Self::substitute_datatype(target, &map);
                        let result = self.cast_object_inner(value, &target, token, seen);
                        seen.remove(&name);
                        return result;
                    }
                }
                let target = self.lookup_path(path)?;
                match (target, value) {
                    (Object::Callable(callable), Object::Instance(instance)) => {
                        if let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() {
                            if instance.class.matches_name(&class.name) {
                                Ok(Object::Instance(instance))
                            } else {
                                Err(Self::type_error_at(
                                    token,
                                    &format!("Cannot cast value to '{}'.", class.name),
                                ))
                            }
                        } else {
                            Err(Self::type_error_at(
                                token,
                                "Cannot cast value to named type.",
                            ))
                        }
                    }
                    (Object::EnumType(definition), Object::EnumValue(value)) => {
                        if value.enum_name == definition.name {
                            Ok(Object::EnumValue(value))
                        } else {
                            Err(Self::type_error_at(
                                token,
                                &format!("Cannot cast value to '{}'.", definition.name),
                            ))
                        }
                    }
                    (Object::EnumType(definition), Object::EnumConstructor(_, _)) => {
                        Ok(Object::EnumValue(Rc::new(EnumValue {
                            enum_name: definition.name.clone(),
                            variant: String::new(),
                            fields: vec![],
                        })))
                    }
                    (Object::Callable(callable), Object::Callable(function)) => {
                        if let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() {
                            let _ = class;
                            Ok(Object::Callable(function))
                        } else {
                            Err(Self::type_error_at(
                                token,
                                "Cannot cast value to named type.",
                            ))
                        }
                    }
                    _ => Err(Self::type_error_at(
                        token,
                        "Cannot cast value to named type.",
                    )),
                }
            }
        }
    }

    fn binary_operation(
        operator: TokenType,
        left: Object,
        right: Object,
        token: &Token,
    ) -> Result<Object, Error> {
        let left_type = Self::object_type_name(&left);
        let right_type = Self::object_type_name(&right);
        let binary_error = || {
            Self::type_error_at(
                token,
                &format!(
                    "Operator '{}' cannot be applied to '{}' and '{}'.",
                    token.lexeme(),
                    left_type,
                    right_type
                ),
            )
        };
        let result = match operator {
            TokenType::Pipe => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a | b),
                _ => return Err(binary_error()),
            },
            TokenType::Caret => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a ^ b),
                _ => return Err(binary_error()),
            },
            TokenType::Ampersand => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a & b),
                _ => return Err(binary_error()),
            },
            TokenType::EqualEqual => Object::Boolean(Self::is_equal(&left, &right)),
            TokenType::BangEqual => Object::Boolean(!Self::is_equal(&left, &right)),
            TokenType::Lesser
            | TokenType::LesserEqual
            | TokenType::Greater
            | TokenType::GreaterEqual => {
                let comparison = match (&left, &right) {
                    (Object::Integer(a), Object::Integer(b)) => a.cmp(b),
                    (Object::Float(a), Object::Float(b)) => a.cmp(b),
                    (Object::Integer(a), Object::Float(b)) => OrderedFloat(*a as f64).cmp(b),
                    (Object::Float(a), Object::Integer(b)) => a.cmp(&OrderedFloat(*b as f64)),
                    (Object::Char(a), Object::Char(b)) => a.cmp(b),
                    _ => return Err(binary_error()),
                };
                let value = match operator {
                    TokenType::Lesser => comparison.is_lt(),
                    TokenType::LesserEqual => comparison.is_le(),
                    TokenType::Greater => comparison.is_gt(),
                    TokenType::GreaterEqual => comparison.is_ge(),
                    _ => false,
                };
                Object::Boolean(value)
            }
            TokenType::LesserLesser | TokenType::GreaterGreater => match (&left, &right) {
                (Object::Integer(a), Object::Integer(b)) => {
                    let Ok(shift) = u32::try_from(*b) else {
                        return Err(Self::runtime_error(token, "Shift amount out of range."));
                    };
                    if operator == TokenType::LesserLesser {
                        let result = a.checked_shl(shift).ok_or_else(|| {
                            Self::runtime_error(token, "Shift amount out of range.")
                        })?;
                        Object::Integer(result)
                    } else {
                        let result = a.checked_shr(shift).ok_or_else(|| {
                            Self::runtime_error(token, "Shift amount out of range.")
                        })?;
                        Object::Integer(result)
                    }
                }
                _ => {
                    return Err(Self::type_error_at(
                        token,
                        &format!(
                            "Operator '{}' requires Int operands, got '{}' and '{}'.",
                            token.lexeme(),
                            left_type,
                            right_type
                        ),
                    ));
                }
            },
            TokenType::Plus => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a + b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a + OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) + b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_add(*b)),
                (Object::String(a), Object::String(b)) => Object::String(format!("{}{}", a, b)),
                (Object::String(a), Object::Char(b)) => Object::String(format!("{}{}", a, b)),
                (Object::Char(a), Object::String(b)) => Object::String(format!("{}{}", a, b)),
                (Object::Char(a), Object::Char(b)) => Object::String(format!("{}{}", a, b)),
                _ => return Err(binary_error()),
            },
            TokenType::Minus => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a - b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a - OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) - b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_sub(*b)),
                _ => return Err(binary_error()),
            },
            TokenType::Star => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a * b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a * OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) * b)
                }
                (Object::Integer(a), Object::Integer(b)) => Object::Integer(a.wrapping_mul(*b)),
                _ => return Err(binary_error()),
            },
            TokenType::Slash => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a / b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a / OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) / b)
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b == 0 {
                        return Err(Self::runtime_error(token, "Division by zero."));
                    }
                    let value = a
                        .checked_div(*b)
                        .ok_or_else(|| Self::runtime_error(token, "Integer overflow."))?;
                    Object::Integer(value)
                }
                _ => return Err(binary_error()),
            },
            TokenType::Percent => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => Object::Float(a % b),
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(a % OrderedFloat(*b as f64))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(*a as f64) % b)
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b == 0 {
                        return Err(Self::runtime_error(token, "Division by zero."));
                    }
                    let value = a
                        .checked_rem(*b)
                        .ok_or_else(|| Self::runtime_error(token, "Integer overflow."))?;
                    Object::Integer(value)
                }
                _ => return Err(binary_error()),
            },
            TokenType::StarStar => match (&left, &right) {
                (Object::Float(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat(a.into_inner().powf(b.into_inner())))
                }
                (Object::Float(a), Object::Integer(b)) => {
                    Object::Float(OrderedFloat(a.into_inner().powf(*b as f64)))
                }
                (Object::Integer(a), Object::Float(b)) => {
                    Object::Float(OrderedFloat((*a as f64).powf(b.into_inner())))
                }
                (Object::Integer(a), Object::Integer(b)) => {
                    if *b < 0 {
                        Object::Float(OrderedFloat((*a as f64).powf(*b as f64)))
                    } else {
                        let exponent = u32::try_from(*b)
                            .map_err(|_| Self::runtime_error(token, "Exponent out of range."))?;
                        Object::Integer(a.wrapping_pow(exponent))
                    }
                }
                _ => return Err(binary_error()),
            },
            _ => {
                return Err(Self::type_error_at(
                    token,
                    &format!("Unsupported binary operator '{}'.", token.lexeme()),
                ));
            }
        };
        Ok(result)
    }

    fn compound_operator(operator: TokenType) -> Option<TokenType> {
        match operator {
            TokenType::Equal => Some(TokenType::Equal),
            TokenType::PlusEqual => Some(TokenType::Plus),
            TokenType::MinusEqual => Some(TokenType::Minus),
            TokenType::StarEqual => Some(TokenType::Star),
            TokenType::SlashEqual => Some(TokenType::Slash),
            TokenType::PercentEqual => Some(TokenType::Percent),
            TokenType::StarStarEqual => Some(TokenType::StarStar),
            TokenType::GreaterGreaterEqual => Some(TokenType::GreaterGreater),
            TokenType::LesserLesserEqual => Some(TokenType::LesserLesser),
            TokenType::PipeEqual => Some(TokenType::Pipe),
            TokenType::CaretEqual => Some(TokenType::Caret),
            TokenType::AmpersandEqual => Some(TokenType::Ampersand),
            _ => None,
        }
    }

    fn match_pattern(
        &mut self,
        pattern: &Pattern,
        subject: &Object,
        bindings: &mut Vec<(String, Object)>,
    ) -> Result<bool, Error> {
        match pattern {
            Pattern::Wildcard => Ok(true),
            Pattern::Literal(literal) => {
                let value = self.evaluate(&literal.value)?;
                Ok(Self::is_equal(&value, subject))
            }
            Pattern::Capture(capture) => {
                if capture.path.segments.len() == 1 {
                    bindings.push((capture.path.segments[0].lexeme().clone(), subject.clone()));
                    Ok(true)
                } else {
                    let value = self.lookup_path(&capture.path)?;
                    Ok(Self::is_equal(&value, subject))
                }
            }
            Pattern::Struct(struct_pattern) => {
                let Object::Instance(instance) = subject else {
                    return Ok(false);
                };
                let Some(expected_name) = struct_pattern.name.segments.last() else {
                    return Ok(false);
                };
                let mut alias_seen = HashSet::new();
                let resolved_name = self
                    .resolve_alias_path(&struct_pattern.name, &mut alias_seen)
                    .unwrap_or_else(|| struct_pattern.name.clone());
                if let Ok(target) = self.lookup_path(&resolved_name) {
                    let Object::Callable(callable) = target else {
                        return Ok(false);
                    };
                    let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() else {
                        return Ok(false);
                    };
                    if !instance.class.matches_name(&class.name) {
                        return Ok(false);
                    }
                } else if instance.class.name != *expected_name.lexeme() {
                    return Ok(false);
                }
                for field in &struct_pattern.fields {
                    let Some(value) = instance.get_field(field.name.lexeme()) else {
                        return Ok(false);
                    };
                    if let Some(sub_pattern) = &field.pattern {
                        if !self.match_pattern(sub_pattern, &value, bindings)? {
                            return Ok(false);
                        }
                    } else {
                        bindings.push((field.name.lexeme().clone(), value));
                    }
                }
                Ok(true)
            }
            Pattern::TupleVariant(variant) => {
                let Object::EnumValue(value) = subject else {
                    return Ok(false);
                };
                let Some(expected_name) = variant.name.segments.last() else {
                    return Ok(false);
                };
                if value.variant != *expected_name.lexeme() {
                    return Ok(false);
                }
                if variant.name.segments.len() > 1 {
                    let enum_token = &variant.name.segments[variant.name.segments.len() - 2];
                    let prefix = TypePath {
                        segments: variant.name.segments[..variant.name.segments.len() - 1].to_vec(),
                    };
                    let mut alias_seen = HashSet::new();
                    let resolved_prefix = self
                        .resolve_alias_path(&prefix, &mut alias_seen)
                        .unwrap_or_else(|| prefix.clone());
                    if let Ok(target) = self.lookup_path(&resolved_prefix) {
                        let Object::EnumType(definition) = target else {
                            return Ok(false);
                        };
                        if definition.name != value.enum_name {
                            return Ok(false);
                        }
                    } else if value.enum_name != *enum_token.lexeme() {
                        return Ok(false);
                    }
                }
                if value.fields.len() != variant.elements.len() {
                    return Ok(false);
                }
                for (sub_pattern, field) in variant.elements.iter().zip(value.fields.iter()) {
                    if !self.match_pattern(sub_pattern, field, bindings)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Pattern::Tuple(tuple) => {
                let Object::Tuple(elements) = subject else {
                    return Ok(false);
                };
                let elements = elements.borrow().clone();
                if elements.len() != tuple.elements.len() {
                    return Ok(false);
                }
                for (sub_pattern, element) in tuple.elements.iter().zip(elements.iter()) {
                    if !self.match_pattern(sub_pattern, element, bindings)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
        }
    }

    fn evaluate_iterable_items(
        &mut self,
        statement: &statement::For,
    ) -> Result<Vec<Object>, Error> {
        let iterable = self.evaluate(&statement.iterable)?;
        if let Some(range_end) = &statement.range_end {
            let Object::Integer(start) = iterable else {
                return Err(Self::runtime_error(
                    &statement.name,
                    "Range start must be integer.",
                ));
            };
            let end_value = self.evaluate(range_end)?;
            let Object::Integer(end) = end_value else {
                return Err(Self::runtime_error(
                    &statement.name,
                    "Range end must be integer.",
                ));
            };
            let mut items = vec![];
            let mut current = start;
            while current < end {
                items.push(Object::Integer(current));
                current = match current.checked_add(1) {
                    Some(value) => value,
                    None => break,
                };
            }
            Ok(items)
        } else {
            match iterable {
                Object::Array(elements) => Ok(elements.borrow().clone()),
                Object::Tuple(elements) => Ok(elements.borrow().clone()),
                Object::String(value) => Ok(value.chars().map(Object::Char).collect()),
                _ => Err(Self::runtime_error(
                    &statement.name,
                    "Can only iterate over arrays, tuples, strings, or ranges.",
                )),
            }
        }
    }

    fn foreach(&mut self, statement: &statement::For, items: Vec<Object>) -> Result<Object, Error> {
        let loop_env = Env::new(Some(self.environment.clone()));
        for item in items {
            loop_env.define(statement.name.lexeme().clone(), item);
            match self.execute_in_env((*statement.body).clone(), loop_env.clone()) {
                Ok(_) => (),
                Err(Error::BreakSignal) => break,
                Err(Error::ContinueSignal) => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(Object::Void)
    }
}

fn type_declaration_name(statement_value: &statement::Statement) -> Option<String> {
    match statement_value {
        statement::Statement::Class(class) => Some(class.name.lexeme().clone()),
        statement::Statement::Trait(trait_value) => Some(trait_value.name.lexeme().clone()),
        statement::Statement::Struct(struct_value) => Some(struct_value.name.lexeme().clone()),
        statement::Statement::Enum(enum_value) => Some(enum_value.name.lexeme().clone()),
        _ => None,
    }
}

fn datatype_name(datatype: &DataType) -> Option<String> {
    match datatype {
        DataType::Named(_, path, _) => Some(
            path.segments
                .iter()
                .map(|segment| segment.lexeme().clone())
                .collect::<Vec<String>>()
                .join("."),
        ),
        _ => None,
    }
}

fn type_supertypes(statement_value: &statement::Statement) -> Vec<String> {
    let datatypes = match statement_value {
        statement::Statement::Class(class) => &class.supertypes,
        statement::Statement::Trait(trait_value) => &trait_value.supertypes,
        _ => return vec![],
    };
    datatypes.iter().filter_map(datatype_name).collect()
}

fn emit_type_declaration(
    index: usize,
    statements: &[statement::Statement],
    type_indices: &HashMap<String, usize>,
    ordered: &mut Vec<statement::Statement>,
    emitted: &mut HashSet<usize>,
    visiting: &mut HashSet<usize>,
) {
    if emitted.contains(&index) || !visiting.insert(index) {
        return;
    }
    let statement_value = &statements[index];
    for supertype in type_supertypes(statement_value) {
        if let Some(&dependency) = type_indices.get(&supertype) {
            emit_type_declaration(
                dependency,
                statements,
                type_indices,
                ordered,
                emitted,
                visiting,
            );
        }
    }
    visiting.remove(&index);
    if emitted.insert(index) {
        ordered.push(statement_value.clone());
    }
}

impl expression::Visitor<Result<Object, Error>> for Interpreter {
    fn visit_comma_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::CommaExpr,
    ) -> Result<Object, Error> {
        let mut last_expression = Object::Void;
        for expr in expression.expressions.clone() {
            last_expression = self.evaluate(&expr)?;
        }
        Ok(last_expression)
    }

    fn visit_cast_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::CastExpr,
    ) -> Result<Object, Error> {
        let value = self.evaluate(&expression.expression)?;
        self.cast_object(value, &expression.datatype, &expression.as_operator)
    }

    fn visit_ternary_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::TernaryExpr,
    ) -> Result<Object, Error> {
        let predicate = self.evaluate(&expression.predicate)?;
        if Self::is_truthy(&predicate) {
            self.evaluate(&expression.true_expr)
        } else {
            self.evaluate(&expression.false_expr)
        }
    }

    fn visit_logical_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::LogicalExpr,
    ) -> Result<Object, Error> {
        let left = self.evaluate(&expression.left)?;
        if expression.operator.token_type() == TokenType::Or {
            if Self::is_truthy(&left) {
                return Ok(left);
            }
        } else if !Self::is_truthy(&left) {
            return Ok(left);
        }
        self.evaluate(&expression.right)
    }

    fn visit_binary_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::BinaryExpr,
    ) -> Result<Object, Error> {
        let left = self.evaluate(&expression.left)?;
        let right = self.evaluate(&expression.right)?;
        Self::binary_operation(
            expression.operator.token_type(),
            left,
            right,
            &expression.operator,
        )
    }

    fn visit_unary_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::UnaryExpr,
    ) -> Result<Object, Error> {
        let right = self.evaluate(&expression.right)?;
        match expression.operator.token_type() {
            TokenType::Minus => match right {
                Object::Integer(value) => Ok(Object::Integer(value.wrapping_neg())),
                Object::Float(value) => Ok(Object::Float(-value)),
                other => {
                    let type_name = Self::object_type_name(&other);
                    Err(Self::type_error_at(
                        &expression.operator,
                        &format!("Unary '-' requires a numeric operand, got '{}'.", type_name),
                    ))
                }
            },
            TokenType::Not | TokenType::Bang => Ok(Object::Boolean(!Self::is_truthy(&right))),
            _ => Err(Self::type_error_at(
                &expression.operator,
                &format!(
                    "Unsupported unary operator '{}'.",
                    expression.operator.lexeme()
                ),
            )),
        }
    }

    fn visit_call_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::CallExpr,
    ) -> Result<Object, Error> {
        let callee = self.evaluate(&expression.callee)?;
        let mut arguments = vec![];
        for arg in expression.arguments.clone() {
            arguments.push(self.evaluate(&arg)?);
        }

        match callee {
            Object::Callable(function) => {
                let arity = function.func.arity();
                if arguments.len() != arity {
                    return Err(Self::runtime_error(
                        &expression.paren,
                        format!(
                            "Expected {} argument(s) but got {}.",
                            arity,
                            arguments.len()
                        ),
                    ));
                }
                match function.func.call(self, arguments) {
                    Err(Error::ReturnSignal(value)) => Ok(value),
                    other => other,
                }
            }
            Object::EnumConstructor(definition, variant) => {
                let expected = definition.variants.get(&variant).copied().unwrap_or(0);
                if arguments.len() != expected {
                    return Err(Self::runtime_error(
                        &expression.paren,
                        format!(
                            "Expected {} argument(s) but got {}.",
                            expected,
                            arguments.len()
                        ),
                    ));
                }
                Ok(Object::EnumValue(Rc::new(EnumValue {
                    enum_name: definition.name.clone(),
                    variant,
                    fields: arguments,
                })))
            }
            _ => Err(Self::runtime_error(
                &expression.paren,
                "Can only call functions and classes.",
            )),
        }
    }

    fn visit_get_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::GetExpr,
    ) -> Result<Object, Error> {
        let object = self.evaluate(&expression.object)?;
        Self::get_member(object, &expression.name)
    }

    fn visit_index_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::IndexExpr,
    ) -> Result<Object, Error> {
        let container = self.evaluate(&expression.object)?;
        let index = self.evaluate(&expression.index)?;
        let Object::Integer(position) = index else {
            return Err(Self::runtime_error(
                &expression.bracket,
                "Index must be integer.",
            ));
        };
        Self::index_object(&container, position, &expression.bracket)
    }

    fn visit_slice_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::SliceExpr,
    ) -> Result<Object, Error> {
        let container = self.evaluate(&expression.object)?;
        let start_value = match &expression.start {
            Some(expr) => Some(self.evaluate(expr)?),
            None => None,
        };
        let end_value = match &expression.end {
            Some(expr) => Some(self.evaluate(expr)?),
            None => None,
        };
        let start = match start_value {
            Some(Object::Integer(value)) => Some(value),
            Some(_) => {
                return Err(Self::runtime_error(
                    &expression.bracket,
                    "Index must be integer.",
                ));
            }
            None => None,
        };
        let end = match end_value {
            Some(Object::Integer(value)) => Some(value),
            Some(_) => {
                return Err(Self::runtime_error(
                    &expression.bracket,
                    "Index must be integer.",
                ));
            }
            None => None,
        };
        match container {
            Object::Array(elements) => {
                let elements = elements.borrow();
                let (start, end) =
                    Self::slice_range(elements.len(), start, end, &expression.bracket)?;
                Ok(Object::array(elements[start..end].to_vec()))
            }
            Object::Tuple(elements) => {
                let elements = elements.borrow();
                let (start, end) =
                    Self::slice_range(elements.len(), start, end, &expression.bracket)?;
                Ok(Object::tuple(elements[start..end].to_vec()))
            }
            Object::String(value) => {
                let chars: Vec<char> = value.chars().collect();
                let (start, end) = Self::slice_range(chars.len(), start, end, &expression.bracket)?;
                Ok(Object::String(chars[start..end].iter().collect()))
            }
            _ => Err(Self::runtime_error(
                &expression.bracket,
                "Indexing must be on arrays, tuples, or strings only.",
            )),
        }
    }

    fn visit_grouping_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::GroupingExpr,
    ) -> Result<Object, Error> {
        self.evaluate(&expression.expression)
    }

    fn visit_literal_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::LiteralExpr,
    ) -> Result<Object, Error> {
        expression
            .value
            .clone()
            .ok_or(Error::ParseError(ParseError {}))
    }

    fn visit_array_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::ArrayExpr,
    ) -> Result<Object, Error> {
        let mut elements = vec![];
        for expr in expression.elements.clone() {
            elements.push(self.evaluate(&expr)?);
        }
        Ok(Object::array(elements))
    }

    fn visit_tuple_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::TupleExpr,
    ) -> Result<Object, Error> {
        let mut elements = vec![];
        for expr in expression.elements.clone() {
            elements.push(self.evaluate(&expr)?);
        }
        Ok(Object::tuple(elements))
    }

    fn visit_interpolated_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::InterpolatedExpr,
    ) -> Result<Object, Error> {
        let mut result = String::new();
        for part in &expression.parts {
            match part {
                InterpolationPart::Text(text) => result.push_str(text),
                InterpolationPart::Expression(expr) => {
                    let value = self.evaluate(expr)?;
                    result.push_str(&value.to_string());
                }
            }
        }
        Ok(Object::String(result))
    }

    fn visit_structinit_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::StructInitExpr,
    ) -> Result<Object, Error> {
        let mut seen = HashSet::new();
        let resolved_name = self
            .resolve_alias_path(&expression.name, &mut seen)
            .unwrap_or_else(|| expression.name.clone());
        let class_object = self.lookup_path(&resolved_name)?;
        let Object::Callable(callable) = class_object else {
            return Err(Self::runtime_error(
                expression.name.segments.last().unwrap(),
                "Expect class or struct.",
            ));
        };
        let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() else {
            return Err(Self::runtime_error(
                expression.name.segments.last().unwrap(),
                "Expect class or struct.",
            ));
        };
        let instance = NativeInstance::new(class.clone());
        for field in expression.fields.clone() {
            let value = if let Some(field_value) = field.value {
                self.evaluate(&field_value)?
            } else if let Some(value) = self.resolve_pending_const(&field.name, None)? {
                value
            } else {
                self.environment
                    .get(field.name.lexeme())
                    .or_else(|| self.globals.get(field.name.lexeme()))
                    .ok_or_else(|| {
                        Self::runtime_error(
                            &field.name,
                            format!("Undefined variable '{}'.", field.name.lexeme()),
                        )
                    })?
            };
            instance.set(&field.name, value)?;
        }
        Ok(Object::Instance(instance))
    }

    fn visit_lambda_expression(
        &mut self,
        _original: &Arc<Expression>,
        expression: &expression::LambdaExpr,
    ) -> Result<Object, Error> {
        let func = statement::Function {
            visibility: None,
            purity: None,
            name: Token::new(TokenType::Identifier, "lambda".to_string(), None, 0),
            generics: vec![],
            params: expression.params.clone(),
            return_type: expression.return_type.clone(),
            body: expression.body.clone(),
        };
        Ok(Object::Callable(CallableObject {
            func: Arc::new(Function {
                declaration: func,
                closure: self.environment.clone(),
                is_initializer: false,
            }),
        }))
    }

    fn visit_variable_expression(
        &mut self,
        original: &Arc<Expression>,
        expression: &expression::VariableExpr,
    ) -> Result<Object, Error> {
        self.lookup_variable(&expression.name, original)
    }
}

impl statement::Visitor<Result<Object, Error>> for Interpreter {
    fn visit_program_statement(&mut self, _identifier: &Token) -> Result<Object, Error> {
        self.config.is_program = true;
        Ok(Object::Void)
    }

    fn visit_library_statement(&mut self, _identifier: &Token) -> Result<Object, Error> {
        self.config.is_program = false;
        Ok(Object::Void)
    }

    fn visit_block_statement(&mut self, statement: &Block) -> Result<Object, Error> {
        let environment = Env::new(Some(self.environment.clone()));
        self.execute_block(statement, environment)
    }

    fn visit_expr_statement(
        &mut self,
        statement: &statement::ExprStatement,
    ) -> Result<Object, Error> {
        let value = self.evaluate(&statement.expression)?;
        if self.config.print_expressions && value != Object::Void {
            self.print(value);
        }
        Ok(Object::Void)
    }

    fn visit_let_statement(&mut self, statement: &statement::Let) -> Result<Object, Error> {
        let value = if let Some(init) = &statement.initializer {
            self.evaluate(init)?
        } else {
            Object::Void
        };
        self.environment
            .define(statement.name.lexeme().clone(), value);
        Ok(Object::Void)
    }

    fn visit_assign_statement(&mut self, statement: &statement::Assign) -> Result<Object, Error> {
        let target = self.resolve_target(&statement.target)?;
        let value = self.evaluate(&statement.value)?;
        let new_value = match Self::compound_operator(statement.operator.token_type()) {
            Some(TokenType::Equal) => value,
            Some(operator) => {
                let current = self.read_target(&target)?;
                Self::binary_operation(operator, current, value, &statement.operator)?
            }
            None => {
                return Err(Self::runtime_error(
                    &statement.operator,
                    "Expect assignment operator.",
                ));
            }
        };
        self.write_target(target, new_value)?;
        Ok(Object::Void)
    }

    fn visit_proclaim_statement(
        &mut self,
        statement: &statement::Proclaim,
    ) -> Result<Object, Error> {
        let value = self.evaluate(&statement.expression)?;
        self.print(value);
        Ok(Object::Void)
    }

    fn visit_raise_statement(&mut self, statement: &statement::Raise) -> Result<Object, Error> {
        let value = self.evaluate(&statement.expression)?;
        let message = match &value {
            Object::String(text) => text.clone(),
            other => other.to_string(),
        };
        Err(Error::RuntimeError(RuntimeError::raise(
            statement.keyword.clone(),
            &message,
            value,
        )))
    }

    fn visit_if_statement(&mut self, statement: &statement::If) -> Result<Object, Error> {
        if Self::is_truthy(&self.evaluate(&statement.condition)?) {
            self.execute((*statement.then_branch).clone())
        } else if let Some(else_branch) = &statement.else_branch {
            self.execute((**else_branch).clone())
        } else {
            Ok(Object::Void)
        }
    }

    fn visit_case_statement(&mut self, statement: &statement::Case) -> Result<Object, Error> {
        let subject = self.evaluate(&statement.subject)?;
        for arm in &statement.arms {
            let mut bindings = vec![];
            if self.match_pattern(&arm.pattern, &subject, &mut bindings)? {
                let arm_env = Env::new(Some(self.environment.clone()));
                for (name, value) in bindings {
                    arm_env.define(name, value);
                }
                return self.execute_in_env((*arm.body).clone(), arm_env);
            }
        }
        if let Some(otherwise_branch) = &statement.otherwise_branch {
            return self.execute((**otherwise_branch).clone());
        }
        Ok(Object::Void)
    }

    fn visit_for_statement(&mut self, statement: &statement::For) -> Result<Object, Error> {
        let items = self.evaluate_iterable_items(statement)?;
        self.foreach(statement, items)
    }

    fn visit_while_statement(&mut self, statement: &statement::While) -> Result<Object, Error> {
        while Self::is_truthy(&self.evaluate(&statement.condition)?) {
            match self.execute((*statement.body).clone()) {
                Ok(_) => (),
                Err(Error::BreakSignal) => break,
                Err(Error::ContinueSignal) => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(Object::Void)
    }

    fn visit_dowhile_statement(&mut self, statement: &statement::DoWhile) -> Result<Object, Error> {
        loop {
            match self.execute((*statement.body).clone()) {
                Ok(_) => (),
                Err(Error::BreakSignal) => break,
                Err(Error::ContinueSignal) => (),
                Err(e) => return Err(e),
            }
            if !Self::is_truthy(&self.evaluate(&statement.condition)?) {
                break;
            }
        }
        Ok(Object::Void)
    }

    fn visit_try_statement(&mut self, statement: &statement::Try) -> Result<Object, Error> {
        match self.execute((*statement.block).clone()) {
            Ok(value) => Ok(value),
            Err(Error::ReturnSignal(value)) => Err(Error::ReturnSignal(value)),
            Err(Error::BreakSignal) => Err(Error::BreakSignal),
            Err(Error::ContinueSignal) => Err(Error::ContinueSignal),
            Err(error) => {
                for catch in statement.catches.clone() {
                    let catch_type = Self::catch_datatype_key(&catch.datatype);
                    if Self::catch_matches(&catch_type, &error) {
                        return self.execute_catch(&catch, &error);
                    }
                }
                Err(error)
            }
        }
    }

    fn visit_return_statement(&mut self, statement: &statement::Return) -> Result<Object, Error> {
        let value = if let Some(return_value) = &statement.value {
            self.evaluate(return_value)?
        } else {
            Object::Void
        };
        Err(Error::ReturnSignal(value))
    }

    fn visit_break_statement(&mut self, _keyword: &Token) -> Result<Object, Error> {
        Err(Error::BreakSignal)
    }

    fn visit_continue_statement(&mut self, _keyword: &Token) -> Result<Object, Error> {
        Err(Error::ContinueSignal)
    }

    fn visit_invoke_statement(&mut self, statement: &statement::Invoke) -> Result<Object, Error> {
        let Some(alias) = statement
            .alias
            .clone()
            .or_else(|| statement.path.segments.last().cloned())
        else {
            return Ok(Object::Void);
        };
        let display = statement
            .path
            .segments
            .iter()
            .map(|token| token.lexeme().clone())
            .collect::<Vec<_>>()
            .join(".");
        let Some(path) = self.find_library(&statement.path.segments) else {
            return Err(Self::runtime_error(
                &alias,
                format!("Cannot find library '{}'.", display),
            ));
        };
        let value = self.load_module_value(&path)?;
        self.environment.define(alias.lexeme().clone(), value);
        Ok(Object::Void)
    }

    fn visit_alias_statement(&mut self, statement: &statement::Alias) -> Result<Object, Error> {
        let parameters = statement
            .generics
            .iter()
            .map(|param| param.name.lexeme().clone())
            .collect();
        self.aliases.insert(
            statement.name.lexeme().clone(),
            (parameters, statement.datatype.clone()),
        );
        Ok(Object::Void)
    }

    fn visit_function_statement(
        &mut self,
        statement: &statement::Function,
    ) -> Result<Object, Error> {
        let function = Object::Callable(CallableObject {
            func: Arc::new(Function {
                declaration: statement.clone(),
                closure: self.environment.clone(),
                is_initializer: false,
            }),
        });
        self.environment
            .define(statement.name.lexeme().clone(), function);
        Ok(Object::Void)
    }

    fn visit_functionsig_statement(
        &mut self,
        statement: &statement::FunctionSig,
    ) -> Result<Object, Error> {
        let func = statement::Function {
            visibility: statement.visibility.clone(),
            purity: statement.purity.clone(),
            name: statement.name.clone(),
            generics: statement.generics.clone(),
            params: statement.params.clone(),
            return_type: statement.return_type.clone(),
            body: Box::new(statement::Statement::Block(Block {
                statements: vec![],
                trailing_expr: None,
            })),
        };
        self.environment.define(
            statement.name.lexeme().clone(),
            Object::Callable(CallableObject {
                func: Arc::new(Function {
                    declaration: func,
                    closure: self.environment.clone(),
                    is_initializer: false,
                }),
            }),
        );
        Ok(Object::Void)
    }

    fn visit_class_statement(&mut self, statement: &statement::Class) -> Result<Object, Error> {
        let mut supertypes = vec![];
        for supertype in &statement.supertypes {
            let supertype_object = self.lookup_datatype_object(supertype)?;
            let Object::Callable(callable) = supertype_object else {
                return Err(Self::runtime_error(
                    supertype.get_token(),
                    "Expect class or trait in supertype.",
                ));
            };
            let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() else {
                return Err(Self::runtime_error(
                    supertype.get_token(),
                    "Expect class or trait in supertype.",
                ));
            };
            supertypes.push(Box::new(class.clone()));
        }

        let mut methods: HashMap<String, Function> = HashMap::new();
        for method in &statement.methods {
            if let statement::Statement::Function(func) = method {
                let function = Function {
                    declaration: func.clone(),
                    closure: self.environment.clone(),
                    is_initializer: func.name.lexeme() == "init",
                };
                methods.insert(func.name.lexeme().clone(), function);
            }
        }

        let fields = statement
            .fields
            .iter()
            .map(|field| field.name.lexeme().clone())
            .collect();
        let class = NativeClass {
            name: statement.name.lexeme().clone(),
            fields,
            methods,
            supertypes,
        };
        self.environment.define(
            statement.name.lexeme().clone(),
            Object::Callable(CallableObject {
                func: Arc::new(class),
            }),
        );
        Ok(Object::Void)
    }

    fn visit_trait_statement(&mut self, statement: &statement::Trait) -> Result<Object, Error> {
        let mut supertypes = vec![];
        for supertype in &statement.supertypes {
            let supertype_object = self.lookup_datatype_object(supertype)?;
            let Object::Callable(callable) = supertype_object else {
                return Err(Self::runtime_error(
                    supertype.get_token(),
                    "Expect trait in supertype.",
                ));
            };
            let Some(class) = callable.func.as_any().downcast_ref::<NativeClass>() else {
                return Err(Self::runtime_error(
                    supertype.get_token(),
                    "Expect trait in supertype.",
                ));
            };
            supertypes.push(Box::new(class.clone()));
        }

        let mut methods: HashMap<String, Function> = HashMap::new();
        for method in &statement.methods {
            if let statement::Statement::Function(func) = method {
                let function = Function {
                    declaration: func.clone(),
                    closure: self.environment.clone(),
                    is_initializer: false,
                };
                methods.insert(func.name.lexeme().clone(), function);
            }
        }

        let trait_class = NativeClass {
            name: statement.name.lexeme().clone(),
            fields: vec![],
            methods,
            supertypes,
        };
        self.environment.define(
            statement.name.lexeme().clone(),
            Object::Callable(CallableObject {
                func: Arc::new(trait_class),
            }),
        );
        Ok(Object::Void)
    }

    fn visit_struct_statement(&mut self, statement: &statement::Struct) -> Result<Object, Error> {
        let fields = statement
            .fields
            .iter()
            .map(|field| field.name.lexeme().clone())
            .collect();
        let structure = NativeClass {
            name: statement.name.lexeme().clone(),
            fields,
            methods: HashMap::new(),
            supertypes: vec![],
        };
        self.environment.define(
            statement.name.lexeme().clone(),
            Object::Callable(CallableObject {
                func: Arc::new(structure),
            }),
        );
        Ok(Object::Void)
    }

    fn visit_enum_statement(&mut self, statement: &statement::Enum) -> Result<Object, Error> {
        let mut variants = HashMap::new();
        for variant in &statement.variants {
            variants.insert(variant.name.lexeme().clone(), variant.fields.len());
        }
        let definition = EnumDef {
            name: statement.name.lexeme().clone(),
            variants,
        };
        self.environment.define(
            statement.name.lexeme().clone(),
            Object::EnumType(Rc::new(definition)),
        );
        Ok(Object::Void)
    }

    fn visit_const_statement(&mut self, statement: &statement::Const) -> Result<Object, Error> {
        if self.pending_consts.contains_key(statement.name.lexeme()) {
            self.resolve_pending_const(&statement.name, Some(0))?;
            return Ok(Object::Void);
        }
        let value = self.evaluate(&statement.value)?;
        self.environment
            .define_const(statement.name.lexeme().clone(), value);
        Ok(Object::Void)
    }
}

impl Interpreter {
    fn lookup_datatype_object(&self, datatype: &DataType) -> Result<Object, Error> {
        match datatype {
            DataType::Named(token, path, _) => self.lookup_path(path).map_err(|_| {
                Self::runtime_error(
                    token,
                    format!(
                        "Undefined type '{}'.",
                        path.segments
                            .last()
                            .map(|t| t.lexeme().clone())
                            .unwrap_or_default()
                    ),
                )
            }),
            _ => Err(Self::runtime_error(
                datatype.get_token(),
                "Expect named type.",
            )),
        }
    }

    fn catch_datatype_key(datatype: &DataType) -> String {
        match datatype {
            DataType::Named(_, path, _) => path
                .segments
                .iter()
                .map(|token| token.lexeme().clone())
                .collect::<Vec<_>>()
                .join("."),
            other => other.get_token().lexeme().clone(),
        }
    }

    fn catch_matches(catch_type: &str, error: &Error) -> bool {
        let key = catch_type
            .rsplit('.')
            .next()
            .unwrap_or(catch_type)
            .to_string();
        match error {
            Error::RuntimeError(runtime) => match &runtime.payload {
                Some(Object::String(_)) => matches!(key.as_str(), "Str" | "RuntimeError" | "Error"),
                Some(Object::Instance(instance)) => {
                    key == "Error" || instance.class.matches_name(&key)
                }
                Some(Object::EnumValue(value)) => key == "Error" || key == value.enum_name,
                Some(other) => key == "Error" || key == Self::object_type_name(other),
                None => matches!(key.as_str(), "RuntimeError" | "Error" | "Str"),
            },
            Error::TypeError(_) => matches!(key.as_str(), "TypeError" | "Error"),
            _ => false,
        }
    }

    fn execute_catch(&mut self, catch: &CatchClause, error: &Error) -> Result<Object, Error> {
        let (message, payload) = match error {
            Error::RuntimeError(runtime) => (runtime.message.clone(), runtime.payload.clone()),
            Error::TypeError(type_error) => (type_error.message.clone(), None),
            other => (other.to_string(), None),
        };
        let bound = match payload {
            Some(Object::String(_)) | None => Object::String(message),
            Some(other) => other,
        };
        let environment = Env::new(Some(self.environment.clone()));
        environment.define(catch.name.lexeme().clone(), bound);
        self.execute_in_env((*catch.body).clone(), environment)
    }
}

#[derive(Debug)]
struct Config {
    print_expressions: bool,
    is_program: bool,
}

#[cfg(test)]
#[path = "tests/interpreter.rs"]
mod tests;

use std::hash::{Hash, Hasher};

#[derive(Clone, Debug)]
pub struct ExprId(Arc<Expression>);

impl ExprId {
    pub fn new(expr: &Arc<Expression>) -> Self {
        ExprId(Arc::clone(expr))
    }
}

impl PartialEq for ExprId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ExprId {}

impl Hash for ExprId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.0) as usize).hash(state);
    }
}
