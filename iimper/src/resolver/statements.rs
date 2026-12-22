use super::*;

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
        statement
            .slot
            .set(self.declare_var(&statement.name, declared.clone().unwrap_or(Ty::Unknown)));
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
        let loop_slot = self.declare_var(&statement.name, element_ty);
        statement.slot.set(loop_slot);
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
            clause.slot.set(self.declare_var(&clause.name, catch_ty));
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
                statement.slot.set(self.declare_var(&alias_token, module_ty));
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

