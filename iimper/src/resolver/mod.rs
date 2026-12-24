use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ops::{Deref, DerefMut},
    rc::Rc,
};

use crate::{
    datatype::{DataType, Path, PrimitiveDataType},
    diagnostics::Diagnostics,
    expression::{self, Expression, InterpolationPart},
    interpreter::Interpreter,
    module_loader::ModuleId,
    pattern::Pattern,
    program::CheckedProgram,
    statement::{self, Function, FunctionSig, GenericParam, Param, Statement},
    token::{Object, Token},
    token_type::TokenType,
};

/// Represents a type in the type system.
type TypeArguments = HashMap<String, Ty>;

#[derive(Clone, Debug, PartialEq)]
enum Ty {
    Str,
    Char,
    Bool,
    Int,
    Int64,
    Float,
    Float64,
    Void,
    Foreign,
    Unknown,
    Array(Box<Ty>),
    Tuple(Vec<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Func(FuncTy),
    Named(String, Vec<Ty>),
    Generic(String),
    Type(String, Vec<Ty>),
    EnumCtor(String, String, Vec<Ty>, Vec<GenericInfo>),
}

/// Represents a function type, including its generics, parameters, return type, and purity.
#[derive(Clone, Debug, PartialEq)]
struct FuncTy {
    generics: Vec<GenericInfo>,
    params: Vec<Ty>,
    ret: Box<Ty>,
    purity: Purity,
}

/// Represents information about a generic parameter, including its name and bounds.
#[derive(Clone, Debug, PartialEq)]
struct GenericInfo {
    name: String,
    bounds: Vec<String>,
}

/// Represents the purity of a function or method, which can be pure, impure, or default.
#[derive(Clone, Debug, PartialEq)]
enum Purity {
    Pure,
    Impure,
    Default,
}

/// Represents information about a variable, including its type, initialization status, and slot index.
#[derive(Clone, Debug)]
struct VarInfo {
    ty: Ty,
    initialized: bool,
    slot: usize,
}

/// Represents information about a function signature, including its name, generics, parameters, return type, inferred return type, purity, visibility, and token.
#[derive(Clone, Debug)]
struct FuncSigInfo {
    name: String,
    generics: Vec<GenericParam>,
    params: Vec<Param>,
    return_type: Option<DataType>,
    inferred_return: Option<Ty>,
    purity: Purity,
    visibility: Option<Token>,
    token: Token,
}

/// Represents information about a method declaration, including its signature and optional body.
#[derive(Clone, Debug)]
struct MethodDecl {
    sig: FuncSigInfo,
    body: Option<Box<Statement>>,
}

/// Represents information about a field declaration, including its name, datatype, and optional visibility.
#[derive(Clone, Debug)]
struct FieldDecl {
    name: Token,
    datatype: DataType,
    visibility: Option<Token>,
}

/// Represents information about a variant declaration, including its name and fields.
#[derive(Clone, Debug)]
struct VariantDecl {
    name: Token,
    fields: Vec<DataType>,
}

/// Represents the kind of a type, which can be a class, trait, struct, enum, or module.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TypeKind {
    Class,
    Trait,
    Struct,
    Enum,
    Module,
}

/// Represents information about a type, including its name, kind, generics, supertypes, fields, methods, variants, visibility, and token.
#[derive(Clone, Debug)]
struct TypeInfo {
    name: String,
    kind: TypeKind,
    generics: Vec<GenericParam>,
    supertypes: Vec<DataType>,
    fields: Vec<FieldDecl>,
    methods: Vec<MethodDecl>,
    variants: Vec<VariantDecl>,
    visibility: Option<Token>,
    token: Token,
}

/// Represents information about an alias, including its generics, datatype, and optional visibility.
#[derive(Clone, Debug)]
struct AliasInfo {
    generics: Vec<GenericParam>,
    datatype: DataType,
    visibility: Option<Token>,
}

