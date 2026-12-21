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
    statement::{self, Function, FunctionSig, GenericParam, Param, Statement},
    token::{Object, Token},
    token_type::TokenType,
};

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
    Unknown,
    Array(Box<Ty>),
    Tuple(Vec<Ty>),
    Func(FuncTy),
    Named(String, Vec<Ty>),
    Generic(String),
    Type(String, Vec<Ty>),
    EnumCtor(String, String, Vec<Ty>, Vec<GenericInfo>),
}

#[derive(Clone, Debug, PartialEq)]
struct FuncTy {
    generics: Vec<GenericInfo>,
    params: Vec<Ty>,
    ret: Box<Ty>,
    purity: Purity,
}

#[derive(Clone, Debug, PartialEq)]
struct GenericInfo {
    name: String,
    bounds: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Purity {
    Pure,
    Impure,
    Default,
}

#[derive(Clone, Debug)]
struct VarInfo {
    ty: Ty,
    initialized: bool,
}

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

#[derive(Clone, Debug)]
struct MethodDecl {
    sig: FuncSigInfo,
    body: Option<Box<Statement>>,
}

#[derive(Clone, Debug)]
struct FieldDecl {
    name: Token,
    datatype: DataType,
    visibility: Option<Token>,
}

#[derive(Clone, Debug)]
struct VariantDecl {
    name: Token,
    fields: Vec<DataType>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TypeKind {
    Class,
    Trait,
    Struct,
    Enum,
    Module,
}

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

#[derive(Clone, Debug)]
struct AliasInfo {
    generics: Vec<GenericParam>,
    datatype: DataType,
    visibility: Option<Token>,
}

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

#[derive(Clone, Debug)]
struct MemberAccess {
    ty: Ty,
    is_field: bool,
    dynamic: bool,
}

#[derive(Clone, Debug)]
struct MemberFound {
    ty: Ty,
    declaring: String,
    visibility: Option<Token>,
    is_field: bool,
}

struct ReturnContext {
    expected: Ty,
    flexible: bool,
    inferred: Vec<Ty>,
}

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

#[derive(Clone, Debug, Default)]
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
    generics: HashMap<String, Ty>,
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

