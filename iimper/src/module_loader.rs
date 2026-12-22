use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use crate::{
    callable::CallableObject,
    class::{NativeClass, NativeInstance},
    diagnostics::Diagnostics,
    error::ExecOutcome,
    expression::{self, Expression},
    interner::{Interner, SharedInterner},
    lexer::Lexer,
    loader::{self, LibraryHandle},
    native::{self, Module},
    parser::Parser,
    statement::{self, Statement},
    token::{Object, Token},
    token_type::TokenType,
};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum ModuleId {
    File(PathBuf),
    Native(String),
}

impl ModuleId {
    pub fn display_name(&self) -> String {
        match self {
            Self::File(path) => path.to_string_lossy().into_owned(),
            Self::Native(name) => name.clone(),
        }
    }

    pub(crate) fn file_path(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Native(_) => None,
        }
    }
}

#[derive(Debug, Default)]
struct ModuleCacheEntry {
    source: Option<String>,
    ast: Option<Rc<[Statement]>>,
    value: Option<Object>,
}

pub struct ModuleLoader {
    library_roots: Vec<PathBuf>,
    native_modules: HashMap<String, Module>,
    cache: HashMap<ModuleId, ModuleCacheEntry>,
    loading: Vec<ModuleId>,
    interner: SharedInterner,
    loaded_plugins: Vec<LibraryHandle>,
}

impl ModuleLoader {
    pub fn new() -> Self {
        Self::with_interner(Interner::shared())
    }

    pub(crate) fn with_interner(interner: SharedInterner) -> Self {
        let mut loader = Self {
            library_roots: Vec::new(),
            native_modules: HashMap::new(),
            cache: HashMap::new(),
            loading: Vec::new(),
            interner,
            loaded_plugins: Vec::new(),
        };
        for module in native::builtin_modules() {
            loader.insert_native_module(module);
        }
        if let Ok(directory) = std::env::current_dir() {
            loader.library_roots.push(directory);
        }
        if let Ok(paths) = std::env::var("IMPERIA_PATH") {
            for entry in paths.split(':').filter(|entry| !entry.is_empty()) {
                loader.library_roots.push(PathBuf::from(entry));
            }
        }
        loader
    }

    pub fn add_library_root(&mut self, directory: PathBuf) {
        if !self.library_roots.contains(&directory) {
            self.library_roots.insert(0, directory);
        }
    }

    pub fn register_native_module(&mut self, module: Module) -> Result<(), String> {
        let mut modules = HashMap::new();
        module.flatten("", &mut modules);
        if let Some(name) = modules.keys().find(|name| {
            self.native_modules
                .keys()
                .any(|registered| registered.eq_ignore_ascii_case(name))
        }) {
            return Err(format!("Native module '{name}' is already registered."));
        }
        self.native_modules.extend(modules);
        Ok(())
    }

    /// Loads and registers a trusted, in-process ABI v1 native plugin.
    ///
    /// Plugins execute with the host process's privileges and are not sandboxed.
    pub fn load_native_plugin(&mut self, path: &Path) -> Result<(), String> {
        let loaded = loader::load(path, Rc::clone(&self.interner))?;
        self.register_native_module(loaded.module)?;
        self.loaded_plugins.push(loaded.library);
        Ok(())
    }

    fn insert_native_module(&mut self, module: Module) {
        module.flatten("", &mut self.native_modules);
    }