/// Represents the exports of a module, including functions, constants, types, aliases, submodules, source module ID, and all names.
#[derive(Clone, Debug)]
struct ModuleExports {
    functions: HashMap<String, FuncSigInfo>,
    consts: HashMap<String, (Token, DataType)>,
    types: HashMap<String, TypeInfo>,
    aliases: HashMap<String, AliasInfo>,
    modules: HashMap<String, (Token, ModuleExports)>,
    source: Option<ModuleId>,
    all_names: HashSet<String>,
}

/// Represents a global symbol, which can be a function, constant, or invoke.
#[derive(Clone, Debug)]
enum GlobalSymbol {
    Function(FuncSigInfo),
    Const {
        datatype: DataType,
        visibility: Option<Token>,
        token: Token,
    },
    Invoke,
}

/// Represents information about member access, including the type, whether it is a field, and whether it is dynamic.
#[derive(Clone, Debug)]
struct MemberAccess {
    ty: Ty,
    is_field: bool,
    dynamic: bool,
}

/// Represents information about a found member, including its type, declaring type, visibility, and whether it is a field.
#[derive(Clone, Debug)]
struct MemberFound {
    ty: Ty,
    declaring: String,
    visibility: Option<Token>,
    is_field: bool,
}

/// Represents the context for return type checking, including the expected type, whether it is flexible, and inferred types.
struct ReturnContext {
    expected: Ty,
    flexible: bool,
    inferred: Vec<Ty>,
}

/// Represents the context for checking the body of a callable (function or method), including parameters, generics, return type, body, function type, purity, flexibility, and token.
struct CallableBodyContext<'a> {
    params: &'a [Param],
    generics: &'a [GenericParam],
    return_type: Option<&'a DataType>,
    body: &'a Statement,
    function_type: FunctionType,
    purity: Purity,
    flexible: bool,
    token: &'a Token,
}

/// Represents the state of the resolver, including globals, aliases, types, modules, module sources, module exports cache, invoke stack, and REPL scope.
#[derive(Debug, Default)]
pub(crate) struct ResolverState {
    globals: HashMap<String, GlobalSymbol>,
    aliases: HashMap<String, AliasInfo>,
    types: HashMap<String, TypeInfo>,
    modules: HashMap<String, (Token, ModuleExports)>,
    module_sources: HashMap<String, ModuleId>,
    module_exports_cache: Rc<RefCell<HashMap<ModuleId, ModuleExports>>>,
    invoke_stack: Rc<RefCell<Vec<ModuleId>>>,
    repl_scope: HashMap<String, VarInfo>,
}

/// Represents the resolver, which is responsible for resolving types, variables, and other symbols in the program.
pub(crate) struct Resolver<'a> {
    diagnostics: &'a mut Diagnostics,
    interpreter: &'a mut Interpreter,
    state: &'a mut ResolverState,
    is_repl: bool,
    scopes: Vec<HashMap<String, VarInfo>>,
    current_function: FunctionType,
    current_class_name: Option<String>,
    current_type_kind: Option<TypeKind>,
    current_self_ty: Option<Ty>,
    current_return_type: Ty,
    current_pure: bool,
    current_callable_token: Option<Token>,
    return_contexts: Vec<ReturnContext>,
    loop_depth: usize,
    generics: TypeArguments,
    generic_bounds: HashMap<String, Vec<String>>,
    suppress_bounds: bool,
    inference_hint: Option<Ty>,
}

impl Deref for Resolver<'_> {
    type Target = ResolverState;

    fn deref(&self) -> &Self::Target {
        self.state
    }
}

impl DerefMut for Resolver<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.state
    }
}

