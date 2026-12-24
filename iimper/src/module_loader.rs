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
    plugin_roots: Vec<PathBuf>,
    native_modules: HashMap<String, Module>,
    cache: HashMap<ModuleId, ModuleCacheEntry>,
    loading: Vec<ModuleId>,
    interner: SharedInterner,
    loaded_plugins: Vec<LibraryHandle>,
    plugin_index: Option<HashMap<String, PathBuf>>,
    plugin_errors: HashMap<String, String>,
}

fn push_unique(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.as_os_str().is_empty() && !paths.contains(&path) {
        paths.push(path);
    }
}

fn standard_plugin_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        let data = PathBuf::from(data);
        push_unique(&mut roots, data.join("imperia").join("plugins"));
        push_unique(&mut roots, data.join("iimper").join("plugins"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        let home = PathBuf::from(home);
        push_unique(
            &mut roots,
            home.join(".local")
                .join("share")
                .join("imperia")
                .join("plugins"),
        );
        push_unique(
            &mut roots,
            home.join(".local")
                .join("share")
                .join("iimper")
                .join("plugins"),
        );
    }
    roots
}

fn looks_like_plugin_library(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let suffix = std::env::consts::DLL_SUFFIX;
    let Some(stem) = name.strip_suffix(suffix) else {
        return false;
    };
    let stem = stem
        .strip_prefix(std::env::consts::DLL_PREFIX)
        .unwrap_or(stem);
    stem.starts_with("iimper_")
        || stem.starts_with("imperia_")
        || stem.ends_with("_plugin")
        || stem.contains("iimper")
        || stem.contains("imperia")
}

fn filename_aliases(path: &Path) -> Vec<String> {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return Vec::new();
    };
    let suffix = std::env::consts::DLL_SUFFIX;
    let Some(stem) = name.strip_suffix(suffix) else {
        return Vec::new();
    };
    let stem = stem
        .strip_prefix(std::env::consts::DLL_PREFIX)
        .unwrap_or(stem);
    let mut aliases = vec![stem.to_ascii_lowercase()];
    if let Some(rest) = stem.strip_prefix("iimper_") {
        aliases.push(rest.to_ascii_lowercase());
        if let Some(module) = rest.strip_suffix("_plugin") {
            aliases.push(module.to_ascii_lowercase());
        }
    }
    aliases
}

impl ModuleLoader {
    pub fn new() -> Self {
        Self::with_interner(Interner::shared())
    }

    pub(crate) fn with_interner(interner: SharedInterner) -> Self {
        let mut loader = Self {
            library_roots: Vec::new(),
            plugin_roots: Vec::new(),
            native_modules: HashMap::new(),
            cache: HashMap::new(),
            loading: Vec::new(),
            interner,
            loaded_plugins: Vec::new(),
            plugin_index: None,
            plugin_errors: HashMap::new(),
        };
        for module in native::builtin_modules() {
            loader.insert_native_module(module);
        }
        if let Ok(directory) = std::env::current_dir() {
            loader.library_roots.push(directory);
        }
        if let Ok(paths) = std::env::var("IMPERIA_PATH") {
            for entry in paths.split(':').filter(|entry| !entry.is_empty()) {
                push_unique(&mut loader.library_roots, PathBuf::from(entry));
            }
        }
        if let Ok(paths) = std::env::var("IMPERIA_PLUGIN_PATH") {
            for entry in paths.split(':').filter(|entry| !entry.is_empty()) {
                push_unique(&mut loader.plugin_roots, PathBuf::from(entry));
            }
        }
        for root in standard_plugin_roots() {
            push_unique(&mut loader.plugin_roots, root);
        }
        loader
    }

    pub fn add_library_root(&mut self, directory: PathBuf) {
        if !self.library_roots.contains(&directory) {
            self.library_roots.insert(0, directory);
            self.invalidate_plugin_index();
        }
    }

    pub fn add_plugin_root(&mut self, directory: PathBuf) {
        if !self.plugin_roots.contains(&directory) {
            self.plugin_roots.insert(0, directory);
            self.invalidate_plugin_index();
        }
    }

