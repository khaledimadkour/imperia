use super::*;

impl<'a> Resolver<'a> {
    pub(super) fn module_equivalent(&self, left: &str, right: &str) -> bool {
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

}
impl<'a> Resolver<'a> {
    pub(super) fn is_public(visibility: &Option<Token>) -> bool {
        matches!(
            visibility.as_ref().map(|token| token.token_type()),
            Some(TokenType::Public)
        )
    }

    pub(super) fn module_exports_for(&mut self, statement: &statement::Invoke) -> Option<ModuleExports> {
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
        let ordered: Rc<[Statement]> = statement::order_statements(&ast).into();
        self.interpreter.store_module_ast(module_id.clone(), ordered);
        exports.source = Some(module_id.clone());
        self.invoke_stack.borrow_mut().pop();
        self.module_exports_cache
            .borrow_mut()
            .insert(module_id, exports.clone());
        Some(exports)
    }

    pub(super) fn resolve_module_program(&mut self, ast: &[Statement]) -> ModuleExports {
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

    pub(super) fn declare_base_scope(&mut self) {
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

    pub(super) fn collect_module_exports(&mut self) -> ModuleExports {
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

    pub(super) fn rewrite_path(path: &Path, rewrite: &HashMap<String, Vec<Token>>) -> Path {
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

    pub(super) fn rewrite_datatype(datatype: &DataType, rewrite: &HashMap<String, Vec<Token>>) -> DataType {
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

    pub(super) fn rewrite_generics(generics: &mut [GenericParam], rewrite: &HashMap<String, Vec<Token>>) {
        for generic in generics.iter_mut() {
            generic.bounds = generic
                .bounds
                .iter()
                .map(|bound| Self::rewrite_path(bound, rewrite))
                .collect();
        }
    }

    pub(super) fn rewrite_sig(sig: &mut FuncSigInfo, rewrite: &HashMap<String, Vec<Token>>) {
        for param in sig.params.iter_mut() {
            param.datatype = Self::rewrite_datatype(&param.datatype, rewrite);
        }
        if let Some(return_type) = sig.return_type.as_mut() {
            *return_type = Self::rewrite_datatype(return_type, rewrite);
        }
        Self::rewrite_generics(&mut sig.generics, rewrite);
    }

    pub(super) fn rewrite_typeinfo(info: &mut TypeInfo, rewrite: &HashMap<String, Vec<Token>>) {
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

    pub(super) fn install_module(&mut self, exports: &ModuleExports, prefix: &[Token]) {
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

}