mod expressions;
mod infer;
mod modules;
mod statements;
mod types;
impl<'a> Resolver<'a> {
    pub fn new(
        diagnostics: &'a mut Diagnostics,
        interpreter: &'a mut Interpreter,
        state: &'a mut ResolverState,
        is_repl: bool,
    ) -> Self {
        Self {
            diagnostics,
            interpreter,
            scopes: if is_repl {
                vec![state.repl_scope.clone()]
            } else {
                vec![]
            },
            state,
            is_repl,
            current_function: FunctionType::None,
            current_class_name: None,
            current_type_kind: None,
            current_self_ty: None,
            current_return_type: Ty::Void,
            current_pure: false,
            current_callable_token: None,
            return_contexts: vec![],
            loop_depth: 0,
            generics: HashMap::new(),
            generic_bounds: HashMap::new(),
            suppress_bounds: false,
            inference_hint: None,
        }
    }

    pub fn resolve_statements(&mut self, statements: &[Statement]) -> CheckedProgram {
        self.predeclare(statements);
        self.validate_generics();
        self.check_inheritance_cycles();
        for statement in statements {
            self.resolve_statement(statement);
        }
        if self.is_repl
            && let Some(scope) = self.scopes.first()
        {
            self.state.repl_scope.clone_from(scope);
        }
        CheckedProgram::new(statements.to_vec())
    }

    fn resolve_statement(&mut self, statement: &Statement) -> Ty {
        statement.accept(self)
    }

    fn error(&mut self, token: &Token, message: impl AsRef<str>) {
        self.diagnostics.token_error(token, message.as_ref());
    }

    fn begin_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn end_scope(&mut self) {
        let _ = self.scopes.pop();
    }

    fn declare_var(&mut self, name: &Token, ty: Ty) -> Option<usize> {
        let scope = self.scopes.last_mut()?;
        if let Some(info) = scope.get_mut(name.lexeme()) {
            self.diagnostics.token_error(
                name,
                "Already a variable defined with this name in this scope.",
            );
            info.ty = ty;
            return Some(info.slot);
        }
        let slot = scope.len();
        scope.insert(
            name.lexeme().to_owned(),
            VarInfo {
                ty,
                initialized: false,
                slot,
            },
        );
        Some(slot)
    }

    fn define_var(&mut self, name: &Token) -> Option<usize> {
        let scope = self.scopes.last_mut()?;
        if let Some(info) = scope.get_mut(name.lexeme()) {
            info.initialized = true;
            return Some(info.slot);
        }
        let slot = scope.len();
        scope.insert(
            name.lexeme().to_owned(),
            VarInfo {
                ty: Ty::Unknown,
                initialized: true,
                slot,
            },
        );
        Some(slot)
    }

    fn is_self_param(param: &Param) -> bool {
        matches!(param.datatype, DataType::SelfType(_)) || param.name.lexeme() == "Self"
    }

    fn purity_of(token: &Option<Token>) -> Purity {
        match token.as_ref().map(|t| t.token_type()) {
            Some(TokenType::Pure) => Purity::Pure,
            Some(TokenType::Impure) => Purity::Impure,
            _ => Purity::Default,
        }
    }

    fn generic_infos(params: &[GenericParam]) -> Vec<GenericInfo> {
        params
            .iter()
            .map(|param| GenericInfo {
                name: param.name.lexeme().to_owned(),
                bounds: param.bounds.iter().map(Self::path_key).collect(),
            })
            .collect()
    }

    fn path_key(path: &Path) -> String {
        path.dotted()
    }

    fn type_generic_map(generics: &[GenericParam], args: &[Ty]) -> TypeArguments {
        let mut map = HashMap::new();
        for (index, param) in generics.iter().enumerate() {
            map.insert(
                param.name.lexeme().to_owned(),
                args.get(index).cloned().unwrap_or(Ty::Unknown),
            );
        }
        map
    }

    fn generic_placeholder_map(generics: &[GenericParam]) -> TypeArguments {
        let mut map = HashMap::new();
        for param in generics {
            let name = param.name.lexeme().to_owned();
            map.insert(name.clone(), Ty::Generic(name));
        }
        map
    }