    fn invalidate_plugin_index(&mut self) {
        self.plugin_index = None;
        self.plugin_errors.clear();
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
    /// `path` may name a shared library or a directory of plugin libraries.
    /// Plugins execute with the host process's privileges and are not sandboxed.
    pub fn load_native_plugin(&mut self, path: &Path) -> Result<(), String> {
        if path.is_dir() {
            let mut files: Vec<PathBuf> = fs::read_dir(path)
                .map_err(|error| format!("Cannot read plugin directory '{}': {error}", path.display()))?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|entry| {
                    entry.is_file()
                        && entry
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.ends_with(std::env::consts::DLL_SUFFIX))
                })
                .collect();
            files.sort();
            if files.is_empty() {
                return Err(format!(
                    "No native plugin libraries found in '{}'.",
                    path.display()
                ));
            }
            let mut first_error = None;
            for file in files {
                if let Err(error) = self.load_plugin_file(&file)
                    && first_error.is_none()
                {
                    first_error = Some(error);
                }
            }
            if let Some(error) = first_error {
                return Err(error);
            }
            return Ok(());
        }
        self.load_plugin_file(path)
    }

    fn load_plugin_file(&mut self, path: &Path) -> Result<(), String> {
        let loaded = loader::load(path, Rc::clone(&self.interner))?;
        self.register_native_module(loaded.module)?;
        self.loaded_plugins.push(loaded.library);
        Ok(())
    }

    fn insert_native_module(&mut self, module: Module) {
        module.flatten("", &mut self.native_modules);
    }

    /// Resolves a module name without triggering lazy plugin discovery.
    pub(crate) fn resolve_without_discovery(&self, segments: &[Token]) -> Option<ModuleId> {
        let name = crate::datatype::dotted(segments);
        if let Some(id) = self.native_module_id(&name) {
            return Some(id);
        }
        let relative = crate::datatype::slashed(segments);
        self.find_module_file(&relative).map(|path| {
            ModuleId::File(path.canonicalize().unwrap_or(path))
        })
    }

    /// Resolves a module name, lazily loading a matching native plugin from
    /// the configured plugin roots when neither a native module nor an
    /// Imperia library file matches.
    pub(crate) fn resolve(&mut self, segments: &[Token]) -> Result<Option<ModuleId>, String> {
        if let Some(id) = self.resolve_without_discovery(segments) {
            return Ok(Some(id));
        }
        let name = crate::datatype::dotted(segments);
        self.discover_plugin_for(&name)
    }

    fn plugin_search_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for root in self.plugin_roots.iter().chain(&self.library_roots) {
            push_unique(&mut roots, root.clone());
        }
        roots
    }

    fn scan_plugin_roots(&mut self) {
        let mut files = Vec::new();
        for root in self.plugin_search_roots() {
            match fs::metadata(&root) {
                Ok(metadata) if metadata.is_file() => files.push(root),
                Ok(metadata) if metadata.is_dir() => {
                    let Ok(entries) = fs::read_dir(&root) else {
                        continue;
                    };
                    let mut directory_files: Vec<PathBuf> = entries
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .filter(|path| path.is_file() && looks_like_plugin_library(path))
                        .collect();
                    directory_files.sort();
                    files.extend(directory_files);
                }
                _ => (),
            }
        }
        let mut seen = HashSet::new();
        let mut index = HashMap::new();
        let mut errors = HashMap::new();
        for path in files {
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
                continue;
            }
            match loader::probe(&path) {
                Ok(name) => {
                    index.entry(name.to_ascii_lowercase()).or_insert(path);
                }
                Err(error) => {
                    if let Some(name) = error.name {
                        errors
                            .entry(name.to_ascii_lowercase())
                            .or_insert(error.message);
                    } else {
                        for alias in filename_aliases(&path) {
                            errors.entry(alias).or_insert_with(|| error.message.clone());
                        }
                    }
                }
            }
        }
        self.plugin_index = Some(index);
        self.plugin_errors = errors;
    }

    fn discover_plugin_for(&mut self, module_name: &str) -> Result<Option<ModuleId>, String> {
        let key = module_name.to_ascii_lowercase();
        if self.plugin_index.is_none() {
            self.scan_plugin_roots();
        }
        let path = self
            .plugin_index
            .as_ref()
            .and_then(|index| index.get(&key))
            .cloned();
        let Some(path) = path else {
            if let Some(error) = self.plugin_errors.get(&key) {
                return Err(error.clone());
            }
            return Ok(None);
        };
        self.load_plugin_file(&path)?;
        self.native_module_id(module_name)
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "Native plugin '{}' did not register module '{}'.",
                    path.display(),
                    module_name
                )
            })
    }

    fn native_module_id(&self, name: &str) -> Option<ModuleId> {
        if let Some((canonical, _)) = self.find_native_module(name) {
            return Some(ModuleId::Native(canonical));
        }
        if name.contains('.') {
            return None;
        }
        let mut matches: Vec<String> = self
            .native_modules
            .keys()
            .filter(|key| {
                key.rsplit('.')
                    .next()
                    .is_some_and(|last| last.eq_ignore_ascii_case(name))
            })
            .cloned()
            .collect();
        matches.sort();
        matches.first().cloned().map(ModuleId::Native)
    }

    fn find_module_file(&self, relative: &str) -> Option<PathBuf> {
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
                root.join(relative).join("mod.impr"),
                root.join("lib").join(format!("{}.impr", relative)),
            ];
            if let Some(candidate) = candidates.into_iter().find(|candidate| candidate.is_file()) {
                return Some(candidate);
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
                    name: Token::identifier(format!("arg{}", index)),
                    datatype: datatype.clone(),
                    slot: std::cell::Cell::new(None),
                })
                .collect();
            statements.push(Statement::FunctionSig(statement::FunctionSig {
                visibility: Some(public.clone()),
                purity: None,
                name: Token::identifier(function.name.clone()),
                generics: vec![],
                params,
                return_type: Some(function.ret.clone()),
            }));
        }
        for constant in module.consts() {
            statements.push(Statement::Const(statement::Const {
                visibility: Some(public.clone()),
                name: Token::identifier(constant.name.clone()),
                datatype: constant.datatype.clone(),
                value: Rc::new(Expression::Literal(expression::LiteralExpr {
                    value: Some(constant.value.clone()),
                })),
            }));
        }
        for nested in module.modules() {
            let mut segments: Vec<Token> = full_name
                .split('.')
                .map(|part| Token::identifier(part.to_string()))
                .collect();
            segments.push(Token::identifier(nested.name().to_string()));
            statements.push(Statement::Invoke(statement::Invoke {
                path: crate::datatype::Path { segments },
                slot: std::cell::Cell::new(None),
                alias: Some(Token::identifier(nested.name().to_string())),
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
            .field("plugin_roots", &self.plugin_roots)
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
        let mut loader = ModuleLoader::new();
        let token = Token::new(TokenType::Identifier, "Math".to_string(), None, 1);

        assert_eq!(
            loader.resolve(&[token]).unwrap(),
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
