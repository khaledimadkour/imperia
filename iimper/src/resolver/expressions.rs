use super::*;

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
        _original: &Rc<Expression>,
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
            expression.slot.set(Some(distance));
            expression.index.set(Some(info.slot));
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