    fn pad_args(info: &TypeInfo, args: &[Ty]) -> Vec<Ty> {
        let mut result = args.to_vec();
        result.resize(info.generics.len(), Ty::Unknown);
        result.truncate(info.generics.len());
        result
    }

    fn name_taken(&self, name: &str) -> bool {
        self.types.contains_key(name)
            || self.aliases.contains_key(name)
            || self.globals.contains_key(name)
    }

    fn add_type(&mut self, info: TypeInfo) {
        if self.name_taken(&info.name) && !self.is_repl {
            let token = info.token.clone();
            self.error(
                &token,
                format!("Already a declaration named '{}' in this scope.", info.name),
            );
            return;
        }
        self.types.insert(info.name.clone(), info);
    }

    fn add_alias(&mut self, info: AliasInfo, name: &Token) {
        if self.name_taken(name.lexeme()) && !self.is_repl {
            self.error(
                name,
                format!(
                    "Already a declaration named '{}' in this scope.",
                    name.lexeme()
                ),
            );
            return;
        }
        self.aliases.insert(name.lexeme().to_owned(), info);
    }

    fn add_global(&mut self, name: &Token, symbol: GlobalSymbol) {
        if self.name_taken(name.lexeme()) && !self.is_repl {
            self.error(
                name,
                format!(
                    "Already a declaration named '{}' in this scope.",
                    name.lexeme()
                ),
            );
            return;
        }
        self.globals.insert(name.lexeme().to_owned(), symbol);
    }

    fn method_sig_from_function(func: &Function) -> FuncSigInfo {
        FuncSigInfo {
            name: func.name.lexeme().to_owned(),
            generics: func.generics.clone(),
            params: func.params.clone(),
            return_type: func.return_type.clone(),
            inferred_return: None,
            purity: Self::purity_of(&func.purity),
            visibility: func.visibility.clone(),
            token: func.name.clone(),
        }
    }

    fn method_sig_from_signature(sig: &FunctionSig) -> FuncSigInfo {
        FuncSigInfo {
            name: sig.name.lexeme().to_owned(),
            generics: sig.generics.clone(),
            params: sig.params.clone(),
            return_type: sig.return_type.clone(),
            inferred_return: None,
            purity: Self::purity_of(&sig.purity),
            visibility: sig.visibility.clone(),
            token: sig.name.clone(),
        }
    }

    fn predeclare_methods(&mut self, methods: &[Statement]) -> Vec<MethodDecl> {
        let mut result = vec![];
        for method in methods {
            match method {
                Statement::Function(func) => result.push(MethodDecl {
                    sig: Self::method_sig_from_function(func),
                    body: Some(func.body.clone()),
                }),
                Statement::FunctionSig(sig) => result.push(MethodDecl {
                    sig: Self::method_sig_from_signature(sig),
                    body: None,
                }),
                _ => (),
            }
        }
        result
    }