    pub fn resolve_statements(&mut self, statements: &[Statement]) {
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

    fn declare_var(&mut self, name: &Token, ty: Ty) {
        if let Some(scope) = self.scopes.last_mut() {
            if scope.contains_key(name.lexeme()) {
                self.diagnostics.token_error(
                    name,
                    "Already a variable defined with this name in this scope.",
                );
            }
            scope.insert(
                name.lexeme().to_owned(),
                VarInfo {
                    ty,
                    initialized: false,
                },
            );
        }
    }

    fn define_var(&mut self, name: &Token) {
        if let Some(scope) = self.scopes.last_mut() {
            if let Some(info) = scope.get_mut(name.lexeme()) {
                info.initialized = true;
            } else {
                scope.insert(
                    name.lexeme().to_owned(),
                    VarInfo {
                        ty: Ty::Unknown,
                        initialized: true,
                    },
                );
            }
        }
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
        path.segments
            .iter()
            .map(|t| t.lexeme().to_owned())
            .collect::<Vec<_>>()
            .join(".")
    }

    fn type_generic_map(generics: &[GenericParam], args: &[Ty]) -> HashMap<String, Ty> {
        let mut map = HashMap::new();
        for (index, param) in generics.iter().enumerate() {
            map.insert(
                param.name.lexeme().to_owned(),
                args.get(index).cloned().unwrap_or(Ty::Unknown),
            );
        }
        map
    }

    fn generic_placeholder_map(generics: &[GenericParam]) -> HashMap<String, Ty> {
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

    fn subst_ty(ty: &Ty, map: &HashMap<String, Ty>) -> Ty {
        match ty {
            Ty::Generic(name) => map.get(name).cloned().unwrap_or_else(|| ty.clone()),
            Ty::Array(inner) => Ty::Array(Box::new(Self::subst_ty(inner, map))),
            Ty::Tuple(elements) => {
                Ty::Tuple(elements.iter().map(|t| Self::subst_ty(t, map)).collect())
            }
            Ty::Func(func) => Ty::Func(FuncTy {
                generics: func.generics.clone(),
                params: func.params.iter().map(|t| Self::subst_ty(t, map)).collect(),
                ret: Box::new(Self::subst_ty(&func.ret, map)),
                purity: func.purity.clone(),
            }),
            Ty::Named(name, args) => Ty::Named(
                name.clone(),
                args.iter().map(|t| Self::subst_ty(t, map)).collect(),
            ),
            Ty::Type(name, args) => Ty::Type(
                name.clone(),
                args.iter().map(|t| Self::subst_ty(t, map)).collect(),
            ),
            Ty::EnumCtor(name, variant, fields, generics) => Ty::EnumCtor(
                name.clone(),
                variant.clone(),
                fields.iter().map(|t| Self::subst_ty(t, map)).collect(),
                generics.clone(),
            ),
            other => other.clone(),
        }
    }

    fn format_ty(ty: &Ty) -> String {
        match ty {
            Ty::Str => "Str".to_string(),
            Ty::Char => "Char".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Int => "Int".to_string(),
            Ty::Int64 => "Int64".to_string(),
            Ty::Float => "Float".to_string(),
            Ty::Float64 => "Float64".to_string(),
            Ty::Void => "Void".to_string(),
            Ty::Unknown => "Unknown".to_string(),
            Ty::Array(inner) => format!("[{}]", Self::format_ty(inner)),
            Ty::Tuple(elements) => format!(
                "({})",
                elements
                    .iter()
                    .map(Self::format_ty)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Ty::Func(func) => format!(
                "Func({})",
                func.params
                    .iter()
                    .map(Self::format_ty)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Ty::Named(name, args) => {
                if args.is_empty() {
                    name.clone()
                } else {
                    format!(
                        "{}<{}>",
                        name,
                        args.iter()
                            .map(Self::format_ty)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
            Ty::Generic(name) => name.clone(),
            Ty::Type(name, _) => name.clone(),
            Ty::EnumCtor(name, variant, _, _) => format!("{}.{}", name, variant),
        }
    }

    fn is_numeric(ty: &Ty) -> bool {
        matches!(ty, Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64)
    }

    fn is_float(ty: &Ty) -> bool {
        matches!(ty, Ty::Float | Ty::Float64)
    }

    fn is_int(ty: &Ty) -> bool {
        matches!(ty, Ty::Int | Ty::Int64)
    }

    fn same_family(expected: &Ty, actual: &Ty) -> bool {
        if expected == actual {
            return true;
        }
        matches!(
            (expected, actual),
            (Ty::Int, Ty::Int64)
                | (Ty::Int64, Ty::Int)
                | (Ty::Float, Ty::Float64)
                | (Ty::Float64, Ty::Float)
        )
    }

    fn resolve_datatype_value(
        &self,
        datatype: &DataType,
        generics: &HashMap<String, Ty>,
        alias_seen: &mut HashSet<String>,
    ) -> Ty {
        match datatype {
            DataType::Primitive(_, primitive) => match primitive {
                PrimitiveDataType::Str => Ty::Str,
                PrimitiveDataType::Char => Ty::Char,
                PrimitiveDataType::Bool => Ty::Bool,
                PrimitiveDataType::Int => Ty::Int,
                PrimitiveDataType::Int64 => Ty::Int64,
                PrimitiveDataType::Float => Ty::Float,
                PrimitiveDataType::Float64 => Ty::Float64,
                PrimitiveDataType::Void => Ty::Void,
            },
            DataType::Array(_, inner) => Ty::Array(Box::new(
                self.resolve_datatype_value(inner, generics, alias_seen),
            )),
            DataType::Tuple(_, elements) => Ty::Tuple(
                elements
                    .iter()
                    .map(|element| self.resolve_datatype_value(element, generics, alias_seen))
                    .collect(),
            ),
            DataType::Function(_, params, returns) => {
                let params = params
                    .iter()
                    .map(|param| self.resolve_datatype_value(param, generics, alias_seen))
                    .collect();
                let ret = returns
                    .as_ref()
                    .map(|returns| self.resolve_datatype_value(returns, generics, alias_seen))
                    .unwrap_or(Ty::Void);
                Ty::Func(FuncTy {
                    generics: vec![],
                    params,
                    ret: Box::new(ret),
                    purity: Purity::Default,
                })
            }
            DataType::SelfType(_) => self.current_self_ty.clone().unwrap_or(Ty::Unknown),
            DataType::Named(_, path, args) => {
                let key = Self::path_key(path);
                if path.segments.len() == 1
                    && let Some(ty) = generics.get(&key)
                {
                    return ty.clone();
                }
                let resolved_args: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.resolve_datatype_value(arg, generics, alias_seen))
                    .collect();
                if let Some(alias) = self.aliases.get(&key) {
                    if !alias_seen.insert(key.clone()) {
                        return Ty::Unknown;
                    }
                    let mut alias_map = HashMap::new();
                    for (index, generic) in alias.generics.iter().enumerate() {
                        alias_map.insert(
                            generic.name.lexeme().to_owned(),
                            resolved_args.get(index).cloned().unwrap_or(Ty::Unknown),
                        );
                    }
                    let target =
                        self.resolve_datatype_value(&alias.datatype, &alias_map, alias_seen);
                    alias_seen.remove(&key);
                    if let Ty::Named(name, target_args) = target {
                        let mut padded = target_args;
                        if let Some(info) = self.types.get(&name) {
                            padded.resize(info.generics.len(), Ty::Unknown);
                            padded.truncate(info.generics.len());
                        }
                        return Ty::Named(name, padded);
                    }
                    return target;
                }
                if let Some(info) = self.types.get(&key) {
                    let mut final_args = resolved_args;
                    final_args.resize(info.generics.len(), Ty::Unknown);
                    final_args.truncate(info.generics.len());
                    return Ty::Named(key, final_args);
                }
                Ty::Named(key, resolved_args)
            }
        }
    }

    fn ty_is_subtype(&self, actual: &Ty, expected: &Ty) -> bool {
        let (Ty::Named(actual_name, actual_args), Ty::Named(expected_name, expected_args)) =
            (actual, expected)
        else {
            return false;
        };
        let mut stack = vec![(actual_name.clone(), actual_args.clone())];
        let mut seen = HashSet::new();
        while let Some((name, args)) = stack.pop() {
            let key = Self::format_ty(&Ty::Named(name.clone(), args.clone()));
            if !seen.insert(key) {
                continue;
            }
            if &name == expected_name {
                let mut args = args;
                args.resize(expected_args.len(), Ty::Unknown);
                args.truncate(expected_args.len());
                if args.len() == expected_args.len()
                    && args
                        .iter()
                        .zip(expected_args.iter())
                        .all(|(actual, expected)| {
                            self.assignable(expected, actual) && self.assignable(actual, expected)
                        })
                {
                    return true;
                }
                continue;
            }
            let Some(info) = self.types.get(&name) else {
                continue;
            };
            let padded = Self::pad_args(info, &args);
            let map = Self::type_generic_map(&info.generics, &padded);
            for supertype in &info.supertypes {
                let mut alias_seen = HashSet::new();
                if let Ty::Named(parent, parent_args) =
                    self.resolve_datatype_value(supertype, &map, &mut alias_seen)
                {
                    stack.push((parent, parent_args));
                }
            }
        }
        false
    }

    fn assignable(&self, expected: &Ty, actual: &Ty) -> bool {
        if matches!(expected, Ty::Unknown) || matches!(actual, Ty::Unknown) {
            return true;
        }
        if Self::same_family(expected, actual) {
            return true;
        }
        if expected == actual {
            return true;
        }
        match (expected, actual) {
            (Ty::Float | Ty::Float64, Ty::Int | Ty::Int64) => true,
            (Ty::Array(expected_inner), Ty::Array(actual_inner)) => {
                self.assignable(expected_inner, actual_inner)
            }
            (Ty::Tuple(expected_items), Ty::Tuple(actual_items)) => {
                expected_items.len() == actual_items.len()
                    && expected_items
                        .iter()
                        .zip(actual_items.iter())
                        .all(|(e, a)| self.assignable(e, a))
            }
            (Ty::Func(expected_func), Ty::Func(actual_func)) => {
                expected_func.params.len() == actual_func.params.len()
                    && expected_func
                        .params
                        .iter()
                        .zip(actual_func.params.iter())
                        .all(|(e, a)| self.assignable(e, a) && self.assignable(a, e))
                    && self.assignable(&expected_func.ret, &actual_func.ret)
            }
            (Ty::Named(expected_name, expected_args), Ty::Named(actual_name, actual_args)) => {
                if expected_name == actual_name {
                    expected_args.len() == actual_args.len()
                        && expected_args
                            .iter()
                            .zip(actual_args.iter())
                            .all(|(e, a)| self.assignable(e, a) && self.assignable(a, e))
                } else if expected_args.len() == actual_args.len()
                    && expected_args
                        .iter()
                        .zip(actual_args.iter())
                        .all(|(e, a)| self.assignable(e, a) && self.assignable(a, e))
                    && self.module_equivalent(actual_name, expected_name)
                {
                    true
                } else {
                    self.ty_is_subtype(actual, expected)
                }
            }
            (Ty::Named(expected_name, _), Ty::Type(actual_name, _)) => expected_name == actual_name,
            _ => false,
        }
    }

    fn is_subtype_name(&self, actual: &str, expected: &str) -> bool {
        if actual == expected {
            return true;
        }
        let mut seen = HashSet::new();
        let mut stack = vec![actual.to_string()];
        while let Some(name) = stack.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            if name == expected {
                return true;
            }
            for parent in self.type_supertype_keys(&name) {
                if parent == expected {
                    return true;
                }
                stack.push(parent);
            }
        }
        false
    }

    fn module_equivalent(&self, left: &str, right: &str) -> bool {
        let qualify = |name: &str| -> Option<(ModuleId, String)> {
            let mut best: Option<(usize, ModuleId, String)> = None;
            for (key, source) in &self.module_sources {
                if name.len() > key.len()
                    && name.starts_with(key.as_str())
                    && name.as_bytes().get(key.len()) == Some(&b'.')
                {
                    let rest = name[key.len() + 1..].to_string();
                    if best.as_ref().is_none_or(|(len, _, _)| key.len() > *len) {
                        best = Some((key.len(), source.clone(), rest));
                    }
                }
            }
            best.map(|(_, source, rest)| (source, rest))
        };
        match (qualify(left), qualify(right)) {
            (Some((left_source, left_rest)), Some((right_source, right_rest))) => {
                left_source == right_source && left_rest == right_rest
            }
            _ => false,
        }
    }

    fn types_compatible(&self, left: &Ty, right: &Ty) -> bool {
        self.assignable(left, right) || self.assignable(right, left)
    }

    fn ty_from_datatype(
        &mut self,
        datatype: &DataType,
        generics: &HashMap<String, Ty>,
        alias_stack: &mut Vec<String>,
    ) -> Ty {
        match datatype {
            DataType::Primitive(_, primitive) => match primitive {
                PrimitiveDataType::Str => Ty::Str,
                PrimitiveDataType::Char => Ty::Char,
                PrimitiveDataType::Bool => Ty::Bool,
                PrimitiveDataType::Int => Ty::Int,
                PrimitiveDataType::Int64 => Ty::Int64,
                PrimitiveDataType::Float => Ty::Float,
                PrimitiveDataType::Float64 => Ty::Float64,
                PrimitiveDataType::Void => Ty::Void,
            },
            DataType::Array(_, inner) => Ty::Array(Box::new(self.ty_from_datatype(
                inner,
                generics,
                alias_stack,
            ))),
            DataType::Tuple(_, elements) => Ty::Tuple(
                elements
                    .iter()
                    .map(|element| self.ty_from_datatype(element, generics, alias_stack))
                    .collect(),
            ),
            DataType::Function(_, params, returns) => {
                let params = params
                    .iter()
                    .map(|param| self.ty_from_datatype(param, generics, alias_stack))
                    .collect();
                let ret = match returns {
                    Some(returns) => self.ty_from_datatype(returns, generics, alias_stack),
                    None => Ty::Void,
                };
                Ty::Func(FuncTy {
                    generics: vec![],
                    params,
                    ret: Box::new(ret),
                    purity: Purity::Default,
                })
            }
            DataType::SelfType(token) => match &self.current_self_ty {
                Some(ty) => ty.clone(),
                None => {
                    self.error(token, "Cannot use Self outside a class or trait.");
                    Ty::Unknown
                }
            },
            DataType::Named(token, path, args) => {
                let key = Self::path_key(path);
                if path.segments.len() == 1
                    && let Some(ty) = generics.get(&key)
                {
                    return ty.clone();
                }
                if let Some(alias) = self.aliases.get(&key).cloned() {
                    if alias_stack.contains(&key) {
                        self.error(token, format!("Cyclic alias '{}'.", key));
                        return Ty::Unknown;
                    }
                    let converted_args: Vec<Ty> = args
                        .iter()
                        .map(|arg| self.ty_from_datatype(arg, generics, alias_stack))
                        .collect();
                    if converted_args.len() != alias.generics.len() {
                        self.error(
                            token,
                            format!(
                                "Alias '{}' expects {} type argument(s) but got {}.",
                                key,
                                alias.generics.len(),
                                converted_args.len()
                            ),
                        );
                    }
                    for (index, generic) in alias.generics.iter().enumerate() {
                        let actual = converted_args.get(index).cloned().unwrap_or(Ty::Unknown);
                        for bound in &generic.bounds {
                            let bound_key = Self::path_key(bound);
                            if !self.suppress_bounds
                                && !self.satisfies_bound(&actual, &bound_key)
                                && alias_stack.is_empty()
                            {
                                self.error(token, format!("Type '{}' does not satisfy bound '{}' for generic parameter '{}'.", Self::format_ty(&actual), bound_key, generic.name.lexeme()));
                            }
                        }
                    }
                    let mut alias_generics = generics.clone();
                    for (index, generic) in alias.generics.iter().enumerate() {
                        alias_generics.insert(
                            generic.name.lexeme().to_owned(),
                            converted_args.get(index).cloned().unwrap_or(Ty::Unknown),
                        );
                    }
                    alias_stack.push(key);
                    let target =
                        self.ty_from_datatype(&alias.datatype, &alias_generics, alias_stack);
                    alias_stack.pop();
                    return target;
                }
                let converted_args: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.ty_from_datatype(arg, generics, alias_stack))
                    .collect();
                if let Some(info) = self.types.get(&key).cloned() {
                    if converted_args.len() != info.generics.len() {
                        self.error(
                            token,
                            format!(
                                "Type '{}' expects {} type argument(s) but got {}.",
                                key,
                                info.generics.len(),
                                converted_args.len()
                            ),
                        );
                    }
                    for (index, generic) in info.generics.iter().enumerate() {
                        let actual = converted_args.get(index).cloned().unwrap_or(Ty::Unknown);
                        for bound in &generic.bounds {
                            let bound_key = Self::path_key(bound);
                            if !self.suppress_bounds
                                && !self.satisfies_bound(&actual, &bound_key)
                                && alias_stack.is_empty()
                            {
                                self.error(token, format!("Type '{}' does not satisfy bound '{}' for generic parameter '{}'.", Self::format_ty(&actual), bound_key, generic.name.lexeme()));
                            }
                        }
                    }
                    let mut final_args = converted_args;
                    final_args.resize(info.generics.len(), Ty::Unknown);
                    final_args.truncate(info.generics.len());
                    return Ty::Named(key, final_args);
                }
                if matches!(
                    key.as_str(),
                    "RuntimeError" | "TypeError" | "Error" | "Exception"
                ) {
                    return Ty::Named(key, vec![]);
                }
                self.error(token, format!("Undefined type '{}'.", key));
                Ty::Unknown
            }
        }
    }

    fn convert_current_dt(&mut self, datatype: &DataType) -> Ty {
        let generics = self.generics.clone();
        let mut stack = vec![];
        self.ty_from_datatype(datatype, &generics, &mut stack)
    }

    fn sig_to_func_ty(&mut self, sig: &FuncSigInfo, outer_generics: &HashMap<String, Ty>) -> Ty {
        let mut map = outer_generics.clone();
        for generic in &sig.generics {
            let name = generic.name.lexeme().to_owned();
            map.insert(name.clone(), Ty::Generic(name));
        }
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        let mut stack = vec![];
        let params = sig
            .params
            .iter()
            .filter(|param| !Self::is_self_param(param))
            .map(|param| self.ty_from_datatype(&param.datatype, &map, &mut stack))
            .collect();
        let ret = match &sig.return_type {
            Some(datatype) => self.ty_from_datatype(datatype, &map, &mut stack),
            None => sig.inferred_return.clone().unwrap_or(Ty::Void),
        };
        self.suppress_bounds = saved_suppress;
        Ty::Func(FuncTy {
            generics: Self::generic_infos(&sig.generics),
            params,
            ret: Box::new(ret),
            purity: sig.purity.clone(),
        })
    }

    fn field_decl_ty(&mut self, declaring: &str, field: &FieldDecl, args: &[Ty]) -> Ty {
        let map = match self.types.get(declaring).cloned() {
            Some(info) => Self::type_generic_map(&info.generics, args),
            None => HashMap::new(),
        };
        let saved_self = self.current_self_ty.clone();
        let padded = self
            .types
            .get(declaring)
            .map(|info| Self::pad_args(info, args))
            .unwrap_or_default();
        self.current_self_ty = Some(Ty::Named(declaring.to_string(), padded));
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        let mut stack = vec![];
        let ty = self.ty_from_datatype(&field.datatype, &map, &mut stack);
        self.suppress_bounds = saved_suppress;
        self.current_self_ty = saved_self;
        ty
    }

    fn method_ty(&mut self, declaring: &str, sig: &FuncSigInfo, args: &[Ty]) -> Ty {
        let outer = match self.types.get(declaring).cloned() {
            Some(info) => Self::type_generic_map(&info.generics, args),
            None => HashMap::new(),
        };
        let saved_self = self.current_self_ty.clone();
        let padded = self
            .types
            .get(declaring)
            .map(|info| Self::pad_args(info, args))
            .unwrap_or_default();
        self.current_self_ty = Some(Ty::Named(declaring.to_string(), padded));
        let ty = self.sig_to_func_ty(sig, &outer);
        self.current_self_ty = saved_self;
        ty
    }

    fn convert_supertype(
        &mut self,
        declaring: &str,
        args: &[Ty],
        supertype: &DataType,
    ) -> Option<(String, Vec<Ty>)> {
        let outer = match self.types.get(declaring).cloned() {
            Some(info) => Self::type_generic_map(&info.generics, args),
            None => HashMap::new(),
        };
        let saved_self = self.current_self_ty.clone();
        let padded = self
            .types
            .get(declaring)
            .map(|info| Self::pad_args(info, args))
            .unwrap_or_default();
        self.current_self_ty = Some(Ty::Named(declaring.to_string(), padded));
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        let mut stack = vec![];
        let result = match self.ty_from_datatype(supertype, &outer, &mut stack) {
            Ty::Named(name, args) => Some((name, args)),
            _ => None,
        };
        self.suppress_bounds = saved_suppress;
        self.current_self_ty = saved_self;
        result
    }

    fn find_field_decl(
        &mut self,
        type_name: &str,
        type_args: &[Ty],
        field_name: &str,
        visited: &mut HashSet<String>,
    ) -> Option<(String, FieldDecl, Vec<Ty>)> {
        if !visited.insert(type_name.to_string()) {
            return None;
        }
        let info = self.types.get(type_name).cloned()?;
        let args = Self::pad_args(&info, type_args);
        if let Some(field) = info
            .fields
            .iter()
            .find(|field| field.name.lexeme() == field_name)
            .cloned()
        {
            return Some((type_name.to_string(), field, args));
        }
        if matches!(info.kind, TypeKind::Class | TypeKind::Trait) {
            for supertype in info.supertypes.clone() {
                if let Some((parent, parent_args)) =
                    self.convert_supertype(type_name, &args, &supertype)
                    && let Some(found) =
                        self.find_field_decl(&parent, &parent_args, field_name, visited)
                {
                    return Some(found);
                }
            }
        }
        None
    }

    fn find_method_decl(
        &mut self,
        type_name: &str,
        type_args: &[Ty],
        method_name: &str,
        visited: &mut HashSet<String>,
    ) -> Option<(String, MethodDecl, Vec<Ty>)> {
        if !visited.insert(type_name.to_string()) {
            return None;
        }
        let info = self.types.get(type_name).cloned()?;
        let args = Self::pad_args(&info, type_args);
        if let Some(method) = info
            .methods
            .iter()
            .find(|method| method.sig.name == method_name)
            .cloned()
        {
            return Some((type_name.to_string(), method, args));
        }
        if matches!(info.kind, TypeKind::Class | TypeKind::Trait) {
            for supertype in info.supertypes.clone() {
                if let Some((parent, parent_args)) =
                    self.convert_supertype(type_name, &args, &supertype)
                    && let Some(found) =
                        self.find_method_decl(&parent, &parent_args, method_name, visited)
                {
                    return Some(found);
                }
            }
        }
        None
    }

    fn lookup_member_in_type(
        &mut self,
        type_name: &str,
        type_args: &[Ty],
        member_name: &str,
    ) -> Option<MemberFound> {
        let mut visited = HashSet::new();
        if let Some((declaring, field, args)) =
            self.find_field_decl(type_name, type_args, member_name, &mut visited)
        {
            let ty = self.field_decl_ty(&declaring, &field, &args);
            return Some(MemberFound {
                ty,
                declaring,
                visibility: field.visibility.clone(),
                is_field: true,
            });
        }
        let mut visited = HashSet::new();
        if let Some((declaring, method, args)) =
            self.find_method_decl(type_name, type_args, member_name, &mut visited)
        {
            let ty = self.method_ty(&declaring, &method.sig, &args);
            return Some(MemberFound {
                ty,
                declaring,
                visibility: method.sig.visibility.clone(),
                is_field: false,
            });
        }
        None
    }

    fn check_member_visibility(
        &mut self,
        token: &Token,
        declaring: &str,
        visibility: &Option<Token>,
    ) {
        if let Some(vis) = visibility
            && vis.token_type() == TokenType::Private
            && self.current_class_name.as_deref() != Some(declaring)
        {
            self.error(
                token,
                format!(
                    "Cannot access private member '{}' of '{}'.",
                    token.lexeme(),
                    declaring
                ),
            );
        }
    }

    fn collect_missing_fields(
        &mut self,
        type_name: &str,
        type_args: &[Ty],
        provided: &HashSet<String>,
        missing: &mut Vec<String>,
        visited: &mut HashSet<String>,
    ) {
        if !visited.insert(type_name.to_string()) {
            return;
        }
        let Some(info) = self.types.get(type_name).cloned() else {
            return;
        };
        let args = Self::pad_args(&info, type_args);
        for field in &info.fields {
            if !provided.contains(field.name.lexeme())
                && !missing
                    .iter()
                    .any(|name| name.as_str() == field.name.lexeme())
            {
                missing.push(field.name.lexeme().to_owned());
            }
        }
        if matches!(info.kind, TypeKind::Class | TypeKind::Trait) {
            for supertype in info.supertypes.clone() {
                if let Some((parent, parent_args)) =
                    self.convert_supertype(type_name, &args, &supertype)
                {
                    self.collect_missing_fields(&parent, &parent_args, provided, missing, visited);
                }
            }
        }
    }

    fn pattern_token(pattern: &Pattern) -> Option<Token> {
        match pattern {
            Pattern::Wildcard => None,
            Pattern::Literal(literal) => Self::expression_token(&literal.value),
            Pattern::Capture(capture) => capture.path.segments.last().cloned(),
            Pattern::Struct(struct_pattern) => struct_pattern.name.segments.last().cloned(),
            Pattern::TupleVariant(variant) => variant.name.segments.last().cloned(),
            Pattern::Tuple(tuple) => tuple.elements.iter().find_map(Self::pattern_token),
        }
    }

    fn unknown_args_for(&self, type_name: &str) -> Vec<Ty> {
        self.types
            .get(type_name)
            .map(|info| vec![Ty::Unknown; info.generics.len()])
            .unwrap_or_default()
    }

    fn member_access(&mut self, object_ty: &Ty, name: &Token) -> MemberAccess {
        match object_ty {
            Ty::Unknown => MemberAccess {
                ty: Ty::Unknown,
                is_field: true,
                dynamic: true,
            },
            Ty::Type(type_name, args) => {
                let Some(info) = self.types.get(type_name).cloned() else {
                    self.error(name, format!("Undefined type '{}'.", type_name));
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: true,
                        dynamic: true,
                    };
                };
                if info.kind != TypeKind::Enum {
                    self.error(name, "Only instances and enums have properties.");
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: false,
                        dynamic: false,
                    };
                }
                let Some(variant) = info
                    .variants
                    .iter()
                    .find(|variant| variant.name.lexeme() == name.lexeme())
                    .cloned()
                else {
                    self.error(
                        name,
                        format!(
                            "Undefined variant '{}' of enum '{}'.",
                            name.lexeme(),
                            type_name
                        ),
                    );
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: false,
                        dynamic: false,
                    };
                };
                if variant.fields.is_empty() {
                    return MemberAccess {
                        ty: Ty::Named(type_name.clone(), args.clone()),
                        is_field: false,
                        dynamic: false,
                    };
                }
                let map = Self::generic_placeholder_map(&info.generics);
                let mut stack = vec![];
                let field_tys = variant
                    .fields
                    .iter()
                    .map(|field| self.ty_from_datatype(field, &map, &mut stack))
                    .collect();
                MemberAccess {
                    ty: Ty::EnumCtor(
                        type_name.clone(),
                        variant.name.lexeme().to_owned(),
                        field_tys,
                        Self::generic_infos(&info.generics),
                    ),
                    is_field: false,
                    dynamic: false,
                }
            }
            Ty::Named(type_name, args) => {
                let Some(info) = self.types.get(type_name).cloned() else {
                    self.error(name, format!("Undefined type '{}'.", type_name));
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: true,
                        dynamic: true,
                    };
                };
                if info.kind == TypeKind::Enum {
                    self.error(
                        name,
                        format!("Values of enum '{}' have no properties.", type_name),
                    );
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: false,
                        dynamic: false,
                    };
                }
                if let Some(found) = self.lookup_member_in_type(type_name, args, name.lexeme()) {
                    self.check_member_visibility(name, &found.declaring, &found.visibility);
                    return MemberAccess {
                        ty: found.ty,
                        is_field: found.is_field,
                        dynamic: false,
                    };
                }
                if info.kind == TypeKind::Module {
                    if let Some((_, exports)) = self.modules.get(type_name).cloned() {
                        if let Some(member_info) = exports.types.get(name.lexeme()) {
                            let args = vec![Ty::Unknown; member_info.generics.len()];
                            return MemberAccess {
                                ty: Ty::Type(format!("{}.{}", type_name, name.lexeme()), args),
                                is_field: false,
                                dynamic: false,
                            };
                        }
                        if let Some((alias_token, _)) = exports.modules.get(name.lexeme()) {
                            let _ = alias_token;
                            return MemberAccess {
                                ty: Ty::Named(format!("{}.{}", type_name, name.lexeme()), vec![]),
                                is_field: true,
                                dynamic: false,
                            };
                        }
                        let message = if exports.all_names.contains(name.lexeme()) {
                            format!(
                                "Module '{}' does not export '{}'.",
                                type_name,
                                name.lexeme()
                            )
                        } else {
                            format!("Module '{}' has no member '{}'.", type_name, name.lexeme())
                        };
                        self.error(name, message);
                    }
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: true,
                        dynamic: true,
                    };
                }
                if info.kind == TypeKind::Trait
                    && self.current_class_name.as_deref() == Some(type_name.as_str())
                    && self.current_type_kind == Some(TypeKind::Trait)
                {
                    return MemberAccess {
                        ty: Ty::Unknown,
                        is_field: true,
                        dynamic: true,
                    };
                }
                self.error(
                    name,
                    format!(
                        "Undefined property '{}' on type '{}'.",
                        name.lexeme(),
                        Self::format_ty(object_ty)
                    ),
                );
                MemberAccess {
                    ty: Ty::Unknown,
                    is_field: true,
                    dynamic: true,
                }
            }
            Ty::Generic(generic_name) => {
                let bounds = self
                    .generic_bounds
                    .get(generic_name)
                    .cloned()
                    .unwrap_or_default();
                for bound in bounds {
                    let trait_args = self.unknown_args_for(&bound);
                    let mut visited = HashSet::new();
                    if let Some((declaring, method, args)) =
                        self.find_method_decl(&bound, &trait_args, name.lexeme(), &mut visited)
                    {
                        let ty = self.method_ty(&declaring, &method.sig, &args);
                        return MemberAccess {
                            ty,
                            is_field: false,
                            dynamic: false,
                        };
                    }
                }
                self.error(
                    name,
                    format!(
                        "Undefined property '{}' on generic type '{}'.",
                        name.lexeme(),
                        generic_name
                    ),
                );
                MemberAccess {
                    ty: Ty::Unknown,
                    is_field: true,
                    dynamic: true,
                }
            }
            _ => {
                self.error(name, "Only instances and enums have properties.");
                MemberAccess {
                    ty: Ty::Unknown,
                    is_field: false,
                    dynamic: false,
                }
            }
        }
    }

    fn satisfies_bound(&self, ty: &Ty, trait_name: &str) -> bool {
        match ty {
            Ty::Unknown => true,
            Ty::Generic(name) if name.starts_with('$') => true,
            Ty::Generic(name) => self
                .generic_bounds
                .get(name)
                .map(|bounds| {
                    bounds
                        .iter()
                        .any(|bound| bound == trait_name || self.is_subtype_name(bound, trait_name))
                })
                .unwrap_or(false),
            Ty::Named(name, _) => self.is_subtype_name(name, trait_name),
            Ty::Type(name, _) => name == trait_name,
            _ => false,
        }
    }

    fn bind_generic_bounds(
        &mut self,
        infos: &[GenericInfo],
        map: &mut HashMap<String, Ty>,
        token: &Token,
    ) {
        for info in infos {
            let inferred = map.get(&info.name).cloned().unwrap_or(Ty::Unknown);
            map.entry(info.name.clone())
                .or_insert_with(|| inferred.clone());
            for bound in &info.bounds {
                if !self.satisfies_bound(&inferred, bound) {
                    self.error(
                        token,
                        format!(
                            "Type '{}' does not satisfy bound '{}' for generic parameter '{}'.",
                            Self::format_ty(&inferred),
                            bound,
                            info.name
                        ),
                    );
                }
            }
        }
    }

    fn infer_from(
        pattern: &Ty,
        actual: &Ty,
        allowed: &HashSet<String>,
        map: &mut HashMap<String, Ty>,
    ) {
        match pattern {
            Ty::Generic(name) => {
                if allowed.contains(name) {
                    let replace = match map.get(name) {
                        None => true,
                        Some(Ty::Unknown) => !matches!(actual, Ty::Unknown),
                        _ => false,
                    };
                    if replace {
                        map.insert(name.clone(), actual.clone());
                    }
                }
            }
            Ty::Array(pattern_inner) => {
                if let Ty::Array(actual_inner) = actual {
                    Self::infer_from(pattern_inner, actual_inner, allowed, map);
                }
            }
            Ty::Tuple(pattern_items) => {
                if let Ty::Tuple(actual_items) = actual {
                    for (p, a) in pattern_items.iter().zip(actual_items.iter()) {
                        Self::infer_from(p, a, allowed, map);
                    }
                }
            }
            Ty::Func(pattern_func) => {
                if let Ty::Func(actual_func) = actual {
                    for (p, a) in pattern_func.params.iter().zip(actual_func.params.iter()) {
                        Self::infer_from(p, a, allowed, map);
                    }
                    Self::infer_from(&pattern_func.ret, &actual_func.ret, allowed, map);
                }
            }
            Ty::Named(pattern_name, pattern_args) => {
                if let Ty::Named(actual_name, actual_args) = actual
                    && pattern_name == actual_name
                {
                    for (p, a) in pattern_args.iter().zip(actual_args.iter()) {
                        Self::infer_from(p, a, allowed, map);
                    }
                }
            }
            _ => (),
        }
    }

    fn check_func_call(
        &mut self,
        func: &FuncTy,
        arguments: &[Rc<Expression>],
        token: &Token,
        callee_name: &str,
    ) -> Ty {
        let arg_tys: Vec<Ty> = arguments.iter().map(|arg| self.check_expr(arg)).collect();
        if self.current_pure && func.purity != Purity::Pure {
            self.error(
                token,
                format!(
                    "Pure function cannot call '{}' because it is not Pure.",
                    callee_name
                ),
            );
        }
        if arg_tys.len() != func.params.len() {
            self.error(
                token,
                format!(
                    "Expected {} argument(s) for '{}' but got {}.",
                    func.params.len(),
                    callee_name,
                    arg_tys.len()
                ),
            );
        }
        let allowed: HashSet<String> = func.generics.iter().map(|g| g.name.clone()).collect();
        let mut map = HashMap::new();
        for (param, arg_ty) in func.params.iter().zip(arg_tys.iter()) {
            Self::infer_from(param, arg_ty, &allowed, &mut map);
        }
        if let Some(hint) = self.inference_hint.clone() {
            let before = map.clone();
            Self::infer_from(&func.ret, &hint, &allowed, &mut map);
            if map != before {
                self.inference_hint = None;
            }
        }
        self.bind_generic_bounds(&func.generics, &mut map, token);
        for (index, (param, arg_ty)) in func.params.iter().zip(arg_tys.iter()).enumerate() {
            let expected = Self::subst_ty(param, &map);
            if !self.assignable(&expected, arg_ty) {
                self.error(
                    token,
                    format!(
                        "Argument {} of '{}' expects type '{}' but got '{}'.",
                        index + 1,
                        callee_name,
                        Self::format_ty(&expected),
                        Self::format_ty(arg_ty)
                    ),
                );
            }
        }
        Self::subst_ty(&func.ret, &map)
    }

    fn check_enum_ctor_call(
        &mut self,
        enum_name: &str,
        variant: &str,
        field_tys: &[Ty],
        generic_infos: &[GenericInfo],
        arguments: &[Rc<Expression>],
        token: &Token,
    ) -> Ty {
        let arg_tys: Vec<Ty> = arguments.iter().map(|arg| self.check_expr(arg)).collect();
        if arg_tys.len() != field_tys.len() {
            self.error(
                token,
                format!(
                    "Expected {} argument(s) for '{}.{}' but got {}.",
                    field_tys.len(),
                    enum_name,
                    variant,
                    arg_tys.len()
                ),
            );
        }
        let allowed: HashSet<String> = generic_infos.iter().map(|g| g.name.clone()).collect();
        let mut map = HashMap::new();
        for (field, arg_ty) in field_tys.iter().zip(arg_tys.iter()) {
            Self::infer_from(field, arg_ty, &allowed, &mut map);
        }
        self.bind_generic_bounds(generic_infos, &mut map, token);
        for (index, (field, arg_ty)) in field_tys.iter().zip(arg_tys.iter()).enumerate() {
            let expected = Self::subst_ty(field, &map);
            if !self.assignable(&expected, arg_ty) {
                self.error(
                    token,
                    format!(
                        "Argument {} of '{}.{}' expects type '{}' but got '{}'.",
                        index + 1,
                        enum_name,
                        variant,
                        Self::format_ty(&expected),
                        Self::format_ty(arg_ty)
                    ),
                );
            }
        }
        let args = generic_infos
            .iter()
            .map(|g| map.get(&g.name).cloned().unwrap_or(Ty::Unknown))
            .collect();
        Ty::Named(enum_name.to_string(), args)
    }

    fn check_callable_body(&mut self, context: CallableBodyContext<'_>) -> Ty {
        let CallableBodyContext {
            params,
            generics,
            return_type,
            body,
            function_type,
            purity,
            flexible,
            token,
        } = context;
        let saved_function = self.current_function;
        let saved_purity = self.current_pure;
        let saved_callable_token = self.current_callable_token.clone();
        let saved_return = self.current_return_type.clone();
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        let saved_loop_depth = self.loop_depth;
        let saved_hint = self.inference_hint.clone();
        self.inference_hint = None;
        self.current_function = function_type;
        self.current_pure = purity == Purity::Pure;
        self.current_callable_token = Some(token.clone());
        for generic in generics {
            let name = generic.name.lexeme().to_owned();
            self.generics
                .insert(name.clone(), Ty::Generic(name.clone()));
            self.generic_bounds
                .insert(name, generic.bounds.iter().map(Self::path_key).collect());
        }
        let expected = match return_type {
            Some(datatype) => self.convert_current_dt(datatype),
            None => {
                if flexible {
                    Ty::Unknown
                } else {
                    Ty::Void
                }
            }
        };
        self.current_return_type = expected.clone();
        self.return_contexts.push(ReturnContext {
            expected: expected.clone(),
            flexible,
            inferred: vec![],
        });
        self.loop_depth = 0;
        let mut self_scope = false;
        if matches!(
            function_type,
            FunctionType::Method | FunctionType::Initializer
        ) && let Some(self_ty) = self.current_self_ty.clone()
        {
            self.begin_scope();
            let self_token =
                Token::new(TokenType::SelfTerm, "Self".to_string(), None, token.line());
            self.declare_var(&self_token, self_ty);
            self.define_var(&self_token);
            self_scope = true;
        }
        self.begin_scope();
        for param in params {
            if Self::is_self_param(param) {
                continue;
            }
            let ty = self.convert_current_dt(&param.datatype);
            self.declare_var(&param.name, ty.clone());
            self.define_var(&param.name);
        }
        let (body_ty, body_produces_value) = match body {
            Statement::Block(block) => {
                let mut last_ty = Ty::Void;
                for statement in &block.statements {
                    last_ty = self.resolve_statement(statement);
                }
                match &block.trailing_expr {
                    Some(expr) => {
                        let ty = self.check_expr(expr);
                        (ty, true)
                    }
                    None => {
                        let produces = !matches!(last_ty, Ty::Void);
                        (last_ty, produces)
                    }
                }
            }
            Statement::Expr(expr_statement) => {
                let ty = self.check_expr(&expr_statement.expression);
                (ty, true)
            }
            other => {
                let ty = self.resolve_statement(other);
                (ty, false)
            }
        };
        let context = self.return_contexts.pop().expect("return context");
        if !flexible && body_produces_value && !self.assignable(&expected, &body_ty) {
            self.error(
                token,
                format!(
                    "Expected return type '{}' but got '{}'.",
                    Self::format_ty(&expected),
                    Self::format_ty(&body_ty)
                ),
            );
        }
        let mut result_return = expected.clone();
        if flexible {
            let mut values = context.inferred;
            if body_produces_value {
                values.push(body_ty);
            }
            let mut chosen: Option<Ty> = None;
            for value in values {
                if matches!(value, Ty::Void) {
                    continue;
                }
                match &chosen {
                    None => chosen = Some(value),
                    Some(existing) => {
                        if matches!(existing, Ty::Unknown) {
                            if !matches!(value, Ty::Unknown) {
                                chosen = Some(value);
                            }
                        } else if !matches!(value, Ty::Unknown)
                            && !self.types_compatible(existing, &value)
                        {
                            self.error(
                                token,
                                format!(
                                    "Inconsistent return types '{}' and '{}'.",
                                    Self::format_ty(existing),
                                    Self::format_ty(&value)
                                ),
                            );
                        }
                    }
                }
            }
            result_return = chosen.unwrap_or(Ty::Void);
        }
        self.end_scope();
        if self_scope {
            self.end_scope();
        }
        self.loop_depth = saved_loop_depth;
        self.current_function = saved_function;
        self.current_pure = saved_purity;
        self.current_callable_token = saved_callable_token;
        self.current_return_type = saved_return;
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        self.inference_hint = saved_hint;
        result_return
    }

    fn check_expr(&mut self, expression: &Rc<Expression>) -> Ty {
        expression.accept(self)
    }

    fn synthetic_token() -> Token {
        Token::new(TokenType::Eof, "".to_string(), None, 0)
    }

    fn expression_token(expression: &Rc<Expression>) -> Option<Token> {
        match expression.as_ref() {
            Expression::Variable(expr) => Some(expr.name.clone()),
            Expression::Call(expr) => Some(expr.paren.clone()),
            Expression::Get(expr) => Some(expr.name.clone()),
            Expression::Index(expr) => Some(expr.bracket.clone()),
            Expression::Slice(expr) => Some(expr.bracket.clone()),
            Expression::Binary(expr) => Some(expr.operator.clone()),
            Expression::Unary(expr) => Some(expr.operator.clone()),
            Expression::Ternary(expr) => Some(expr.conditional_operator.clone()),
            Expression::Logical(expr) => Some(expr.operator.clone()),
            Expression::Cast(expr) => Some(expr.as_operator.clone()),
            Expression::Grouping(expr) => Self::expression_token(&expr.expression),
            Expression::Comma(expr) => expr.expressions.last().and_then(Self::expression_token),
            Expression::Array(expr) => expr.elements.first().and_then(Self::expression_token),
            Expression::Tuple(expr) => expr.elements.first().and_then(Self::expression_token),
            Expression::Interpolated(expr) => expr.parts.iter().find_map(|part| match part {
                InterpolationPart::Expression(expr) => Self::expression_token(expr),
                _ => None,
            }),
            Expression::StructInit(expr) => expr.name.segments.last().cloned(),
            Expression::Lambda(expr) => expr.params.first().map(|param| param.name.clone()),
            Expression::Literal(_) => None,
        }
    }

    fn unify_branch_types(&mut self, left: Ty, right: Ty, token: &Token, context: &str) -> Ty {
        if matches!(left, Ty::Unknown) {
            return right;
        }
        if matches!(right, Ty::Unknown) {
            return left;
        }
        if self.assignable(&left, &right) && !self.assignable(&right, &left) {
            return left;
        }
        if self.assignable(&right, &left) {
            return right;
        }
        if self.types_compatible(&left, &right) {
            return left;
        }
        self.error(
            token,
            format!(
                "{} branches have incompatible types '{}' and '{}'.",
                context,
                Self::format_ty(&left),
                Self::format_ty(&right)
            ),
        );
        Ty::Unknown
    }

    fn cast_possible(&self, from: &Ty, to: &Ty) -> bool {
        if matches!(from, Ty::Unknown) || matches!(to, Ty::Unknown) {
            return true;
        }
        if from == to || self.assignable(to, from) {
            return true;
        }
        match (from, to) {
            (
                Ty::Str | Ty::Char | Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64 | Ty::Bool,
                Ty::Str,
            ) => true,
            (
                Ty::Char | Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64 | Ty::Bool,
                Ty::Int | Ty::Int64,
            ) => true,
            (
                Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64 | Ty::Char | Ty::Bool,
                Ty::Float | Ty::Float64,
            ) => true,
            (
                Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64 | Ty::Char | Ty::Str | Ty::Bool,
                Ty::Bool,
            ) => true,
            (Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64 | Ty::Str | Ty::Char, Ty::Char) => true,
            (Ty::Void, Ty::Void) => true,
            (Ty::Array(from_inner), Ty::Array(to_inner)) => {
                self.cast_possible(from_inner, to_inner)
            }
            (Ty::Tuple(from_items), Ty::Tuple(to_items)) => {
                from_items.len() == to_items.len()
                    && from_items
                        .iter()
                        .zip(to_items.iter())
                        .all(|(f, t)| self.cast_possible(f, t))
            }
            (Ty::Func(from_func), Ty::Func(to_func)) => {
                from_func.params.len() == to_func.params.len()
            }
            (Ty::Named(from_name, _), Ty::Named(to_name, _)) => {
                let from_kind = self.types.get(from_name).map(|i| i.kind);
                let to_kind = self.types.get(to_name).map(|i| i.kind);
                if from_kind == Some(TypeKind::Enum) || to_kind == Some(TypeKind::Enum) {
                    from_name == to_name
                } else {
                    self.ty_is_subtype(from, to) || self.ty_is_subtype(to, from)
                }
            }
            (Ty::EnumCtor(_, _, _, _), Ty::Named(to_name, _)) => {
                if let Ty::EnumCtor(from_name, _, _, _) = from {
                    from_name == to_name
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn require_bool(&mut self, ty: &Ty, token: &Token, context: &str) {
        if !matches!(ty, Ty::Bool | Ty::Unknown) {
            self.error(
                token,
                format!("{} must be Bool, got '{}'.", context, Self::format_ty(ty)),
            );
        }
    }

    fn int_literal(expression: &Rc<Expression>) -> Option<i64> {
        match expression.as_ref() {
            Expression::Literal(literal) => match &literal.value {
                Some(Object::Integer(value)) => Some(*value),
                _ => None,
            },
            Expression::Grouping(grouping) => Self::int_literal(&grouping.expression),
            _ => None,
        }
    }

    fn arrow_binary_type(&mut self, operator: &Token, left: Ty, right: Ty) -> Ty {
        let token_type = operator.token_type();
        if matches!(left, Ty::Unknown) || matches!(right, Ty::Unknown) {
            return match token_type {
                TokenType::EqualEqual | TokenType::BangEqual => Ty::Bool,
                _ => Ty::Unknown,
            };
        }
        match token_type {
            TokenType::EqualEqual | TokenType::BangEqual => Ty::Bool,
            TokenType::Lesser
            | TokenType::LesserEqual
            | TokenType::Greater
            | TokenType::GreaterEqual => {
                let valid = (Self::is_numeric(&left) && Self::is_numeric(&right))
                    || (matches!(left, Ty::Char) && matches!(right, Ty::Char));
                if !valid {
                    self.error(
                        operator,
                        format!(
                            "Operator '{}' cannot compare '{}' and '{}'.",
                            operator.lexeme(),
                            Self::format_ty(&left),
                            Self::format_ty(&right)
                        ),
                    );
                }
                Ty::Bool
            }
            TokenType::Plus => {
                if matches!(left, Ty::Str | Ty::Char) && matches!(right, Ty::Str | Ty::Char) {
                    Ty::Str
                } else if Self::is_numeric(&left) && Self::is_numeric(&right) {
                    if Self::is_float(&left) || Self::is_float(&right) {
                        Ty::Float64
                    } else if matches!(left, Ty::Int64) && matches!(right, Ty::Int64) {
                        Ty::Int64
                    } else {
                        Ty::Int
                    }
                } else {
                    self.error(
                        operator,
                        format!(
                            "Operator '+' cannot be applied to '{}' and '{}'.",
                            Self::format_ty(&left),
                            Self::format_ty(&right)
                        ),
                    );
                    Ty::Unknown
                }
            }
            TokenType::Minus
            | TokenType::Star
            | TokenType::Slash
            | TokenType::Percent
            | TokenType::StarStar => {
                if Self::is_numeric(&left) && Self::is_numeric(&right) {
                    if Self::is_float(&left) || Self::is_float(&right) {
                        Ty::Float64
                    } else if matches!(left, Ty::Int64) && matches!(right, Ty::Int64) {
                        Ty::Int64
                    } else {
                        Ty::Int
                    }
                } else {
                    self.error(
                        operator,
                        format!(
                            "Operator '{}' cannot be applied to '{}' and '{}'.",
                            operator.lexeme(),
                            Self::format_ty(&left),
                            Self::format_ty(&right)
                        ),
                    );
                    Ty::Unknown
                }
            }
            TokenType::Pipe
            | TokenType::Caret
            | TokenType::Ampersand
            | TokenType::LesserLesser
            | TokenType::GreaterGreater => {
                if Self::is_int(&left) && Self::is_int(&right) {
                    if matches!(left, Ty::Int64) && matches!(right, Ty::Int64) {
                        Ty::Int64
                    } else {
                        Ty::Int
                    }
                } else {
                    self.error(
                        operator,
                        format!(
                            "Operator '{}' requires Int operands, got '{}' and '{}'.",
                            operator.lexeme(),
                            Self::format_ty(&left),
                            Self::format_ty(&right)
                        ),
                    );
                    Ty::Unknown
                }
            }
            _ => {
                self.error(operator, "Unsupported binary operator.");
                Ty::Unknown
            }
        }
    }

    fn collect_generic_names(ty: &Ty, names: &mut HashSet<String>) {
        match ty {
            Ty::Generic(name) => {
                names.insert(name.clone());
            }
            Ty::Array(inner) => Self::collect_generic_names(inner, names),
            Ty::Tuple(items) => {
                for item in items {
                    Self::collect_generic_names(item, names);
                }
            }
            Ty::Named(_, args) => {
                for arg in args {
                    Self::collect_generic_names(arg, names);
                }
            }
            Ty::Func(func) => {
                for param in &func.params {
                    Self::collect_generic_names(param, names);
                }
                Self::collect_generic_names(&func.ret, names);
            }
            _ => (),
        }
    }

    fn check_type_call(
        &mut self,
        type_name: &str,
        _type_args: &[Ty],
        arguments: &[Rc<Expression>],
        token: &Token,
    ) -> Ty {
        let Some(info) = self.types.get(type_name).cloned() else {
            for argument in arguments {
                self.check_expr(argument);
            }
            self.error(token, format!("Undefined type '{}'.", type_name));
            return Ty::Unknown;
        };
        match info.kind {
            TypeKind::Class | TypeKind::Struct => {
                let placeholder_args: Vec<Ty> = info
                    .generics
                    .iter()
                    .map(|g| Ty::Generic(g.name.lexeme().to_owned()))
                    .collect();
                if info.kind == TypeKind::Struct {
                    let arg_tys: Vec<Ty> =
                        arguments.iter().map(|arg| self.check_expr(arg)).collect();
                    if !arg_tys.is_empty() {
                        self.error(
                            token,
                            format!(
                                "Struct '{}' cannot be constructed with arguments.",
                                type_name
                            ),
                        );
                    }
                    return Ty::Named(
                        type_name.to_string(),
                        vec![Ty::Unknown; info.generics.len()],
                    );
                }
                let mut visited = HashSet::new();
                let init =
                    self.find_method_decl(type_name, &placeholder_args, "init", &mut visited);
                if let Some((declaring, method, declaring_args)) = init {
                    let func = match self.method_ty(&declaring, &method.sig, &declaring_args) {
                        Ty::Func(func) => func,
                        _ => {
                            return Ty::Named(
                                type_name.to_string(),
                                vec![Ty::Unknown; info.generics.len()],
                            );
                        }
                    };
                    let arg_tys: Vec<Ty> =
                        arguments.iter().map(|arg| self.check_expr(arg)).collect();
                    if self.current_pure && func.purity != Purity::Pure {
                        self.error(
                            token,
                            format!(
                                "Pure function cannot construct '{}' with an impure initializer.",
                                type_name
                            ),
                        );
                    }
                    if arg_tys.len() != func.params.len() {
                        self.error(
                            token,
                            format!(
                                "Expected {} argument(s) for '{}' but got {}.",
                                func.params.len(),
                                type_name,
                                arg_tys.len()
                            ),
                        );
                    }
                    let mut allowed: HashSet<String> = info
                        .generics
                        .iter()
                        .map(|g| g.name.lexeme().to_owned())
                        .collect();
                    for generic in &func.generics {
                        allowed.insert(generic.name.clone());
                    }
                    let mut map = HashMap::new();
                    for param in &func.params {
                        Self::collect_generic_names(param, &mut allowed);
                    }
                    for (param, arg_ty) in func.params.iter().zip(arg_tys.iter()) {
                        Self::infer_from(param, arg_ty, &allowed, &mut map);
                    }
                    let mut generic_infos = Self::generic_infos(&info.generics);
                    generic_infos.extend(func.generics.iter().cloned());
                    self.bind_generic_bounds(&generic_infos, &mut map, token);
                    for (index, (param, arg_ty)) in
                        func.params.iter().zip(arg_tys.iter()).enumerate()
                    {
                        let expected = Self::subst_ty(param, &map);
                        if !self.assignable(&expected, arg_ty) {
                            self.error(
                                token,
                                format!(
                                    "Argument {} of '{}' expects type '{}' but got '{}'.",
                                    index + 1,
                                    type_name,
                                    Self::format_ty(&expected),
                                    Self::format_ty(arg_ty)
                                ),
                            );
                        }
                    }
                    let args = info
                        .generics
                        .iter()
                        .map(|g| map.get(g.name.lexeme()).cloned().unwrap_or(Ty::Unknown))
                        .collect();
                    Ty::Named(type_name.to_string(), args)
                } else {
                    let arg_tys: Vec<Ty> =
                        arguments.iter().map(|arg| self.check_expr(arg)).collect();
                    if !arg_tys.is_empty() {
                        self.error(
                            token,
                            format!(
                                "Expected 0 argument(s) for '{}' but got {}.",
                                type_name,
                                arg_tys.len()
                            ),
                        );
                    }
                    let args = if info.generics.is_empty() {
                        vec![]
                    } else {
                        vec![Ty::Unknown; info.generics.len()]
                    };
                    Ty::Named(type_name.to_string(), args)
                }
            }
            TypeKind::Enum => {
                for argument in arguments {
                    self.check_expr(argument);
                }
                self.error(
                    token,
                    format!(
                        "Enum '{}' cannot be called directly; access a variant.",
                        type_name
                    ),
                );
                Ty::Unknown
            }
            TypeKind::Trait => {
                for argument in arguments {
                    self.check_expr(argument);
                }
                self.error(
                    token,
                    format!("Trait '{}' cannot be constructed.", type_name),
                );
                Ty::Unknown
            }
            TypeKind::Module => {
                for argument in arguments {
                    self.check_expr(argument);
                }
                self.error(token, format!("Module '{}' cannot be called.", type_name));
                Ty::Unknown
            }
        }
    }

    fn generic_placeholder_types(generics: &[GenericParam]) -> HashMap<String, Ty> {
        generics
            .iter()
            .enumerate()
            .map(|(index, generic)| {
                (
                    generic.name.lexeme().to_owned(),
                    Ty::Generic(format!("$T{}", index)),
                )
            })
            .collect()
    }

    fn generic_value_map(&self, owner: &str, args: &[Ty]) -> HashMap<String, Ty> {
        let Some(info) = self.types.get(owner) else {
            return HashMap::new();
        };
        info.generics
            .iter()
            .enumerate()
            .map(|(index, generic)| {
                (
                    generic.name.lexeme().to_owned(),
                    args.get(index).cloned().unwrap_or(Ty::Unknown),
                )
            })
            .collect()
    }

    fn sig_shape(
        &mut self,
        sig: &FuncSigInfo,
        type_map: &HashMap<String, Ty>,
    ) -> (Vec<Ty>, Ty, Purity, usize) {
        let mut map = type_map.clone();
        for (index, generic) in sig.generics.iter().enumerate() {
            map.insert(
                generic.name.lexeme().to_owned(),
                Ty::Generic(format!("$M{}", index)),
            );
        }
        let mut stack = vec![];
        let params = sig
            .params
            .iter()
            .filter(|param| !Self::is_self_param(param))
            .map(|param| self.ty_from_datatype(&param.datatype, &map, &mut stack))
            .collect();
        let ret = match &sig.return_type {
            Some(datatype) => self.ty_from_datatype(datatype, &map, &mut stack),
            None => sig.inferred_return.clone().unwrap_or(Ty::Void),
        };
        (params, ret, sig.purity.clone(), sig.generics.len())
    }

    fn method_generic_bounds(sig: &FuncSigInfo) -> Vec<Vec<String>> {
        sig.generics
            .iter()
            .map(|generic| {
                let mut bounds: Vec<String> = generic.bounds.iter().map(Self::path_key).collect();
                bounds.sort();
                bounds.dedup();
                bounds
            })
            .collect()
    }

    fn visibility_compatible(&self, required: &Option<Token>, provided: &Option<Token>) -> bool {
        let required_private = required
            .as_ref()
            .is_some_and(|t| t.token_type() == TokenType::Private);
        let provided_private = provided
            .as_ref()
            .is_some_and(|t| t.token_type() == TokenType::Private);
        required_private || !provided_private
    }

    fn purity_compatible(required: &Purity, provided: &Purity) -> bool {
        match required {
            Purity::Pure => provided == &Purity::Pure,
            Purity::Impure => provided != &Purity::Pure,
            Purity::Default => true,
        }
    }

    fn compare_methods(
        &mut self,
        required: &MethodDecl,
        required_map: &HashMap<String, Ty>,
        provided: &MethodDecl,
        provided_map: &HashMap<String, Ty>,
        label: &str,
    ) {
        let (required_params, required_ret, required_purity, required_method_generics) =
            self.sig_shape(&required.sig, required_map);
        let (provided_params, provided_ret, provided_purity, provided_method_generics) =
            self.sig_shape(&provided.sig, provided_map);
        let token = provided.sig.token.clone();
        let method_name = required.sig.name.clone();
        if required_method_generics != provided_method_generics {
            self.error(
                &token,
                format!(
                    "Method '{}' has {} generic parameter(s) but {} requires {}.",
                    method_name, provided_method_generics, label, required_method_generics
                ),
            );
        } else if Self::method_generic_bounds(&required.sig)
            != Self::method_generic_bounds(&provided.sig)
        {
            self.error(
                &token,
                format!(
                    "Method '{}' has incompatible generic bounds for {}.",
                    method_name, label
                ),
            );
        }
        if required_params.len() != provided_params.len() {
            self.error(
                &token,
                format!(
                    "Method '{}' has {} parameter(s) but {} requires {}.",
                    method_name,
                    provided_params.len(),
                    label,
                    required_params.len()
                ),
            );
        } else {
            for (index, (required_ty, provided_ty)) in required_params
                .iter()
                .zip(provided_params.iter())
                .enumerate()
            {
                if !self.types_compatible(required_ty, provided_ty) {
                    self.error(
                        &token,
                        format!(
                            "Parameter {} of method '{}' has type '{}' but {} requires '{}'.",
                            index + 1,
                            method_name,
                            Self::format_ty(provided_ty),
                            label,
                            Self::format_ty(required_ty)
                        ),
                    );
                }
            }
        }
        if !self.types_compatible(&required_ret, &provided_ret) {
            self.error(
                &token,
                format!(
                    "Method '{}' returns '{}' but {} requires '{}'.",
                    method_name,
                    Self::format_ty(&provided_ret),
                    label,
                    Self::format_ty(&required_ret)
                ),
            );
        }
        if !Self::purity_compatible(&required_purity, &provided_purity) {
            self.error(
                &token,
                format!(
                    "Method '{}' has incompatible purity for {}.",
                    method_name, label
                ),
            );
        }
        if !self.visibility_compatible(&required.sig.visibility, &provided.sig.visibility) {
            self.error(
                &token,
                format!(
                    "Method '{}' is less visible than required by {}.",
                    method_name, label
                ),
            );
        }
    }

    fn collect_trait_methods(
        &mut self,
        trait_name: &str,
        trait_args: &[Ty],
        result: &mut Vec<(String, MethodDecl, Vec<Ty>)>,
        visited: &mut HashSet<String>,
    ) {
        if !visited.insert(trait_name.to_string()) {
            return;
        }
        let Some(info) = self.types.get(trait_name).cloned() else {
            return;
        };
        let args = Self::pad_args(&info, trait_args);
        let map = self.generic_value_map(trait_name, &args);
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        for supertype in info.supertypes.clone() {
            let mut stack = vec![];
            if let Ty::Named(parent, parent_args) =
                self.ty_from_datatype(&supertype, &map, &mut stack)
                && self.types.get(&parent).map(|i| i.kind) == Some(TypeKind::Trait)
            {
                self.collect_trait_methods(&parent, &parent_args, result, visited);
            }
        }
        self.suppress_bounds = saved_suppress;
        for method in info.methods.clone() {
            if let Some(existing) = result
                .iter_mut()
                .find(|(_, existing, _)| existing.sig.name == method.sig.name)
            {
                *existing = (trait_name.to_string(), method, args.clone());
            } else {
                result.push((trait_name.to_string(), method, args.clone()));
            }
        }
    }

    fn find_class_chain_method(
        &mut self,
        class_name: &str,
        class_args: &[Ty],
        method_name: &str,
        visited: &mut HashSet<String>,
    ) -> Option<(String, MethodDecl, Vec<Ty>)> {
        if !visited.insert(class_name.to_string()) {
            return None;
        }
        let info = self.types.get(class_name).cloned()?;
        let args = Self::pad_args(&info, class_args);
        if let Some(method) = info
            .methods
            .iter()
            .find(|method| method.sig.name == method_name && method.body.is_some())
        {
            return Some((class_name.to_string(), method.clone(), args));
        }
        for supertype in info.supertypes.clone() {
            if let Some((parent, parent_args)) =
                self.convert_supertype(class_name, &args, &supertype)
                && self.types.get(&parent).map(|i| i.kind) == Some(TypeKind::Class)
            {
                let mut nested = visited.clone();
                if let Some(found) =
                    self.find_class_chain_method(&parent, &parent_args, method_name, &mut nested)
                {
                    return Some(found);
                }
            }
        }
        None
    }

    fn validate_trait_implementations(&mut self, class_name: &str) {
        let Some(info) = self.types.get(class_name).cloned() else {
            return;
        };
        if info.kind != TypeKind::Class {
            return;
        }
        let class_map = Self::generic_placeholder_types(&info.generics);
        let class_args: Vec<Ty> = info
            .generics
            .iter()
            .map(|generic| {
                class_map
                    .get(generic.name.lexeme())
                    .cloned()
                    .unwrap_or(Ty::Unknown)
            })
            .collect::<Vec<_>>();
        let mut trait_supertypes = vec![];
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        for supertype in &info.supertypes {
            let mut stack = vec![];
            if let Ty::Named(name, args) = self.ty_from_datatype(supertype, &class_map, &mut stack)
                && self.types.get(&name).map(|i| i.kind) == Some(TypeKind::Trait)
            {
                trait_supertypes.push((name, args));
            }
        }
        self.suppress_bounds = saved_suppress;
        let mut required = vec![];
        let mut visited = HashSet::new();
        for (trait_name, trait_args) in trait_supertypes {
            self.collect_trait_methods(&trait_name, &trait_args, &mut required, &mut visited);
        }
        for (trait_name, trait_method, trait_args) in required {
            let mut method_visited = HashSet::new();
            let implementation = self.find_class_chain_method(
                class_name,
                &class_args,
                &trait_method.sig.name,
                &mut method_visited,
            );
            match implementation {
                Some((impl_owner, impl_method, impl_args)) => {
                    let required_map = self.generic_value_map(&trait_name, &trait_args);
                    let provided_map = self.generic_value_map(&impl_owner, &impl_args);
                    let label = format!("trait '{}'", trait_name);
                    self.compare_methods(
                        &trait_method,
                        &required_map,
                        &impl_method,
                        &provided_map,
                        &label,
                    );
                }
                None => {
                    if trait_method.body.is_none() {
                        let token = info.token.clone();
                        self.error(
                            &token,
                            format!(
                                "Class '{}' does not implement method '{}' required by trait '{}'.",
                                class_name, trait_method.sig.name, trait_name
                            ),
                        );
                    }
                }
            }
        }
    }

    fn validate_trait_overrides(&mut self, trait_name: &str) {
        let Some(info) = self.types.get(trait_name).cloned() else {
            return;
        };
        if info.kind != TypeKind::Trait {
            return;
        }
        let own_map = Self::generic_placeholder_types(&info.generics);
        let saved_suppress = self.suppress_bounds;
        self.suppress_bounds = true;
        for supertype in info.supertypes.clone() {
            let mut stack = vec![];
            let Ty::Named(parent_name, parent_args) =
                self.ty_from_datatype(&supertype, &own_map, &mut stack)
            else {
                continue;
            };
            if self.types.get(&parent_name).map(|i| i.kind) != Some(TypeKind::Trait) {
                continue;
            }
            let mut parent_methods = vec![];
            let mut visited = HashSet::new();
            self.collect_trait_methods(
                &parent_name,
                &parent_args,
                &mut parent_methods,
                &mut visited,
            );
            for (declaring_parent, parent_method, declaring_args) in parent_methods {
                if let Some(own_method) = info
                    .methods
                    .iter()
                    .find(|method| method.sig.name == parent_method.sig.name)
                    .cloned()
                {
                    let required_map = self.generic_value_map(&declaring_parent, &declaring_args);
                    let label = format!("trait '{}'", declaring_parent);
                    self.compare_methods(
                        &parent_method,
                        &required_map,
                        &own_method,
                        &own_map,
                        &label,
                    );
                }
            }
        }
        self.suppress_bounds = saved_suppress;
    }

    fn enum_name_for_key(&mut self, key: &str) -> Option<String> {
        if self.types.get(key).map(|info| info.kind) == Some(TypeKind::Enum) {
            return Some(key.to_string());
        }
        if let Some(alias) = self.aliases.get(key).cloned() {
            let map = Self::generic_placeholder_map(&alias.generics);
            let mut stack = vec![];
            let saved_suppress = self.suppress_bounds;
            self.suppress_bounds = true;
            let ty = self.ty_from_datatype(&alias.datatype, &map, &mut stack);
            self.suppress_bounds = saved_suppress;
            if let Ty::Named(name, _) = ty
                && self.types.get(&name).map(|info| info.kind) == Some(TypeKind::Enum)
            {
                return Some(name);
            }
        }
        None
    }

    fn cover_pattern(
        &mut self,
        pattern: &Pattern,
        subject_enum: &str,
        covered: &mut HashSet<String>,
        exhaustive: &mut bool,
    ) {
        match pattern {
            Pattern::Wildcard => *exhaustive = true,
            Pattern::Capture(capture) => {
                if capture.path.segments.len() <= 1 {
                    *exhaustive = true;
                } else {
                    let prefix = Path {
                        segments: capture.path.segments[..capture.path.segments.len() - 1].to_vec(),
                    };
                    let prefix_key = Self::path_key(&prefix);
                    if self.enum_name_for_key(&prefix_key).as_deref() == Some(subject_enum)
                        && let Some(variant) = capture.path.segments.last()
                    {
                        covered.insert(variant.lexeme().to_owned());
                    }
                }
            }
            Pattern::TupleVariant(variant) => {
                let variant_name = variant
                    .name
                    .segments
                    .last()
                    .map(|token| token.lexeme().to_owned())
                    .unwrap_or_default();
                if variant.name.segments.len() >= 2 {
                    let prefix = Path {
                        segments: variant.name.segments[..variant.name.segments.len() - 1].to_vec(),
                    };
                    let prefix_key = Self::path_key(&prefix);
                    if self.enum_name_for_key(&prefix_key).as_deref() == Some(subject_enum) {
                        covered.insert(variant_name);
                    }
                } else if self
                    .types
                    .get(subject_enum)
                    .map(|info| {
                        info.variants
                            .iter()
                            .any(|v| v.name.lexeme() == variant_name)
                    })
                    .unwrap_or(false)
                {
                    covered.insert(variant_name);
                }
            }
            _ => (),
        }
    }

    fn check_pattern_type_compatible(&mut self, pattern_ty: &Ty, subject_ty: &Ty, token: &Token) {
        if matches!(subject_ty, Ty::Unknown) || matches!(pattern_ty, Ty::Unknown) {
            return;
        }
        if !self.types_compatible(pattern_ty, subject_ty) {
            self.error(
                token,
                format!(
                    "Pattern type '{}' does not match case subject type '{}'.",
                    Self::format_ty(pattern_ty),
                    Self::format_ty(subject_ty)
                ),
            );
        }
    }

    fn pattern_type_path(&mut self, path: &Path) -> Ty {
        let key = Self::path_key(path);
        if let Some(alias) = self.aliases.get(&key).cloned() {
            if !alias.generics.is_empty() {
                let token = path
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| Token::new(TokenType::Eof, "".to_string(), None, 0));
                self.error(
                    &token,
                    format!("Pattern type alias '{}' requires generic arguments.", key),
                );
                return Ty::Unknown;
            }
            let map = HashMap::new();
            let mut stack = vec![key];
            let saved_suppress = self.suppress_bounds;
            self.suppress_bounds = true;
            let ty = self.ty_from_datatype(&alias.datatype, &map, &mut stack);
            self.suppress_bounds = saved_suppress;
            return ty;
        }
        if let Some(info) = self.types.get(&key).cloned() {
            return Ty::Named(key, vec![Ty::Unknown; info.generics.len()]);
        }
        let token = path
            .segments
            .last()
            .cloned()
            .unwrap_or_else(|| Token::new(TokenType::Eof, "".to_string(), None, 0));
        self.error(&token, format!("Undefined type '{}' in pattern.", key));
        Ty::Unknown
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

    fn check_pattern(&mut self, pattern: &Pattern, subject_ty: &Ty) {
        match pattern {
            Pattern::Wildcard => (),
            Pattern::Literal(literal) => {
                let value_ty = self.check_expr(&literal.value);
                let token =
                    Self::expression_token(&literal.value).unwrap_or_else(Self::synthetic_token);
                self.check_pattern_type_compatible(&value_ty, subject_ty, &token);
            }
            Pattern::Capture(capture) => {
                if capture.path.segments.len() == 1 {
                    let token = &capture.path.segments[0];
                    self.declare_var(token, subject_ty.clone());
                    self.define_var(token);
                } else {
                    let value_ty = self.check_value_path(&capture.path);
                    let token = capture
                        .path
                        .segments
                        .last()
                        .cloned()
                        .unwrap_or_else(|| Token::new(TokenType::Eof, "".to_string(), None, 0));
                    self.check_pattern_type_compatible(&value_ty, subject_ty, &token);
                }
            }
            Pattern::Struct(struct_pattern) => {
                let pattern_ty = self.pattern_type_path(&struct_pattern.name);
                let token = struct_pattern
                    .name
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| Token::new(TokenType::Eof, "".to_string(), None, 0));
                self.check_pattern_type_compatible(&pattern_ty, subject_ty, &token);
                let (type_name, type_args) = match &pattern_ty {
                    Ty::Named(name, args) => (name.clone(), args.clone()),
                    _ => {
                        self.error(
                            &token,
                            format!(
                                "Struct pattern requires a class or struct type, got '{}'.",
                                Self::format_ty(&pattern_ty)
                            ),
                        );
                        return;
                    }
                };
                let kind = self.types.get(&type_name).map(|info| info.kind);
                if !matches!(kind, Some(TypeKind::Class) | Some(TypeKind::Struct)) {
                    self.error(
                        &token,
                        format!(
                            "Struct pattern requires a class or struct type, got '{}'.",
                            type_name
                        ),
                    );
                    return;
                }
                for field_pattern in &struct_pattern.fields {
                    let field_name = field_pattern.name.lexeme();
                    let Some(found) =
                        self.lookup_member_in_type(&type_name, &type_args, field_name)
                    else {
                        self.error(
                            &field_pattern.name,
                            format!("Type '{}' has no field '{}'.", type_name, field_name),
                        );
                        continue;
                    };
                    if !found.is_field {
                        self.error(
                            &field_pattern.name,
                            format!(
                                "'{}' is a method, not a field, of '{}'.",
                                field_name, type_name
                            ),
                        );
                        continue;
                    }
                    self.check_member_visibility(
                        &field_pattern.name,
                        &found.declaring,
                        &found.visibility,
                    );
                    if let Some(sub_pattern) = &field_pattern.pattern {
                        self.check_pattern(sub_pattern, &found.ty);
                    } else {
                        self.declare_var(&field_pattern.name, found.ty);
                        self.define_var(&field_pattern.name);
                    }
                }
            }
            Pattern::TupleVariant(variant) => {
                let segments = &variant.name.segments;
                let (enum_name, variant_token) = if segments.len() >= 2 {
                    let prefix = Path {
                        segments: segments[..segments.len() - 1].to_vec(),
                    };
                    let key = Self::path_key(&prefix);
                    let mut resolved =
                        if self.types.get(&key).map(|info| info.kind) == Some(TypeKind::Enum) {
                            Some(key.clone())
                        } else {
                            None
                        };
                    if resolved.is_none()
                        && let Some(alias) = self.aliases.get(&key).cloned()
                    {
                        let map = Self::generic_placeholder_map(&alias.generics);
                        let mut stack = vec![];
                        if let Ty::Named(target, _) =
                            self.ty_from_datatype(&alias.datatype, &map, &mut stack)
                            && self.types.get(&target).map(|info| info.kind) == Some(TypeKind::Enum)
                        {
                            resolved = Some(target);
                        }
                    }
                    match resolved {
                        Some(enum_name) => (enum_name, segments.last().unwrap().clone()),
                        None => {
                            let token = segments.last().cloned().unwrap_or_else(|| {
                                Token::new(TokenType::Eof, "".to_string(), None, 0)
                            });
                            self.error(&token, format!("Undefined enum '{}' in pattern.", key));
                            return;
                        }
                    }
                } else {
                    let variant_name = segments
                        .last()
                        .map(|t| t.lexeme().to_owned())
                        .unwrap_or_default();
                    let subject_enum = match subject_ty {
                        Ty::Named(name, _)
                            if self.types.get(name).map(|info| info.kind)
                                == Some(TypeKind::Enum) =>
                        {
                            Some(name.clone())
                        }
                        _ => None,
                    };
                    if let Some(enum_name) = subject_enum {
                        let has_variant = self
                            .types
                            .get(&enum_name)
                            .map(|info| {
                                info.variants
                                    .iter()
                                    .any(|v| v.name.lexeme() == variant_name)
                            })
                            .unwrap_or(false);
                        if has_variant {
                            (enum_name, segments.last().unwrap().clone())
                        } else {
                            let token = segments
                                .last()
                                .cloned()
                                .unwrap_or_else(Self::synthetic_token);
                            self.error(
                                &token,
                                format!("Enum '{}' has no variant '{}'.", enum_name, variant_name),
                            );
                            return;
                        }
                    } else {
                        let mut found: Option<String> = None;
                        let mut ambiguous = false;
                        for info in self.types.values() {
                            if info.kind == TypeKind::Enum
                                && info
                                    .variants
                                    .iter()
                                    .any(|v| v.name.lexeme() == variant_name)
                            {
                                if found.is_none() {
                                    found = Some(info.name.clone());
                                } else {
                                    ambiguous = true;
                                }
                            }
                        }
                        match found {
                            Some(name) if !ambiguous => (name, segments.last().unwrap().clone()),
                            _ => {
                                let token = segments.last().cloned().unwrap_or_else(|| {
                                    Token::new(TokenType::Eof, "".to_string(), None, 0)
                                });
                                self.error(
                                    &token,
                                    format!(
                                        "Undefined or ambiguous enum variant '{}' in pattern.",
                                        variant_name
                                    ),
                                );
                                return;
                            }
                        }
                    }
                };
                let info = self.types.get(&enum_name).cloned().expect("enum info");
                let Some(declared_variant) = info
                    .variants
                    .iter()
                    .find(|v| v.name.lexeme() == variant_token.lexeme())
                    .cloned()
                else {
                    self.error(
                        &variant_token,
                        format!(
                            "Enum '{}' has no variant '{}'.",
                            enum_name,
                            variant_token.lexeme()
                        ),
                    );
                    return;
                };
                let generic_args: Vec<Ty> = match subject_ty {
                    Ty::Named(name, args) if name == &enum_name => {
                        let mut args = args.clone();
                        args.resize(info.generics.len(), Ty::Unknown);
                        args.truncate(info.generics.len());
                        args
                    }
                    _ => vec![Ty::Unknown; info.generics.len()],
                };
                let enum_ty = Ty::Named(enum_name.clone(), generic_args.clone());
                self.check_pattern_type_compatible(&enum_ty, subject_ty, &variant_token);
                if declared_variant.fields.len() != variant.elements.len() {
                    self.error(
                        &variant_token,
                        format!(
                            "Variant '{}.{}' expects {} field(s) but pattern has {}.",
                            enum_name,
                            variant_token.lexeme(),
                            declared_variant.fields.len(),
                            variant.elements.len()
                        ),
                    );
                }
                let map: HashMap<String, Ty> = info
                    .generics
                    .iter()
                    .enumerate()
                    .map(|(index, generic)| {
                        (
                            generic.name.lexeme().to_owned(),
                            generic_args.get(index).cloned().unwrap_or(Ty::Unknown),
                        )
                    })
                    .collect();
                let saved_suppress = self.suppress_bounds;
                self.suppress_bounds = true;
                let mut stack = vec![];
                let field_tys: Vec<Ty> = declared_variant
                    .fields
                    .iter()
                    .map(|field| self.ty_from_datatype(field, &map, &mut stack))
                    .collect();
                self.suppress_bounds = saved_suppress;
                for (sub_pattern, field_ty) in variant.elements.iter().zip(field_tys.iter()) {
                    self.check_pattern(sub_pattern, field_ty);
                }
            }
            Pattern::Tuple(tuple) => {
                let pattern_token = tuple
                    .elements
                    .iter()
                    .find_map(Self::pattern_token)
                    .unwrap_or_else(Self::synthetic_token);
                let elements = match subject_ty {
                    Ty::Tuple(elements) => elements.clone(),
                    Ty::Unknown => vec![Ty::Unknown; tuple.elements.len()],
                    _ => {
                        self.error(
                            &pattern_token,
                            format!(
                                "Tuple pattern cannot match value of type '{}'.",
                                Self::format_ty(subject_ty)
                            ),
                        );
                        return;
                    }
                };
                if elements.len() != tuple.elements.len() {
                    self.error(
                        &pattern_token,
                        format!(
                            "Tuple pattern has {} element(s) but subject has {}.",
                            tuple.elements.len(),
                            elements.len()
                        ),
                    );
                }
                for (index, sub_pattern) in tuple.elements.iter().enumerate() {
                    let element_ty = elements.get(index).cloned().unwrap_or(Ty::Unknown);
                    self.check_pattern(sub_pattern, &element_ty);
                }
            }
        }
    }
}

impl<'a> expression::Visitor<Ty> for Resolver<'a> {
    fn visit_comma_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::CommaExpr,
    ) -> Ty {
        let mut last = Ty::Void;
        for expr in expression.expressions.iter() {
            last = self.check_expr(expr);
        }
        last
    }

    fn visit_cast_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::CastExpr,
    ) -> Ty {
        let source_ty = self.check_expr(&expression.expression);
        let target_ty = self.convert_current_dt(&expression.datatype);
        if !self.cast_possible(&source_ty, &target_ty) {
            self.error(
                &expression.as_operator,
                format!(
                    "Cannot cast value of type '{}' to '{}'.",
                    Self::format_ty(&source_ty),
                    Self::format_ty(&target_ty)
                ),
            );
        }
        target_ty
    }

    fn visit_ternary_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &expression::TernaryExpr,
    ) -> Ty {
        let predicate = self.check_expr(&expression.predicate);
        self.require_bool(
            &predicate,
            &expression.conditional_operator,
            "Ternary condition",
        );
        let true_ty = self.check_expr(&expression.true_expr);
        let false_ty = self.check_expr(&expression.false_expr);
        let token = Self::expression_token(original).unwrap_or_else(Self::synthetic_token);
        self.unify_branch_types(true_ty, false_ty, &token, "Ternary")
    }

    fn visit_logical_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::LogicalExpr,
    ) -> Ty {
        let left = self.check_expr(&expression.left);
        let right = self.check_expr(&expression.right);
        self.require_bool(&left, &expression.operator, "Logical operand");
        self.require_bool(&right, &expression.operator, "Logical operand");
        Ty::Bool
    }

    fn visit_binary_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::BinaryExpr,
    ) -> Ty {
        let left = self.check_expr(&expression.left);
        let right = self.check_expr(&expression.right);
        self.arrow_binary_type(&expression.operator, left, right)
    }

    fn visit_unary_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::UnaryExpr,
    ) -> Ty {
        let right = self.check_expr(&expression.right);
        match expression.operator.token_type() {
            TokenType::Minus => {
                if matches!(right, Ty::Unknown) {
                    Ty::Unknown
                } else if Self::is_numeric(&right) {
                    if Self::is_float(&right) {
                        Ty::Float64
                    } else if matches!(right, Ty::Int64) {
                        Ty::Int64
                    } else {
                        Ty::Int
                    }
                } else {
                    self.error(
                        &expression.operator,
                        format!(
                            "Unary '-' requires a numeric operand, got '{}'.",
                            Self::format_ty(&right)
                        ),
                    );
                    Ty::Unknown
                }
            }
            TokenType::Not | TokenType::Bang => {
                self.require_bool(&right, &expression.operator, "Unary operand");
                Ty::Bool
            }
            _ => {
                self.error(&expression.operator, "Unsupported unary operator.");
                Ty::Unknown
            }
        }
    }

    fn visit_call_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::CallExpr,
    ) -> Ty {
        let callee_ty = self.check_expr(&expression.callee);
        let callee_name = Self::expression_token(&expression.callee)
            .map(|token| token.lexeme().to_owned())
            .unwrap_or_else(|| "function".to_string());
        match callee_ty {
            Ty::Func(func) => self.check_func_call(
                &func,
                &expression.arguments,
                &expression.paren,
                &callee_name,
            ),
            Ty::EnumCtor(enum_name, variant, field_tys, generic_infos) => self
                .check_enum_ctor_call(
                    &enum_name,
                    &variant,
                    &field_tys,
                    &generic_infos,
                    &expression.arguments,
                    &expression.paren,
                ),
            Ty::Type(type_name, args) => {
                self.check_type_call(&type_name, &args, &expression.arguments, &expression.paren)
            }
            Ty::Unknown => {
                for argument in &expression.arguments {
                    self.check_expr(argument);
                }
                Ty::Unknown
            }
            other => {
                for argument in &expression.arguments {
                    self.check_expr(argument);
                }
                self.error(
                    &expression.paren,
                    format!(
                        "Can only call functions and classes, got '{}'.",
                        Self::format_ty(&other)
                    ),
                );
                Ty::Unknown
            }
        }
    }

    fn visit_get_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::GetExpr,
    ) -> Ty {
        let object_ty = self.check_expr(&expression.object);
        self.member_access(&object_ty, &expression.name).ty
    }

    fn visit_index_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::IndexExpr,
    ) -> Ty {
        let object_ty = self.check_expr(&expression.object);
        let index_ty = self.check_expr(&expression.index);
        if !matches!(index_ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
            self.error(
                &expression.bracket,
                format!("Index must be Int, got '{}'.", Self::format_ty(&index_ty)),
            );
        }
        match object_ty {
            Ty::Array(inner) => *inner,
            Ty::Tuple(elements) => match Self::int_literal(&expression.index) {
                Some(index) if index >= 0 && (index as usize) < elements.len() => {
                    elements[index as usize].clone()
                }
                _ => Ty::Unknown,
            },
            Ty::Str => Ty::Char,
            Ty::Unknown => Ty::Unknown,
            other => {
                self.error(
                    &expression.bracket,
                    format!("Cannot index value of type '{}'.", Self::format_ty(&other)),
                );
                Ty::Unknown
            }
        }
    }

    fn visit_slice_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::SliceExpr,
    ) -> Ty {
        let object_ty = self.check_expr(&expression.object);
        if let Some(start) = &expression.start {
            let ty = self.check_expr(start);
            if !matches!(ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
                self.error(
                    &expression.bracket,
                    format!("Slice start must be Int, got '{}'.", Self::format_ty(&ty)),
                );
            }
        }
        if let Some(end) = &expression.end {
            let ty = self.check_expr(end);
            if !matches!(ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
                self.error(
                    &expression.bracket,
                    format!("Slice end must be Int, got '{}'.", Self::format_ty(&ty)),
                );
            }
        }
        match object_ty {
            Ty::Array(_) | Ty::Tuple(_) | Ty::Str | Ty::Unknown => object_ty,
            other => {
                self.error(
                    &expression.bracket,
                    format!("Cannot slice value of type '{}'.", Self::format_ty(&other)),
                );
                Ty::Unknown
            }
        }
    }

    fn visit_grouping_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::GroupingExpr,
    ) -> Ty {
        self.check_expr(&expression.expression)
    }

    fn visit_literal_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::LiteralExpr,
    ) -> Ty {
        match &expression.value {
            Some(Object::String(_)) => Ty::Str,
            Some(Object::Char(_)) => Ty::Char,
            Some(Object::Integer(_)) => Ty::Int,
            Some(Object::Float(_)) => Ty::Float64,
            Some(Object::Boolean(_)) => Ty::Bool,
            Some(Object::Void) => Ty::Void,
            _ => Ty::Unknown,
        }
    }

    fn visit_array_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &expression::ArrayExpr,
    ) -> Ty {
        let mut element_ty: Option<Ty> = None;
        for element in expression.elements.clone() {
            let ty = self.check_expr(&element);
            if matches!(ty, Ty::Unknown) {
                continue;
            }
            match element_ty.clone() {
                None => element_ty = Some(ty),
                Some(existing) => {
                    if self.assignable(&existing, &ty) && !self.assignable(&ty, &existing) {
                        element_ty = Some(existing);
                    } else if self.assignable(&ty, &existing) {
                        element_ty = Some(ty);
                    } else if !self.types_compatible(&existing, &ty) {
                        let token = Self::expression_token(&element)
                            .or_else(|| Self::expression_token(original))
                            .unwrap_or_else(Self::synthetic_token);
                        self.error(
                            &token,
                            format!(
                                "Array elements must have compatible types, got '{}' and '{}'.",
                                Self::format_ty(&existing),
                                Self::format_ty(&ty)
                            ),
                        );
                    }
                }
            }
        }
        Ty::Array(Box::new(element_ty.unwrap_or(Ty::Unknown)))
    }

    fn visit_tuple_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::TupleExpr,
    ) -> Ty {
        Ty::Tuple(
            expression
                .elements
                .iter()
                .map(|element| self.check_expr(element))
                .collect(),
        )
    }

    fn visit_interpolated_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::InterpolatedExpr,
    ) -> Ty {
        for part in &expression.parts {
            if let InterpolationPart::Expression(expr) = part {
                self.check_expr(expr);
            }
        }
        Ty::Str
    }

    fn visit_structinit_expression(
        &mut self,
        _original: &Rc<Expression>,
        expression: &expression::StructInitExpr,
    ) -> Ty {
        let key = Self::path_key(&expression.name);
        let name_token = expression
            .name
            .segments
            .last()
            .cloned()
            .unwrap_or_else(Self::synthetic_token);
        let mut resolved_name = key.clone();
        let mut template_args: Option<Vec<Ty>> = None;
        let mut inference_generics: Vec<GenericParam> = vec![];
        if !self.types.contains_key(&key)
            && let Some(alias) = self.aliases.get(&key).cloned()
        {
            inference_generics = alias.generics.clone();
            let map = Self::generic_placeholder_map(&alias.generics);
            let mut stack = vec![key.clone()];
            let saved_suppress = self.suppress_bounds;
            self.suppress_bounds = true;
            let expanded = self.ty_from_datatype(&alias.datatype, &map, &mut stack);
            self.suppress_bounds = saved_suppress;
            match expanded {
                Ty::Named(name, args) => {
                    resolved_name = name;
                    template_args = Some(args);
                }
                _ => {
                    for field in &expression.fields {
                        if let Some(value) = &field.value {
                            self.check_expr(value);
                        }
                    }
                    self.error(
                        &name_token,
                        format!("Alias '{}' does not name a class or struct.", key),
                    );
                    return Ty::Unknown;
                }
            }
        }
        let Some(info) = self.types.get(&resolved_name).cloned() else {
            for field in &expression.fields {
                if let Some(value) = &field.value {
                    self.check_expr(value);
                } else if self
                    .lookup_name_type_no_resolve(field.name.lexeme())
                    .is_none()
                {
                    self.error(
                        &field.name,
                        format!("Undefined variable '{}'.", field.name.lexeme()),
                    );
                }
            }
            self.error(
                &name_token,
                format!("Undefined type '{}' in struct initializer.", key),
            );
            return Ty::Unknown;
        };
        if !matches!(info.kind, TypeKind::Class | TypeKind::Struct) {
            for field in &expression.fields {
                if let Some(value) = &field.value {
                    self.check_expr(value);
                }
            }
            self.error(
                &name_token,
                format!(
                    "Type '{}' cannot be initialized with struct syntax.",
                    resolved_name
                ),
            );
            return Ty::Unknown;
        }
        let placeholder_args: Vec<Ty> = match &template_args {
            Some(args) => Self::pad_args(&info, args),
            None => info
                .generics
                .iter()
                .map(|g| Ty::Generic(g.name.lexeme().to_owned()))
                .collect(),
        };
        let mut allowed: HashSet<String> = if template_args.is_some() {
            inference_generics
                .iter()
                .map(|g| g.name.lexeme().to_owned())
                .collect()
        } else {
            info.generics
                .iter()
                .map(|g| g.name.lexeme().to_owned())
                .collect()
        };
        for generic in &info.generics {
            allowed.insert(generic.name.lexeme().to_owned());
        }
        let mut generic_map = HashMap::new();
        let mut checks: Vec<(Ty, Ty, Token, String)> = vec![];
        let mut provided_fields = HashSet::new();
        for field in &expression.fields {
            if !provided_fields.insert(field.name.lexeme().to_owned()) {
                self.error(
                    &field.name,
                    format!(
                        "Field '{}' is specified more than once in initializer for '{}'.",
                        field.name.lexeme(),
                        resolved_name
                    ),
                );
            }
            let value_ty = if let Some(value) = &field.value {
                self.check_expr(value)
            } else {
                match self.lookup_name_type_no_resolve(field.name.lexeme()) {
                    Some(ty) => ty,
                    None => {
                        self.error(
                            &field.name,
                            format!("Undefined variable '{}'.", field.name.lexeme()),
                        );
                        Ty::Unknown
                    }
                }
            };
            let mut visited = HashSet::new();
            if let Some((declaring, field_decl, field_args)) = self.find_field_decl(
                &resolved_name,
                &placeholder_args,
                field.name.lexeme(),
                &mut visited,
            ) {
                self.check_member_visibility(&field.name, &declaring, &field_decl.visibility);
                let field_ty = self.field_decl_ty(&declaring, &field_decl, &field_args);
                Self::infer_from(&field_ty, &value_ty, &allowed, &mut generic_map);
                checks.push((
                    field_ty,
                    value_ty,
                    field.name.clone(),
                    field.name.lexeme().to_owned(),
                ));
            } else {
                self.error(
                    &field.name,
                    format!(
                        "Type '{}' has no field '{}'.",
                        resolved_name,
                        field.name.lexeme()
                    ),
                );
            }
        }
        let mut missing_fields = vec![];
        let mut missing_visited = HashSet::new();
        self.collect_missing_fields(
            &resolved_name,
            &placeholder_args,
            &provided_fields,
            &mut missing_fields,
            &mut missing_visited,
        );
        for field_name in missing_fields {
            self.error(
                &name_token,
                format!(
                    "Missing field '{}' in initializer for '{}'.",
                    field_name, resolved_name
                ),
            );
        }
        if let Some(hint) = self.inference_hint.clone() {
            let template = Ty::Named(resolved_name.clone(), placeholder_args.clone());
            let before = generic_map.clone();
            Self::infer_from(&template, &hint, &allowed, &mut generic_map);
            if generic_map != before {
                self.inference_hint = None;
            }
        }
        if template_args.is_some() {
            let mut alias_map = HashMap::new();
            for generic in &inference_generics {
                let name = generic.name.lexeme().to_owned();
                let actual = generic_map.get(&name).cloned().unwrap_or(Ty::Unknown);
                alias_map.insert(name, actual);
            }
            let alias_infos = Self::generic_infos(&inference_generics);
            self.bind_generic_bounds(&alias_infos, &mut alias_map, &name_token);
        } else {
            let generic_infos = Self::generic_infos(&info.generics);
            self.bind_generic_bounds(&generic_infos, &mut generic_map, &name_token);
        }
        for (expected_pattern, actual, token, field_name) in checks {
            let expected = Self::subst_ty(&expected_pattern, &generic_map);
            if !self.assignable(&expected, &actual) {
                self.error(
                    &token,
                    format!(
                        "Field '{}' expects type '{}' but got '{}'.",
                        field_name,
                        Self::format_ty(&expected),
                        Self::format_ty(&actual)
                    ),
                );
            }
        }
        let final_args = match &template_args {
            Some(args) => args
                .iter()
                .map(|arg| Self::subst_ty(arg, &generic_map))
                .collect::<Vec<_>>(),
            None => info
                .generics
                .iter()
                .map(|g| {
                    generic_map
                        .get(g.name.lexeme())
                        .cloned()
                        .unwrap_or(Ty::Unknown)
                })
                .collect(),
        };
        let mut final_args = final_args;
        final_args.resize(info.generics.len(), Ty::Unknown);
        final_args.truncate(info.generics.len());
        Ty::Named(resolved_name, final_args)
    }

    fn visit_lambda_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &expression::LambdaExpr,
    ) -> Ty {
        let param_tys: Vec<Ty> = expression
            .params
            .iter()
            .map(|param| self.convert_current_dt(&param.datatype))
            .collect();
        let token = Self::expression_token(original)
            .or_else(|| {
                expression
                    .return_type
                    .as_ref()
                    .map(|dt| dt.get_token().clone())
            })
            .unwrap_or_else(Self::synthetic_token);
        let inherited_pure = self.current_pure;
        let purity = if inherited_pure {
            Purity::Pure
        } else {
            Purity::Default
        };
        let flexible = expression.return_type.is_none();
        let ret = self.check_callable_body(CallableBodyContext {
            params: &expression.params,
            generics: &[],
            return_type: expression.return_type.as_ref(),
            body: &expression.body,
            function_type: FunctionType::Function,
            purity: purity.clone(),
            flexible,
            token: &token,
        });
        Ty::Func(FuncTy {
            generics: vec![],
            params: param_tys,
            ret: Box::new(ret),
            purity,
        })
    }

    fn visit_variable_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &expression::VariableExpr,
    ) -> Ty {
        let found = self
            .scopes
            .iter()
            .rev()
            .enumerate()
            .find_map(|(distance, scope)| {
                scope
                    .get(expression.name.lexeme())
                    .map(|info| (distance, info.clone()))
            });
        if let Some((distance, info)) = found {
            self.interpreter.resolve(original, distance);
            if !info.initialized {
                self.error(
                    &expression.name,
                    "Cannot read local variable in its own initializer.",
                );
            }
            return info.ty;
        }
        if let Some(ty) = self.global_value_type(expression.name.lexeme()) {
            return ty;
        }
        self.error(
            &expression.name,
            format!("Undefined variable '{}'.", expression.name.lexeme()),
        );
        Ty::Unknown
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
                    self.interpreter.resolve(target, distance);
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

impl<'a> statement::Visitor<Ty> for Resolver<'a> {
    fn visit_program_statement(&mut self, _identifier: &Token) -> Ty {
        Ty::Void
    }

    fn visit_library_statement(&mut self, _identifier: &Token) -> Ty {
        Ty::Void
    }

    fn visit_block_statement(&mut self, statement: &statement::Block) -> Ty {
        self.begin_scope();
        let mut last_ty = Ty::Void;
        for child in &statement.statements {
            last_ty = self.resolve_statement(child);
        }
        let result = match &statement.trailing_expr {
            Some(expr) => self.check_expr(expr),
            None => last_ty,
        };
        self.end_scope();
        result
    }

    fn visit_expr_statement(&mut self, statement: &statement::ExprStatement) -> Ty {
        self.check_expr(&statement.expression);
        Ty::Void
    }

    fn visit_let_statement(&mut self, statement: &statement::Let) -> Ty {
        let declared = statement
            .datatype
            .as_ref()
            .map(|datatype| self.convert_current_dt(datatype));
        self.declare_var(&statement.name, declared.clone().unwrap_or(Ty::Unknown));
        let init_ty = statement.initializer.as_ref().map(|init| {
            let saved_hint = self.inference_hint.clone();
            if let Some(declared) = &declared {
                self.inference_hint = Some(declared.clone());
            }
            let ty = self.check_expr(init);
            self.inference_hint = saved_hint;
            ty
        });
        let final_ty = match (&declared, &init_ty) {
            (Some(declared), Some(init_ty)) => {
                if !self.assignable(declared, init_ty) {
                    let token = statement
                        .initializer
                        .as_ref()
                        .and_then(Self::expression_token)
                        .unwrap_or_else(|| statement.name.clone());
                    self.error(
                        &token,
                        format!(
                            "Cannot initialize variable '{}' of type '{}' with value of type '{}'.",
                            statement.name.lexeme(),
                            Self::format_ty(declared),
                            Self::format_ty(init_ty)
                        ),
                    );
                }
                declared.clone()
            }
            (Some(declared), None) => declared.clone(),
            (None, Some(init_ty)) => init_ty.clone(),
            (None, None) => Ty::Unknown,
        };
        if let Some(scope) = self.scopes.last_mut()
            && let Some(info) = scope.get_mut(statement.name.lexeme())
        {
            info.ty = final_ty;
            info.initialized = true;
        }
        Ty::Void
    }

    fn visit_assign_statement(&mut self, statement: &statement::Assign) -> Ty {
        let target_ty = self.check_lvalue(&statement.target);
        let saved_hint = self.inference_hint.clone();
        self.inference_hint = Some(target_ty.clone());
        let value_ty = self.check_expr(&statement.value);
        self.inference_hint = saved_hint;
        if self.current_pure {
            self.error(&statement.operator, "Pure function cannot modify state.");
        }
        let operator_ty = statement.operator.token_type();
        let result_ty = if operator_ty == TokenType::Equal {
            value_ty.clone()
        } else {
            let binary_type = match operator_ty {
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
            };
            match binary_type {
                Some(kind) => {
                    let synthetic = Token::new(
                        kind,
                        statement.operator.lexeme().to_owned(),
                        statement.operator.literal().clone(),
                        statement.operator.line(),
                    );
                    self.arrow_binary_type(&synthetic, target_ty.clone(), value_ty)
                }
                None => {
                    self.error(&statement.operator, "Unsupported assignment operator.");
                    Ty::Unknown
                }
            }
        };
        if !self.assignable(&target_ty, &result_ty) {
            self.error(
                &statement.operator,
                format!(
                    "Cannot assign value of type '{}' to target of type '{}'.",
                    Self::format_ty(&result_ty),
                    Self::format_ty(&target_ty)
                ),
            );
        }
        Ty::Void
    }

    fn visit_proclaim_statement(&mut self, statement: &statement::Proclaim) -> Ty {
        if self.current_pure {
            let token = Self::expression_token(&statement.expression)
                .or_else(|| self.current_callable_token.clone())
                .unwrap_or_else(Self::synthetic_token);
            self.error(&token, "Pure function cannot use Proclaim.");
        }
        self.check_expr(&statement.expression);
        Ty::Void
    }

    fn visit_raise_statement(&mut self, statement: &statement::Raise) -> Ty {
        self.check_expr(&statement.expression);
        Ty::Void
    }

    fn visit_if_statement(&mut self, statement: &statement::If) -> Ty {
        let condition_ty = self.check_expr(&statement.condition);
        let token =
            Self::expression_token(&statement.condition).unwrap_or_else(Self::synthetic_token);
        self.require_bool(&condition_ty, &token, "If condition");
        let then_ty = self.resolve_statement(&statement.then_branch);
        if let Some(else_branch) = &statement.else_branch {
            let else_ty = self.resolve_statement(else_branch);
            self.unify_branch_types(then_ty, else_ty, &token, "If")
        } else if matches!(then_ty, Ty::Void) {
            Ty::Void
        } else {
            Ty::Unknown
        }
    }

    fn visit_case_statement(&mut self, statement: &statement::Case) -> Ty {
        let subject_ty = self.check_expr(&statement.subject);
        let token =
            Self::expression_token(&statement.subject).unwrap_or_else(Self::synthetic_token);
        let mut result: Option<Ty> = None;
        for arm in &statement.arms {
            self.begin_scope();
            self.check_pattern(&arm.pattern, &subject_ty);
            let arm_ty = self.resolve_statement(&arm.body);
            self.end_scope();
            result = Some(match result {
                None => arm_ty,
                Some(existing) => self.unify_branch_types(existing, arm_ty, &token, "Case"),
            });
        }
        if let Some(otherwise) = &statement.otherwise_branch {
            let otherwise_ty = self.resolve_statement(otherwise);
            result = Some(match result {
                None => otherwise_ty,
                Some(existing) => self.unify_branch_types(existing, otherwise_ty, &token, "Case"),
            });
        } else if let Ty::Named(subject_name, _) = &subject_ty
            && self.types.get(subject_name).map(|info| info.kind) == Some(TypeKind::Enum)
        {
            let mut covered = HashSet::new();
            let mut exhaustive = false;
            for arm in &statement.arms {
                self.cover_pattern(&arm.pattern, subject_name, &mut covered, &mut exhaustive);
            }
            if !exhaustive {
                let missing: Vec<String> = self
                    .types
                    .get(subject_name)
                    .unwrap()
                    .variants
                    .iter()
                    .filter(|variant| !covered.contains(variant.name.lexeme()))
                    .map(|variant| variant.name.lexeme().to_owned())
                    .collect();
                if !missing.is_empty() {
                    self.error(
                        &token,
                        format!(
                            "Case on enum '{}' is not exhaustive; missing variant(s) {}.",
                            subject_name,
                            missing.join(", ")
                        ),
                    );
                }
            }
        }
        result.unwrap_or(Ty::Void)
    }

    fn visit_for_statement(&mut self, statement: &statement::For) -> Ty {
        let iterable_ty = self.check_expr(&statement.iterable);
        let element_ty = if let Some(range_end) = &statement.range_end {
            let end_ty = self.check_expr(range_end);
            if !matches!(iterable_ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
                self.error(
                    &statement.name,
                    format!(
                        "Range start must be Int, got '{}'.",
                        Self::format_ty(&iterable_ty)
                    ),
                );
            }
            if !matches!(end_ty, Ty::Int | Ty::Int64 | Ty::Unknown) {
                self.error(
                    &statement.name,
                    format!("Range end must be Int, got '{}'.", Self::format_ty(&end_ty)),
                );
            }
            Ty::Int
        } else {
            match &iterable_ty {
                Ty::Array(inner) => (**inner).clone(),
                Ty::Tuple(elements) => {
                    let mut iter = elements.iter();
                    match iter.next() {
                        Some(first) => {
                            let mut unified = first.clone();
                            for element in iter {
                                if !self.types_compatible(&unified, element) {
                                    unified = Ty::Unknown;
                                    break;
                                }
                            }
                            unified
                        }
                        None => Ty::Unknown,
                    }
                }
                Ty::Str => Ty::Char,
                Ty::Unknown => Ty::Unknown,
                other => {
                    self.error(
                        &statement.name,
                        format!(
                            "Cannot iterate over value of type '{}'.",
                            Self::format_ty(other)
                        ),
                    );
                    Ty::Unknown
                }
            }
        };
        self.begin_scope();
        self.declare_var(&statement.name, element_ty);
        self.define_var(&statement.name);
        self.loop_depth += 1;
        self.resolve_statement(&statement.body);
        self.loop_depth -= 1;
        self.end_scope();
        Ty::Void
    }

    fn visit_while_statement(&mut self, statement: &statement::While) -> Ty {
        let condition_ty = self.check_expr(&statement.condition);
        let token =
            Self::expression_token(&statement.condition).unwrap_or_else(Self::synthetic_token);
        self.require_bool(&condition_ty, &token, "While condition");
        self.loop_depth += 1;
        self.resolve_statement(&statement.body);
        self.loop_depth -= 1;
        Ty::Void
    }

    fn visit_dowhile_statement(&mut self, statement: &statement::DoWhile) -> Ty {
        self.loop_depth += 1;
        self.resolve_statement(&statement.body);
        self.loop_depth -= 1;
        let condition_ty = self.check_expr(&statement.condition);
        let token =
            Self::expression_token(&statement.condition).unwrap_or_else(Self::synthetic_token);
        self.require_bool(&condition_ty, &token, "Do-While condition");
        Ty::Void
    }

    fn visit_try_statement(&mut self, statement: &statement::Try) -> Ty {
        let block_ty = self.resolve_statement(&statement.block);
        for clause in &statement.catches {
            let catch_ty = self.convert_current_dt(&clause.datatype);
            self.begin_scope();
            self.declare_var(&clause.name, catch_ty);
            self.define_var(&clause.name);
            self.resolve_statement(&clause.body);
            self.end_scope();
        }
        block_ty
    }

    fn visit_return_statement(&mut self, statement: &statement::Return) -> Ty {
        if self.current_function == FunctionType::None {
            self.error(&statement.keyword, "Cannot return from a top-level code.");
        }
        let value_ty = statement.value.as_ref().map(|value| {
            let saved_hint = self.inference_hint.clone();
            if let Some(context) = self.return_contexts.last() {
                self.inference_hint = Some(context.expected.clone());
            }
            let ty = self.check_expr(value);
            self.inference_hint = saved_hint;
            ty
        });
        if self.current_function == FunctionType::Initializer && statement.value.is_some() {
            self.error(
                &statement.keyword,
                "Cannot return a value from an initializer.",
            );
        }
        let context = self
            .return_contexts
            .last()
            .map(|ctx| (ctx.flexible, ctx.expected.clone()));
        if let Some((flexible, expected)) = context {
            if flexible {
                if let Some(ctx) = self.return_contexts.last_mut() {
                    ctx.inferred.push(value_ty.clone().unwrap_or(Ty::Void));
                }
            } else {
                match &value_ty {
                    Some(actual) => {
                        if !self.assignable(&expected, actual) {
                            self.error(
                                &statement.keyword,
                                format!(
                                    "Expected return type '{}' but got '{}'.",
                                    Self::format_ty(&expected),
                                    Self::format_ty(actual)
                                ),
                            );
                        }
                    }
                    None => {
                        if !matches!(expected, Ty::Void | Ty::Unknown) {
                            self.error(
                                &statement.keyword,
                                format!(
                                    "Expected return value of type '{}'.",
                                    Self::format_ty(&expected)
                                ),
                            );
                        }
                    }
                }
            }
        }
        Ty::Void
    }

    fn visit_break_statement(&mut self, keyword: &Token) -> Ty {
        if self.loop_depth == 0 {
            self.error(keyword, "Cannot use Break outside of a loop.");
        }
        Ty::Void
    }

    fn visit_continue_statement(&mut self, keyword: &Token) -> Ty {
        if self.loop_depth == 0 {
            self.error(keyword, "Cannot use Continue outside of a loop.");
        }
        Ty::Void
    }

    fn visit_invoke_statement(&mut self, statement: &statement::Invoke) -> Ty {
        let Some(alias_token) = statement
            .alias
            .clone()
            .or_else(|| statement.path.segments.last().cloned())
        else {
            return Ty::Void;
        };
        let module_ty = match self.module_exports_for(statement) {
            Some(exports) => {
                self.install_module(&exports, std::slice::from_ref(&alias_token));
                Ty::Named(alias_token.lexeme().to_owned(), vec![])
            }
            None => Ty::Unknown,
        };
        if !self.scopes.is_empty() {
            let already_declared = self
                .scopes
                .last()
                .is_some_and(|scope| scope.contains_key(alias_token.lexeme()));
            if already_declared {
                if let Some(info) = self
                    .scopes
                    .last_mut()
                    .and_then(|scope| scope.get_mut(alias_token.lexeme()))
                {
                    info.ty = module_ty;
                    info.initialized = true;
                }
            } else {
                self.declare_var(&alias_token, module_ty);
                self.define_var(&alias_token);
            }
        }
        Ty::Void
    }

    fn visit_alias_statement(&mut self, statement: &statement::Alias) -> Ty {
        let key = statement.name.lexeme().to_owned();
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        if let Some(alias) = self.aliases.get(&key).cloned() {
            let map = Self::generic_placeholder_map(&alias.generics);
            self.generics = map.clone();
            self.generic_bounds = HashMap::new();
            for generic in &alias.generics {
                self.generic_bounds.insert(
                    generic.name.lexeme().to_owned(),
                    generic.bounds.iter().map(Self::path_key).collect(),
                );
            }
            let mut stack = vec![];
            self.ty_from_datatype(&alias.datatype, &map, &mut stack);
        } else {
            let map = Self::generic_placeholder_map(&statement.generics);
            self.generics = map.clone();
            self.generic_bounds = HashMap::new();
            for generic in &statement.generics {
                self.generic_bounds.insert(
                    generic.name.lexeme().to_owned(),
                    generic.bounds.iter().map(Self::path_key).collect(),
                );
            }
            let mut stack = vec![];
            self.ty_from_datatype(&statement.datatype, &map, &mut stack);
        }
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        Ty::Void
    }

    fn visit_function_statement(&mut self, statement: &Function) -> Ty {
        let purity = Self::purity_of(&statement.purity);
        let flexible = statement.return_type.is_none();
        let ret = self.check_callable_body(CallableBodyContext {
            params: &statement.params,
            generics: &statement.generics,
            return_type: statement.return_type.as_ref(),
            body: &statement.body,
            function_type: FunctionType::Function,
            purity,
            flexible,
            token: &statement.name,
        });
        if flexible
            && let Some(GlobalSymbol::Function(sig)) = self.globals.get_mut(statement.name.lexeme())
        {
            sig.inferred_return = Some(ret);
        }
        Ty::Void
    }

    fn visit_functionsig_statement(&mut self, statement: &FunctionSig) -> Ty {
        self.visit_signature_types(
            &statement.params,
            &statement.generics,
            statement.return_type.as_ref(),
        );
        Ty::Void
    }

    fn visit_class_statement(&mut self, statement: &statement::Class) -> Ty {
        let saved_class = self.current_class_name.clone();
        let saved_kind = self.current_type_kind;
        let saved_self = self.current_self_ty.clone();
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        let saved_function = self.current_function;
        let saved_purity = self.current_pure;
        let saved_return = self.current_return_type.clone();
        let saved_scopes = std::mem::take(&mut self.scopes);

        let name = statement.name.lexeme().to_owned();
        let placeholder_args: Vec<Ty> = statement
            .generics
            .iter()
            .map(|g| Ty::Generic(g.name.lexeme().to_owned()))
            .collect();
        self.current_class_name = Some(name.clone());
        self.current_type_kind = Some(TypeKind::Class);
        self.current_self_ty = Some(Ty::Named(name.clone(), placeholder_args.clone()));
        self.current_function = FunctionType::None;
        self.current_pure = false;
        self.generics = HashMap::new();
        self.generic_bounds = HashMap::new();
        for generic in &statement.generics {
            let generic_name = generic.name.lexeme().to_owned();
            self.generics
                .insert(generic_name.clone(), Ty::Generic(generic_name.clone()));
            self.generic_bounds.insert(
                generic_name,
                generic.bounds.iter().map(Self::path_key).collect(),
            );
        }

        let mut seen_fields = HashSet::new();
        for field in &statement.fields {
            if !seen_fields.insert(field.name.lexeme().to_owned()) {
                self.error(
                    &field.name,
                    format!("Duplicate field '{}'.", field.name.lexeme()),
                );
            }
            let _ = self.convert_current_dt(&field.datatype);
        }
        let mut seen_methods = HashSet::new();
        for method in &statement.methods {
            match method {
                Statement::Function(func) => {
                    if !seen_methods.insert(func.name.lexeme().to_owned()) {
                        self.error(
                            &func.name,
                            format!("Duplicate method '{}'.", func.name.lexeme()),
                        );
                    }
                    if seen_fields.contains(func.name.lexeme()) {
                        self.error(
                            &func.name,
                            format!(
                                "Method '{}' conflicts with a field of the same name.",
                                func.name.lexeme()
                            ),
                        );
                    }
                }
                Statement::FunctionSig(sig)
                    if !seen_methods.insert(sig.name.lexeme().to_owned()) =>
                {
                    self.error(
                        &sig.name,
                        format!("Duplicate method '{}'.", sig.name.lexeme()),
                    );
                }
                _ => (),
            }
        }
        for supertype in &statement.supertypes {
            let resolved = self.convert_current_dt(supertype);
            match resolved {
                Ty::Named(parent_name, _) => {
                    match self.types.get(&parent_name).map(|info| info.kind) {
                        Some(TypeKind::Class) | Some(TypeKind::Trait) => (),
                        Some(_) => self.error(
                            supertype.get_token(),
                            format!("Class '{}' cannot inherit from '{}'.", name, parent_name),
                        ),
                        None => (),
                    }
                }
                Ty::Unknown => (),
                _ => self.error(
                    supertype.get_token(),
                    format!("Class '{}' can only inherit from classes and traits.", name),
                ),
            }
        }

        for method in &statement.methods {
            match method {
                Statement::Function(func) => {
                    let function_type = if func.name.lexeme() == "init" {
                        FunctionType::Initializer
                    } else {
                        FunctionType::Method
                    };
                    let flexible =
                        func.return_type.is_none() && function_type != FunctionType::Initializer;
                    let ret = self.check_callable_body(CallableBodyContext {
                        params: &func.params,
                        generics: &func.generics,
                        return_type: func.return_type.as_ref(),
                        body: &func.body,
                        function_type,
                        purity: Self::purity_of(&func.purity),
                        flexible,
                        token: &func.name,
                    });
                    if func.return_type.is_none() {
                        self.associate_method_inference(&name, func.name.lexeme(), ret);
                    }
                }
                Statement::FunctionSig(sig) => {
                    self.visit_signature_types(
                        &sig.params,
                        &sig.generics,
                        sig.return_type.as_ref(),
                    );
                }
                _ => (),
            }
        }
        self.validate_trait_implementations(&name);

        self.scopes = saved_scopes;
        self.current_class_name = saved_class;
        self.current_type_kind = saved_kind;
        self.current_self_ty = saved_self;
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        self.current_function = saved_function;
        self.current_pure = saved_purity;
        self.current_return_type = saved_return;
        Ty::Void
    }

    fn visit_trait_statement(&mut self, statement: &statement::Trait) -> Ty {
        let saved_class = self.current_class_name.clone();
        let saved_kind = self.current_type_kind;
        let saved_self = self.current_self_ty.clone();
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        let saved_function = self.current_function;
        let saved_purity = self.current_pure;
        let saved_return = self.current_return_type.clone();
        let saved_scopes = std::mem::take(&mut self.scopes);

        let name = statement.name.lexeme().to_owned();
        let placeholder_args: Vec<Ty> = statement
            .generics
            .iter()
            .map(|g| Ty::Generic(g.name.lexeme().to_owned()))
            .collect();
        self.current_class_name = Some(name.clone());
        self.current_type_kind = Some(TypeKind::Trait);
        self.current_self_ty = Some(Ty::Named(name.clone(), placeholder_args));
        self.current_function = FunctionType::None;
        self.current_pure = false;
        self.generics = HashMap::new();
        self.generic_bounds = HashMap::new();
        for generic in &statement.generics {
            let generic_name = generic.name.lexeme().to_owned();
            self.generics
                .insert(generic_name.clone(), Ty::Generic(generic_name.clone()));
            self.generic_bounds.insert(
                generic_name,
                generic.bounds.iter().map(Self::path_key).collect(),
            );
        }
        for supertype in &statement.supertypes {
            let resolved = self.convert_current_dt(supertype);
            match resolved {
                Ty::Named(parent_name, _) => {
                    match self.types.get(&parent_name).map(|info| info.kind) {
                        Some(TypeKind::Trait) => (),
                        Some(_) => self.error(
                            supertype.get_token(),
                            format!(
                                "Trait '{}' can only inherit from traits, not '{}'.",
                                name, parent_name
                            ),
                        ),
                        None => (),
                    }
                }
                Ty::Unknown => (),
                _ => self.error(
                    supertype.get_token(),
                    format!("Trait '{}' can only inherit from traits.", name),
                ),
            }
        }
        let mut seen_methods = HashSet::new();
        for method in &statement.methods {
            match method {
                Statement::Function(func) => {
                    if !seen_methods.insert(func.name.lexeme().to_owned()) {
                        self.error(
                            &func.name,
                            format!("Duplicate method '{}'.", func.name.lexeme()),
                        );
                    }
                    let ret = self.check_callable_body(CallableBodyContext {
                        params: &func.params,
                        generics: &func.generics,
                        return_type: func.return_type.as_ref(),
                        body: &func.body,
                        function_type: FunctionType::Method,
                        purity: Self::purity_of(&func.purity),
                        flexible: func.return_type.is_none(),
                        token: &func.name,
                    });
                    if func.return_type.is_none() {
                        self.associate_method_inference(&name, func.name.lexeme(), ret);
                    }
                }
                Statement::FunctionSig(sig) => {
                    if !seen_methods.insert(sig.name.lexeme().to_owned()) {
                        self.error(
                            &sig.name,
                            format!("Duplicate method '{}'.", sig.name.lexeme()),
                        );
                    }
                    self.visit_signature_types(
                        &sig.params,
                        &sig.generics,
                        sig.return_type.as_ref(),
                    );
                }
                _ => (),
            }
        }
        self.validate_trait_overrides(&name);

        self.scopes = saved_scopes;
        self.current_class_name = saved_class;
        self.current_type_kind = saved_kind;
        self.current_self_ty = saved_self;
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        self.current_function = saved_function;
        self.current_pure = saved_purity;
        self.current_return_type = saved_return;
        Ty::Void
    }

    fn visit_struct_statement(&mut self, statement: &statement::Struct) -> Ty {
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        self.generics = HashMap::new();
        self.generic_bounds = HashMap::new();
        for generic in &statement.generics {
            let name = generic.name.lexeme().to_owned();
            self.generics
                .insert(name.clone(), Ty::Generic(name.clone()));
            self.generic_bounds
                .insert(name, generic.bounds.iter().map(Self::path_key).collect());
        }
        let mut seen = HashSet::new();
        for field in &statement.fields {
            if !seen.insert(field.name.lexeme().to_owned()) {
                self.error(
                    &field.name,
                    format!("Duplicate field '{}'.", field.name.lexeme()),
                );
            }
            let _ = self.convert_current_dt(&field.datatype);
        }
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        Ty::Void
    }

    fn visit_enum_statement(&mut self, statement: &statement::Enum) -> Ty {
        let saved_generics = self.generics.clone();
        let saved_bounds = self.generic_bounds.clone();
        self.generics = HashMap::new();
        self.generic_bounds = HashMap::new();
        for generic in &statement.generics {
            let name = generic.name.lexeme().to_owned();
            self.generics
                .insert(name.clone(), Ty::Generic(name.clone()));
            self.generic_bounds
                .insert(name, generic.bounds.iter().map(Self::path_key).collect());
        }
        let mut seen = HashSet::new();
        for variant in &statement.variants {
            if !seen.insert(variant.name.lexeme().to_owned()) {
                self.error(
                    &variant.name,
                    format!("Duplicate variant '{}'.", variant.name.lexeme()),
                );
            }
            for field in &variant.fields {
                let _ = self.convert_current_dt(field);
            }
        }
        self.generics = saved_generics;
        self.generic_bounds = saved_bounds;
        Ty::Void
    }

    fn visit_const_statement(&mut self, statement: &statement::Const) -> Ty {
        let declared = self.convert_current_dt(&statement.datatype);
        let value_ty = self.check_expr(&statement.value);
        if !self.assignable(&declared, &value_ty) {
            self.error(
                &statement.name,
                format!(
                    "Constant '{}' expects type '{}' but got '{}'.",
                    statement.name.lexeme(),
                    Self::format_ty(&declared),
                    Self::format_ty(&value_ty)
                ),
            );
        }
        Ty::Void
    }
}

impl<'a> Resolver<'a> {
    fn is_public(visibility: &Option<Token>) -> bool {
        matches!(
            visibility.as_ref().map(|token| token.token_type()),
            Some(TokenType::Public)
        )
    }

    fn module_exports_for(&mut self, statement: &statement::Invoke) -> Option<ModuleExports> {
        let display = statement
            .path
            .segments
            .iter()
            .map(|token| token.lexeme().to_owned())
            .collect::<Vec<_>>()
            .join(".");
        let path_token = statement
            .path
            .segments
            .first()
            .cloned()
            .unwrap_or_else(Self::synthetic_token);
        let Some(module_id) = self.interpreter.find_library(&statement.path.segments) else {
            self.error(&path_token, format!("Cannot find library '{}'.", display));
            return None;
        };
        if self
            .invoke_stack
            .borrow()
            .iter()
            .any(|pending| pending == &module_id)
        {
            self.error(&path_token, format!("Cyclic invoke of '{}'.", display));
            return None;
        }
        if let Some(exports) = self.module_exports_cache.borrow().get(&module_id) {
            return Some(exports.clone());
        }
        let ast = self.interpreter.module_ast(&module_id, self.diagnostics);
        let Some(ast) = ast else {
            self.error(&path_token, format!("Cannot load library '{}'.", display));
            return None;
        };
        self.invoke_stack.borrow_mut().push(module_id.clone());
        let invoke_stack = Rc::clone(&self.invoke_stack);
        let module_exports_cache = Rc::clone(&self.module_exports_cache);
        let mut child_state = ResolverState::default();
        let mut child = Resolver::new(self.diagnostics, self.interpreter, &mut child_state, false);
        child.invoke_stack = invoke_stack;
        child.module_exports_cache = module_exports_cache;
        let mut exports = child.resolve_module_program(&ast);
        drop(child);
        exports.source = Some(module_id.clone());
        self.invoke_stack.borrow_mut().pop();
        self.module_exports_cache
            .borrow_mut()
            .insert(module_id, exports.clone());
        Some(exports)
    }

    fn resolve_module_program(&mut self, ast: &[Statement]) -> ModuleExports {
        self.predeclare(ast);
        self.validate_generics();
        self.check_inheritance_cycles();
        self.begin_scope();
        self.declare_base_scope();
        for statement in ast {
            self.resolve_statement(statement);
        }
        self.end_scope();
        self.collect_module_exports()
    }

    fn declare_base_scope(&mut self) {
        let globals = self.globals.clone();
        for (name, symbol) in globals {
            match symbol {
                GlobalSymbol::Function(sig) => {
                    let token = sig.token.clone();
                    let ty = self.sig_to_func_ty(&sig, &HashMap::new());
                    self.declare_var(&token, ty);
                    self.define_var(&token);
                }
                GlobalSymbol::Const {
                    datatype, token, ..
                } => {
                    let saved_suppress = self.suppress_bounds;
                    self.suppress_bounds = true;
                    let map = HashMap::new();
                    let mut stack = vec![];
                    let ty = self.ty_from_datatype(&datatype, &map, &mut stack);
                    self.suppress_bounds = saved_suppress;
                    self.declare_var(&token, ty);
                    self.define_var(&token);
                }
                GlobalSymbol::Invoke => {
                    let ty = if self.modules.contains_key(&name) {
                        Ty::Named(name.clone(), vec![])
                    } else {
                        Ty::Unknown
                    };
                    let token = Token::new(TokenType::Identifier, name, None, 0);
                    self.declare_var(&token, ty);
                    self.define_var(&token);
                }
            }
        }
        let types = self.types.clone();
        for (name, info) in types {
            let token = info.token.clone();
            let ty = Ty::Type(name, vec![Ty::Unknown; info.generics.len()]);
            self.declare_var(&token, ty);
            self.define_var(&token);
        }
    }

    fn collect_module_exports(&mut self) -> ModuleExports {
        let mut functions = HashMap::new();
        let mut consts = HashMap::new();
        let mut all_names = HashSet::new();
        for (name, symbol) in self.globals.clone() {
            all_names.insert(name.clone());
            match symbol {
                GlobalSymbol::Function(sig) => {
                    if Self::is_public(&sig.visibility) {
                        functions.insert(name, sig);
                    }
                }
                GlobalSymbol::Const {
                    datatype,
                    visibility,
                    token,
                } => {
                    if Self::is_public(&visibility) {
                        consts.insert(name, (token, datatype));
                    }
                }
                GlobalSymbol::Invoke => (),
            }
        }
        let mut types = HashMap::new();
        for (name, info) in self.types.clone() {
            if name.contains('.') {
                continue;
            }
            all_names.insert(name.clone());
            if Self::is_public(&info.visibility) {
                types.insert(name, info);
            }
        }
        let mut aliases = HashMap::new();
        for (name, alias) in self.aliases.clone() {
            if name.contains('.') {
                continue;
            }
            all_names.insert(name.clone());
            if Self::is_public(&alias.visibility) {
                aliases.insert(name, alias);
            }
        }
        let mut modules = HashMap::new();
        for (key, entry) in self.modules.clone() {
            if key.contains('.') {
                continue;
            }
            all_names.insert(key.clone());
            modules.insert(key, entry);
        }
        ModuleExports {
            functions,
            consts,
            types,
            aliases,
            modules,
            source: None,
            all_names,
        }
    }

    fn rewrite_path(path: &Path, rewrite: &HashMap<String, Vec<Token>>) -> Path {
        for length in (1..=path.segments.len()).rev() {
            let key = path.segments[..length]
                .iter()
                .map(|token| token.lexeme().to_owned())
                .collect::<Vec<_>>()
                .join(".");
            if let Some(prefix) = rewrite.get(&key) {
                let mut segments = prefix.clone();
                segments.extend(path.segments[length..].iter().cloned());
                return Path { segments };
            }
        }
        path.clone()
    }

    fn rewrite_datatype(datatype: &DataType, rewrite: &HashMap<String, Vec<Token>>) -> DataType {
        match datatype {
            DataType::Primitive(_, _) | DataType::SelfType(_) => datatype.clone(),
            DataType::Array(token, inner) => DataType::Array(
                token.clone(),
                Box::new(Self::rewrite_datatype(inner, rewrite)),
            ),
            DataType::Tuple(token, elements) => DataType::Tuple(
                token.clone(),
                elements
                    .iter()
                    .map(|element| Self::rewrite_datatype(element, rewrite))
                    .collect(),
            ),
            DataType::Function(token, params, returns) => DataType::Function(
                token.clone(),
                params
                    .iter()
                    .map(|param| Self::rewrite_datatype(param, rewrite))
                    .collect(),
                returns
                    .as_ref()
                    .map(|returns| Box::new(Self::rewrite_datatype(returns, rewrite))),
            ),
            DataType::Named(token, path, args) => DataType::Named(
                token.clone(),
                Self::rewrite_path(path, rewrite),
                args.iter()
                    .map(|arg| Self::rewrite_datatype(arg, rewrite))
                    .collect(),
            ),
        }
    }

    fn rewrite_generics(generics: &mut [GenericParam], rewrite: &HashMap<String, Vec<Token>>) {
        for generic in generics.iter_mut() {
            generic.bounds = generic
                .bounds
                .iter()
                .map(|bound| Self::rewrite_path(bound, rewrite))
                .collect();
        }
    }

    fn rewrite_sig(sig: &mut FuncSigInfo, rewrite: &HashMap<String, Vec<Token>>) {
        for param in sig.params.iter_mut() {
            param.datatype = Self::rewrite_datatype(&param.datatype, rewrite);
        }
        if let Some(return_type) = sig.return_type.as_mut() {
            *return_type = Self::rewrite_datatype(return_type, rewrite);
        }
        Self::rewrite_generics(&mut sig.generics, rewrite);
    }

    fn rewrite_typeinfo(info: &mut TypeInfo, rewrite: &HashMap<String, Vec<Token>>) {
        info.supertypes = info
            .supertypes
            .iter()
            .map(|supertype| Self::rewrite_datatype(supertype, rewrite))
            .collect();
        for field in info.fields.iter_mut() {
            field.datatype = Self::rewrite_datatype(&field.datatype, rewrite);
        }
        for method in info.methods.iter_mut() {
            Self::rewrite_sig(&mut method.sig, rewrite);
        }
        for variant in info.variants.iter_mut() {
            variant.fields = variant
                .fields
                .iter()
                .map(|field| Self::rewrite_datatype(field, rewrite))
                .collect();
        }
        Self::rewrite_generics(&mut info.generics, rewrite);
    }

    fn install_module(&mut self, exports: &ModuleExports, prefix: &[Token]) {
        let module_key = prefix
            .iter()
            .map(|token| token.lexeme().to_owned())
            .collect::<Vec<_>>()
            .join(".");
        let mut rewrite: HashMap<String, Vec<Token>> = HashMap::new();
        let prefix_tokens: Vec<Token> = prefix.to_vec();
        for name in exports.types.keys() {
            let mut target = prefix_tokens.clone();
            target.push(Token::new(TokenType::Identifier, name.clone(), None, 0));
            rewrite.insert(name.clone(), target);
        }
        for name in exports.modules.keys() {
            let mut target = prefix_tokens.clone();
            target.push(Token::new(TokenType::Identifier, name.clone(), None, 0));
            rewrite.insert(name.clone(), target);
        }
        for (name, info) in exports.types.clone() {
            let mut installed = info;
            Self::rewrite_typeinfo(&mut installed, &rewrite);
            let full = format!("{}.{}", module_key, name);
            installed.name = full.clone();
            installed.visibility = None;
            self.types.insert(full, installed);
        }
        for (_name, (alias_token, nested)) in exports.modules.clone() {
            let mut nested_prefix = prefix.to_vec();
            nested_prefix.push(alias_token);
            self.install_module(&nested, &nested_prefix);
        }
        for (name, alias) in exports.aliases.clone() {
            let mut installed = alias;
            installed.datatype = Self::rewrite_datatype(&installed.datatype, &rewrite);
            Self::rewrite_generics(&mut installed.generics, &rewrite);
            self.aliases
                .insert(format!("{}.{}", module_key, name), installed);
        }
        let mut methods = vec![];
        for (_, sig) in exports.functions.clone() {
            let mut installed = sig;
            Self::rewrite_sig(&mut installed, &rewrite);
            installed.visibility = None;
            methods.push(MethodDecl {
                sig: installed,
                body: None,
            });
        }
        let mut fields = vec![];
        for (_, (token, datatype)) in exports.consts.clone() {
            let installed = Self::rewrite_datatype(&datatype, &rewrite);
            fields.push(FieldDecl {
                name: token,
                datatype: installed,
                visibility: None,
            });
        }
        let module_token = prefix.last().cloned().unwrap_or_else(Self::synthetic_token);
        if let Some(source) = &exports.source {
            self.module_sources
                .insert(module_key.clone(), source.clone());
        }
        self.types.insert(
            module_key.clone(),
            TypeInfo {
                name: module_key.clone(),
                kind: TypeKind::Module,
                generics: vec![],
                supertypes: vec![],
                fields,
                methods,
                variants: vec![],
                visibility: None,
                token: module_token.clone(),
            },
        );
        self.modules
            .insert(module_key, (module_token, exports.clone()));
    }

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