    pub(crate) fn resolve(&self, segments: &[Token]) -> Option<ModuleId> {
        let name = segments
            .iter()
            .map(|token| token.lexeme().to_owned())
            .collect::<Vec<_>>()
            .join(".");
        if let Some((canonical, _)) = self.find_native_module(&name) {
            return Some(ModuleId::Native(canonical));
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
                return Some(ModuleId::Native(canonical.clone()));
            }
        }
        let relative = segments
            .iter()
            .map(|token| token.lexeme().to_owned())
            .collect::<Vec<_>>()
            .join("/");
        let mut roots = self.library_roots.clone();
        for id in self.cache.keys() {
            if let Some(parent) = id.file_path().and_then(Path::parent)
                && !parent.as_os_str().is_empty()
            {
                roots.push(parent.to_path_buf());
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
                    return Some(ModuleId::File(
                        candidate.canonicalize().unwrap_or(candidate),
                    ));
                }
            }
        }
        None
    }

    pub(crate) fn module_ast(
        &mut self,
        id: &ModuleId,
        diagnostics: &mut Diagnostics,
    ) -> Option<Rc<[Statement]>> {
        if let Some(ast) = self.cache.get(id).and_then(|entry| entry.ast.clone()) {
            return Some(ast);
        }
        let ast: Rc<[Statement]> = match id {
            ModuleId::Native(name) => {
                let module = self.native_modules.get(name)?.clone();
                Self::native_module_ast(&module, name).into()
            }
            ModuleId::File(path) => {
                let source = self.module_source(id)?;
                let lexer = Lexer::with_interner(
                    source,
                    &path.display().to_string(),
                    Rc::clone(&self.interner),
                );
                let tokens = lexer.scan_tokens(diagnostics);
                let mut parser = Parser::new(tokens);
                parser.parse(diagnostics, false).ok()?.into()
            }
        };
        self.cache.entry(id.clone()).or_default().ast = Some(Rc::clone(&ast));
        Some(ast)
    }

    pub(crate) fn cached_ast(&self, id: &ModuleId) -> Option<Rc<[Statement]>> {
        self.cache.get(id).and_then(|entry| entry.ast.clone())
    }

    pub(crate) fn store_ast(&mut self, id: ModuleId, ast: Rc<[Statement]>) {
        self.cache.entry(id).or_default().ast = Some(ast);
    }

    pub(crate) fn cached_value(&self, id: &ModuleId) -> Option<Object> {
        self.cache.get(id).and_then(|entry| entry.value.clone())
    }

    pub(crate) fn cache_value(&mut self, id: ModuleId, value: Object) {
        self.cache.entry(id).or_default().value = Some(value);
    }

    pub(crate) fn is_loading(&self, id: &ModuleId) -> bool {
        self.loading.iter().any(|loading| loading == id)
    }

    pub(crate) fn begin_loading(&mut self, id: ModuleId) {
        self.loading.push(id);
    }

    pub(crate) fn end_loading(&mut self) {
        self.loading.pop();
    }

    pub(crate) fn native_value(&mut self, id: &ModuleId) -> Result<Option<Object>, ExecOutcome> {
        let ModuleId::Native(name) = id else {
            return Ok(None);
        };
        self.native_module_value(name)
    }

    fn module_source(&mut self, id: &ModuleId) -> Option<String> {
        if let Some(source) = self.cache.get(id).and_then(|entry| entry.source.clone()) {
            return Some(source);
        }
        let ModuleId::File(path) = id else {
            return None;
        };
        let source = fs::read_to_string(path).ok()?;
        self.cache.entry(id.clone()).or_default().source = Some(source.clone());
        Some(source)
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

    fn native_module_ast(module: &Module, full_name: &str) -> Vec<Statement> {
        let public = Token::new(TokenType::Public, "Public".to_string(), None, 0);
        let mut statements = vec![Statement::Library(Token::new(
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
                    slot: std::cell::Cell::new(None),
                })
                .collect();
            statements.push(Statement::FunctionSig(statement::FunctionSig {
                visibility: Some(public.clone()),
                purity: None,
                name: Token::new(TokenType::Identifier, function.name.clone(), None, 0),
                generics: vec![],
                params,
                return_type: Some(function.ret.clone()),
            }));
        }
        for constant in module.consts() {
            statements.push(Statement::Const(statement::Const {
                visibility: Some(public.clone()),
                name: Token::new(TokenType::Identifier, constant.name.clone(), None, 0),
                datatype: constant.datatype.clone(),
                value: Rc::new(Expression::Literal(expression::LiteralExpr {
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
            statements.push(Statement::Invoke(statement::Invoke {
                path: crate::datatype::Path { segments },
                slot: std::cell::Cell::new(None),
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

    fn native_module_value(&mut self, name: &str) -> Result<Option<Object>, ExecOutcome> {
        let Some(module) = self.native_modules.get(name).cloned() else {
            return Ok(None);
        };
        let fields: Vec<crate::Symbol> = module
            .functions()
            .iter()
            .map(|function| function.name.as_str())
            .chain(module.consts().iter().map(|constant| constant.name.as_str()))
            .chain(module.modules().iter().map(|nested| nested.name()))
            .map(|field| self.interner.borrow_mut().intern(field))
            .collect();
        let instance = NativeInstance::new(NativeClass::new(
            name.to_string(),
            fields,
            HashMap::new(),
            vec![],
        ));
        for function in module.functions() {
            let symbol = self.interner.borrow_mut().intern(&function.name);
            instance.set_symbol(
                symbol,
                Object::Callable(CallableObject {
                    func: Rc::new(function.clone()),
                }),
            );
        }
        for constant in module.consts() {
            let symbol = self.interner.borrow_mut().intern(&constant.name);
            instance.set_symbol(symbol, constant.value.clone());
        }
        for nested in module.modules() {
            let full = format!("{}.{}", name, nested.name());
            let nested_id = ModuleId::Native(full);
            if let Some(value) = self.native_value(&nested_id)? {
                let symbol = self.interner.borrow_mut().intern(nested.name());
                instance.set_symbol(symbol, value);
            }
        }
        Ok(Some(Object::Instance(Box::new(instance))))
    }
}

impl std::fmt::Debug for ModuleLoader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ModuleLoader")
            .field("library_roots", &self.library_roots)
            .field(
                "native_modules",
                &self.native_modules.keys().collect::<Vec<_>>(),
            )
            .field("cache", &self.cache)
            .field("loading", &self.loading)
            .field("loaded_plugin_count", &self.loaded_plugins.len())
            .finish()
    }
}

impl Default for ModuleLoader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Diagnostics;

    #[test]
    fn native_modules_resolve_to_typed_ids() {
        let loader = ModuleLoader::new();
        let token = Token::new(TokenType::Identifier, "Math".to_string(), None, 1);

        assert_eq!(
            loader.resolve(&[token]),
            Some(ModuleId::Native("Math".to_string()))
        );
    }

    #[test]
    fn cached_module_ast_is_shared_without_cloning_statements() {
        let mut loader = ModuleLoader::new();
        let mut module = Module::new("Custom");
        module.func("answer", || 42_i64);
        loader.register_native_module(module).unwrap();
        let id = ModuleId::Native("Custom".to_string());
        let mut diagnostics = Diagnostics::default();

        let first = loader.module_ast(&id, &mut diagnostics).unwrap();
        let second = loader.module_ast(&id, &mut diagnostics).unwrap();

        assert!(Rc::ptr_eq(&first, &second));
        assert!(diagnostics.is_empty());
    }
}