    fn predeclare(&mut self, statements: &[Statement]) {
        for statement in statements {
            match statement {
                Statement::Class(class) => {
                    let fields = class
                        .fields
                        .iter()
                        .map(|field| FieldDecl {
                            name: field.name.clone(),
                            datatype: field.datatype.clone(),
                            visibility: field.visibility.clone(),
                        })
                        .collect();
                    let methods = self.predeclare_methods(&class.methods);
                    self.add_type(TypeInfo {
                        name: class.name.lexeme().to_owned(),
                        kind: TypeKind::Class,
                        generics: class.generics.clone(),
                        supertypes: class.supertypes.clone(),
                        fields,
                        methods,
                        variants: vec![],
                        visibility: class.visibility.clone(),
                        token: class.name.clone(),
                    });
                }
                Statement::Trait(trait_value) => {
                    let methods = self.predeclare_methods(&trait_value.methods);
                    self.add_type(TypeInfo {
                        name: trait_value.name.lexeme().to_owned(),
                        kind: TypeKind::Trait,
                        generics: trait_value.generics.clone(),
                        supertypes: trait_value.supertypes.clone(),
                        fields: vec![],
                        methods,
                        variants: vec![],
                        visibility: trait_value.visibility.clone(),
                        token: trait_value.name.clone(),
                    });
                }
                Statement::Struct(struct_value) => {
                    let fields = struct_value
                        .fields
                        .iter()
                        .map(|field| FieldDecl {
                            name: field.name.clone(),
                            datatype: field.datatype.clone(),
                            visibility: field.visibility.clone(),
                        })
                        .collect();
                    self.add_type(TypeInfo {
                        name: struct_value.name.lexeme().to_owned(),
                        kind: TypeKind::Struct,
                        generics: struct_value.generics.clone(),
                        supertypes: vec![],
                        fields,
                        methods: vec![],
                        variants: vec![],
                        visibility: struct_value.visibility.clone(),
                        token: struct_value.name.clone(),
                    });
                }
                Statement::Enum(enum_value) => {
                    let variants = enum_value
                        .variants
                        .iter()
                        .map(|variant| VariantDecl {
                            name: variant.name.clone(),
                            fields: variant.fields.clone(),
                        })
                        .collect();
                    self.add_type(TypeInfo {
                        name: enum_value.name.lexeme().to_owned(),
                        kind: TypeKind::Enum,
                        generics: enum_value.generics.clone(),
                        supertypes: vec![],
                        fields: vec![],
                        methods: vec![],
                        variants,
                        visibility: enum_value.visibility.clone(),
                        token: enum_value.name.clone(),
                    });
                }
                Statement::Alias(alias) => {
                    self.add_alias(
                        AliasInfo {
                            generics: alias.generics.clone(),
                            datatype: alias.datatype.clone(),
                            visibility: alias.visibility.clone(),
                        },
                        &alias.name,
                    );
                }
                Statement::Function(func) => {
                    self.add_global(
                        &func.name,
                        GlobalSymbol::Function(Self::method_sig_from_function(func)),
                    );
                }
                Statement::FunctionSig(sig) => {
                    self.add_global(
                        &sig.name,
                        GlobalSymbol::Function(Self::method_sig_from_signature(sig)),
                    );
                }
                Statement::Const(constant) => {
                    self.add_global(
                        &constant.name,
                        GlobalSymbol::Const {
                            datatype: constant.datatype.clone(),
                            visibility: constant.visibility.clone(),
                            token: constant.name.clone(),
                        },
                    );
                }
                Statement::Invoke(invoke) => {
                    let alias = invoke
                        .alias
                        .clone()
                        .or_else(|| invoke.path.segments.last().cloned());
                    if let Some(alias) = alias {
                        self.add_global(&alias, GlobalSymbol::Invoke);
                    }
                }
                _ => (),
            }
        }
    }

    fn validate_generic_list(&mut self, params: &[GenericParam]) {
        let mut seen = HashSet::new();
        for param in params {
            if !seen.insert(param.name.lexeme().to_owned()) {
                self.error(
                    &param.name,
                    format!("Duplicate generic parameter '{}'.", param.name.lexeme()),
                );
            }
            for bound in &param.bounds {
                let key = Self::path_key(bound);
                let token = bound
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| param.name.clone());
                match self.types.get(&key).map(|info| info.kind) {
                    Some(TypeKind::Trait) => (),
                    Some(_) => {
                        self.error(&token, format!("Generic bound '{}' must be a trait.", key))
                    }
                    None => self.error(
                        &token,
                        format!("Undefined trait '{}' in generic bound.", key),
                    ),
                }
            }
        }
    }

    fn validate_generics(&mut self) {
        let type_generics: Vec<Vec<GenericParam>> = self
            .types
            .values()
            .flat_map(|info| {
                let mut lists = vec![info.generics.clone()];
                for method in &info.methods {
                    lists.push(method.sig.generics.clone());
                }
                lists
            })
            .collect();
        let alias_generics: Vec<Vec<GenericParam>> = self
            .aliases
            .values()
            .map(|alias| alias.generics.clone())
            .collect();
        let global_generics: Vec<Vec<GenericParam>> = self
            .globals
            .values()
            .filter_map(|symbol| match symbol {
                GlobalSymbol::Function(sig) => Some(sig.generics.clone()),
                _ => None,
            })
            .collect();
        for params in type_generics
            .into_iter()
            .chain(alias_generics)
            .chain(global_generics)
        {
            self.validate_generic_list(&params);
        }
    }

    fn datatype_simple_type_key(&self, datatype: &DataType) -> Option<String> {
        match datatype {
            DataType::Named(_, path, _) => {
                let key = Self::path_key(path);
                if self.types.contains_key(&key) {
                    Some(key)
                } else if let Some(alias) = self.aliases.get(&key) {
                    self.alias_named_key(&alias.datatype, &mut HashSet::new())
                } else {
                    Some(key)
                }
            }
            _ => None,
        }
    }

    fn alias_named_key(&self, datatype: &DataType, seen: &mut HashSet<String>) -> Option<String> {
        match datatype {
            DataType::Named(_, path, _) => {
                let key = Self::path_key(path);
                if self.types.contains_key(&key) {
                    return Some(key);
                }
                if self.aliases.contains_key(&key) && seen.insert(key.clone()) {
                    let alias = self.aliases.get(&key)?;
                    return self.alias_named_key(&alias.datatype, seen);
                }
                Some(key)
            }
            _ => None,
        }
    }

    fn type_supertype_keys(&self, name: &str) -> Vec<String> {
        self.types
            .get(name)
            .map(|info| {
                info.supertypes
                    .iter()
                    .filter_map(|dt| self.datatype_simple_type_key(dt))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn check_inheritance_cycles(&mut self) {
        let names: Vec<String> = self.types.keys().cloned().collect();
        let mut done = HashSet::new();
        for name in names {
            if done.contains(&name) {
                continue;
            }
            let mut path = vec![];
            let mut visiting = HashSet::new();
            self.walk_inheritance_cycle(&name, &mut path, &mut visiting, &mut done);
        }
    }

    fn walk_inheritance_cycle(
        &mut self,
        name: &str,
        path: &mut Vec<String>,
        visiting: &mut HashSet<String>,
        done: &mut HashSet<String>,
    ) {
        if visiting.contains(name) {
            let token = self.types.get(name).map(|info| info.token.clone());
            if let Some(token) = token {
                self.error(&token, format!("Cyclic inheritance involving '{}'.", name));
            }
            return;
        }
        if done.contains(name) {
            return;
        }
        visiting.insert(name.to_string());
        path.push(name.to_string());
        for parent in self.type_supertype_keys(name) {
            self.walk_inheritance_cycle(&parent, path, visiting, done);
        }
        path.pop();
        visiting.remove(name);
        done.insert(name.to_string());
    }

    fn lookup_name_type_no_resolve(&mut self, name: &str) -> Option<Ty> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info.ty.clone());
            }
        }
        self.global_value_type(name)
    }

    fn global_value_type(&mut self, name: &str) -> Option<Ty> {
        if let Some(symbol) = self.globals.get(name).cloned() {
            return Some(match symbol {
                GlobalSymbol::Function(sig) => self.sig_to_func_ty(&sig, &HashMap::new()),
                GlobalSymbol::Const { datatype, .. } => {
                    let map = HashMap::new();
                    let mut stack = vec![];
                    let saved_suppress = self.suppress_bounds;
                    self.suppress_bounds = true;
                    let ty = self.ty_from_datatype(&datatype, &map, &mut stack);
                    self.suppress_bounds = saved_suppress;
                    ty
                }
                GlobalSymbol::Invoke => {
                    if self.modules.contains_key(name) {
                        Ty::Named(name.to_string(), vec![])
                    } else {
                        Ty::Unknown
                    }
                }
            });
        }
        if let Some(info) = self.types.get(name).cloned() {
            return Some(Ty::Type(
                name.to_string(),
                vec![Ty::Unknown; info.generics.len()],
            ));
        }
        if name == "Map" {
            return Some(Ty::Type("Map".to_string(), vec![]));
        }
        None
    }

    fn check_value_path(&mut self, path: &Path) -> Ty {
        let Some(first) = path.segments.first() else {
            return Ty::Unknown;
        };
        let Some(mut current) = self.lookup_name_type_no_resolve(first.lexeme()) else {
            self.error(first, format!("Undefined name '{}'.", first.lexeme()));
            return Ty::Unknown;
        };
        for segment in path.segments.iter().skip(1) {
            let access = self.member_access(&current, segment);
            current = access.ty;
        }
        current
    }


}
impl<'a> Resolver<'a> {
    fn check_lvalue(&mut self, target: &Rc<Expression>) -> Ty {
        match target.as_ref() {
            Expression::Variable(var) => {
                if var.name.lexeme() == "Self" {
                    self.error(&var.name, "Cannot assign to Self.");
                    return Ty::Unknown;
                }
                let found = self
                    .scopes
                    .iter()
                    .rev()
                    .enumerate()
                    .find_map(|(distance, scope)| {
                        scope
                            .get(var.name.lexeme())
                            .map(|info| (distance, info.clone()))
                    });
                if let Some((distance, info)) = found {
                    var.slot.set(Some(distance));
                    var.index.set(Some(info.slot));
                    return info.ty;
                }
                if let Some(symbol) = self.globals.get(var.name.lexeme()).cloned() {
                    match symbol {
                        GlobalSymbol::Const { datatype, .. } => {
                            self.error(
                                &var.name,
                                format!("Cannot assign to constant '{}'.", var.name.lexeme()),
                            );
                            let map = HashMap::new();
                            let mut stack = vec![];
                            let saved_suppress = self.suppress_bounds;
                            self.suppress_bounds = true;
                            let ty = self.ty_from_datatype(&datatype, &map, &mut stack);
                            self.suppress_bounds = saved_suppress;
                            return ty;
                        }
                        GlobalSymbol::Function(_) => {
                            self.error(
                                &var.name,
                                format!("Cannot assign to function '{}'.", var.name.lexeme()),
                            );
                            return Ty::Unknown;
                        }
                        GlobalSymbol::Invoke => {
                            self.error(
                                &var.name,
                                format!("Cannot assign to imported name '{}'.", var.name.lexeme()),
                            );
                            return Ty::Unknown;
                        }
                    }
                }
                if self.types.contains_key(var.name.lexeme()) {
                    self.error(
                        &var.name,
                        format!("Cannot assign to type '{}'.", var.name.lexeme()),
                    );
                    return Ty::Unknown;
                }
                self.error(
                    &var.name,
                    format!("Undefined variable '{}'.", var.name.lexeme()),
                );
                Ty::Unknown
            }
            Expression::Get(get) => {
                let object_ty = self.check_expr(&get.object);
                if let Ty::Named(owner, _) = &object_ty
                    && self.types.get(owner).map(|info| info.kind) == Some(TypeKind::Module)
                {
                    self.error(
                        &get.name,
                        format!(
                            "Cannot assign to member '{}' of module '{}'.",
                            get.name.lexeme(),
                            owner
                        ),
                    );
                    return Ty::Unknown;
                }
                let access = self.member_access(&object_ty, &get.name);
                if !access.is_field && !access.dynamic {
                    self.error(
                        &get.name,
                        format!("Cannot assign to method '{}'.", get.name.lexeme()),
                    );
                }
                access.ty
            }
            Expression::Index(index) => {
                let object_ty = self.check_expr(&index.object);
                let index_ty = self.check_expr(&index.index);
                if !matches!(index_ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
                    self.error(
                        &index.bracket,
                        format!("Index must be Int, got '{}'.", Self::format_ty(&index_ty)),
                    );
                }
                match object_ty {
                    Ty::Array(inner) => *inner,
                    Ty::Tuple(elements) => match Self::int_literal(&index.index) {
                        Some(value) if value >= 0 && (value as usize) < elements.len() => {
                            elements[value as usize].clone()
                        }
                        _ => Ty::Unknown,
                    },
                    Ty::Unknown => Ty::Unknown,
                    other => {
                        self.error(
                            &index.bracket,
                            format!(
                                "Indexing must be on arrays and tuples only, got '{}'.",
                                Self::format_ty(&other)
                            ),
                        );
                        Ty::Unknown
                    }
                }
            }
            _ => {
                let token = Self::expression_token(target).unwrap_or_else(Self::synthetic_token);
                self.error(&token, "Invalid assignment target.");
                Ty::Unknown
            }
        }
    }
}

impl<'a> Resolver<'a> {
    fn visit_signature_types(
        &mut self,
        params: &[Param],
        generics: &[GenericParam],
        return_type: Option<&DataType>,
    ) {
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        for generic in generics {
            let name = generic.name.lexeme().to_owned();
            self.generics
                .insert(name.clone(), Ty::Generic(name.clone()));
            self.generic_bounds
                .insert(name, generic.bounds.iter().map(Self::path_key).collect());
        }
        let mut seen = HashSet::new();
        for param in params {
            if Self::is_self_param(param) {
                continue;
            }
            if !seen.insert(param.name.lexeme().to_owned()) {
                self.error(
                    &param.name,
                    format!("Duplicate parameter '{}'.", param.name.lexeme()),
                );
            }
            let _ = self.convert_current_dt(&param.datatype);
        }
        if let Some(datatype) = return_type {
            let _ = self.convert_current_dt(datatype);
        }
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
    }

    fn associate_method_inference(&mut self, owner: &str, method_name: &str, inferred: Ty) {
        if let Some(info) = self.types.get_mut(owner)
            && let Some(stored) = info
                .methods
                .iter_mut()
                .find(|stored| stored.sig.name == method_name)
        {
            stored.sig.inferred_return = Some(inferred);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FunctionType {
    None,
    Function,
    Method,
    Initializer,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interner::Interner, lexer::Lexer, parser::Parser};

    #[test]
    fn lexical_depth_is_written_into_the_variable_expression() {
        let mut diagnostics = Diagnostics::default();
        let lexer = Lexer::with_interner(
            "Program test; Func outer(): Int { Let value: Int = 1; Return value; }",
            "<resolver-test>",
            Interner::shared(),
        );
        let tokens = lexer.scan_tokens(&mut diagnostics);
        let mut parser = Parser::new(tokens);
        let statements = parser.parse(&mut diagnostics, false).unwrap();
        let mut interpreter = Interpreter::new(false);
        let mut state = ResolverState::default();

        Resolver::new(&mut diagnostics, &mut interpreter, &mut state, false)
            .resolve_statements(&statements);

        assert!(diagnostics.is_empty());
        let statement::Statement::Function(function) = &statements[1] else {
            panic!("expected function declaration");
        };
        let statement::Statement::Block(block) = function.body.as_ref() else {
            panic!("expected function block");
        };
        let statement::Statement::Return(return_statement) = &block.statements[1] else {
            panic!("expected return statement");
        };
        let Some(value) = &return_statement.value else {
            panic!("expected return expression");
        };
        let Expression::Variable(variable) = value.as_ref() else {
            panic!("expected variable expression");
        };
        assert_eq!(variable.slot.get(), Some(0));
    }
}
