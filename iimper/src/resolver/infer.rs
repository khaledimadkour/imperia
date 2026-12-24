use super::*;

impl<'a> Resolver<'a> {
    pub(super) fn pattern_token(pattern: &Pattern) -> Option<Token> {
        match pattern {
            Pattern::Wildcard => None,
            Pattern::Literal(literal) => Self::expression_token(&literal.value),
            Pattern::Capture(capture) => capture.path.segments.last().cloned(),
            Pattern::Struct(struct_pattern) => struct_pattern.name.segments.last().cloned(),
            Pattern::TupleVariant(variant) => variant.name.segments.last().cloned(),
            Pattern::Tuple(tuple) => tuple.elements.iter().find_map(Self::pattern_token),
        }
    }

    pub(super) fn unknown_args_for(&self, type_name: &str) -> Vec<Ty> {
        self.types
            .get(type_name)
            .map(|info| vec![Ty::Unknown; info.generics.len()])
            .unwrap_or_default()
    }

    fn builtin_method_type(object_ty: &Ty, name: &str) -> Option<(Vec<Ty>, Ty, Purity)> {
        match object_ty {
            Ty::Str => {
                let (params, ret) = match name {
                    "len" => (vec![], Ty::Int),
                    "is_empty" => (vec![], Ty::Bool),
                    "trim" | "trim_start" | "trim_end" | "upper" | "lower" => (vec![], Ty::Str),
                    "contains" | "starts_with" | "ends_with" => (vec![Ty::Str], Ty::Bool),
                    "replace" => (vec![Ty::Str, Ty::Str], Ty::Str),
                    "split" => (vec![Ty::Str], Ty::Array(Box::new(Ty::Str))),
                    "index_of" => (vec![Ty::Str], Ty::Int),
                    "repeat" => (vec![Ty::Int], Ty::Str),
                    "chars" => (vec![], Ty::Array(Box::new(Ty::Char))),
                    _ => return None,
                };
                Some((params, ret, Purity::Pure))
            }
            Ty::Array(inner) => {
                let element = (**inner).clone();
                let (params, ret, purity) = match name {
                    "len" => (vec![], Ty::Int, Purity::Pure),
                    "is_empty" => (vec![], Ty::Bool, Purity::Pure),
                    "push" => (vec![element], Ty::Void, Purity::Impure),
                    "pop" => (vec![], element, Purity::Impure),
                    "contains" => (vec![element], Ty::Bool, Purity::Pure),
                    "index_of" => (vec![element], Ty::Int, Purity::Pure),
                    "join" => (vec![Ty::Str], Ty::Str, Purity::Pure),
                    "reverse" => (vec![], Ty::Void, Purity::Impure),
                    "remove" => (vec![Ty::Int], element, Purity::Impure),
                    "clear" => (vec![], Ty::Void, Purity::Impure),
                    _ => return None,
                };
                Some((params, ret, purity))
            }
            Ty::Tuple(_) => {
                let ret = match name {
                    "len" => Ty::Int,
                    "is_empty" => Ty::Bool,
                    _ => return None,
                };
                Some((vec![], ret, Purity::Pure))
            }
            Ty::Map(key, value) => {
                let key = (**key).clone();
                let value = (**value).clone();
                let (params, ret, purity) = match name {
                    "len" => (vec![], Ty::Int, Purity::Pure),
                    "is_empty" => (vec![], Ty::Bool, Purity::Pure),
                    "set" => (vec![key, value], Ty::Void, Purity::Impure),
                    "get" => (vec![key], value, Purity::Pure),
                    "get_or" => (vec![key.clone(), value.clone()], value, Purity::Pure),
                    "contains_key" => (vec![key], Ty::Bool, Purity::Pure),
                    "remove" => (vec![key], value, Purity::Impure),
                    "keys" => (vec![], Ty::Array(Box::new(key)), Purity::Pure),
                    "values" => (vec![], Ty::Array(Box::new(value)), Purity::Pure),
                    "entries" => (
                        vec![],
                        Ty::Array(Box::new(Ty::Tuple(vec![key, value]))),
                        Purity::Pure,
                    ),
                    "clear" => (vec![], Ty::Void, Purity::Impure),
                    _ => return None,
                };
                Some((params, ret, purity))
            }
            _ => None,
        }
    }

    pub(super) fn member_access(&mut self, object_ty: &Ty, name: &Token) -> MemberAccess {
        match object_ty {
            Ty::Unknown => MemberAccess {
                ty: Ty::Unknown,
                is_field: true,
                dynamic: true,
            },
            Ty::Str | Ty::Array(_) | Ty::Tuple(_) | Ty::Map(_, _) => {
                if let Some((params, ret, purity)) =
                    Self::builtin_method_type(object_ty, name.lexeme())
                {
                    MemberAccess {
                        ty: Ty::Func(FuncTy {
                            generics: vec![],
                            params,
                            ret: Box::new(ret),
                            purity,
                        }),
                        is_field: false,
                        dynamic: false,
                    }
                } else {
                    let kind = match object_ty {
                        Ty::Str => "Str",
                        Ty::Array(_) => "Array",
                        Ty::Tuple(_) => "Tuple",
                        Ty::Map(_, _) => "Map",
                        _ => unreachable!(),
                    };
                    self.error(
                        name,
                        format!(
                            "Undefined property '{}' on type '{}'.",
                            name.lexeme(),
                            kind
                        ),
                    );
                    MemberAccess {
                        ty: Ty::Unknown,
                        is_field: false,
                        dynamic: false,
                    }
                }
            }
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

    pub(super) fn satisfies_bound(&self, ty: &Ty, trait_name: &str) -> bool {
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

    pub(super) fn bind_generic_bounds(
        &mut self,
        infos: &[GenericInfo],
        map: &mut TypeArguments,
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

    pub(super) fn infer_from(
        pattern: &Ty,
        actual: &Ty,
        allowed: &HashSet<String>,
        map: &mut TypeArguments,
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
            Ty::Map(pattern_key, pattern_value) => {
                if let Ty::Map(actual_key, actual_value) = actual {
                    Self::infer_from(pattern_key, actual_key, allowed, map);
                    Self::infer_from(pattern_value, actual_value, allowed, map);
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

    pub(super) fn check_func_call(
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

    pub(super) fn check_enum_ctor_call(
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

    pub(super) fn check_callable_body(&mut self, context: CallableBodyContext<'_>) -> Ty {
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
        self.begin_scope();
        if matches!(
            function_type,
            FunctionType::Method | FunctionType::Initializer
        ) && let Some(self_ty) = self.current_self_ty.clone()
        {
            let self_token =
                Token::new(TokenType::SelfTerm, "Self".to_string(), None, token.line());
            self.declare_var(&self_token, self_ty);
            self.define_var(&self_token);
        }
        for param in params {
            if Self::is_self_param(param) {
                continue;
            }
            let ty = self.convert_current_dt(&param.datatype);
            param.slot.set(self.declare_var(&param.name, ty.clone()));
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

    pub(super) fn check_expr(&mut self, expression: &Rc<Expression>) -> Ty {
        expression.accept(self)
    }

    pub(super) fn synthetic_token() -> Token {
        Token::new(TokenType::Eof, "".to_string(), None, 0)
    }

    pub(super) fn expression_token(expression: &Rc<Expression>) -> Option<Token> {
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

    pub(super) fn unify_branch_types(&mut self, left: Ty, right: Ty, token: &Token, context: &str) -> Ty {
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

    pub(super) fn cast_possible(&self, from: &Ty, to: &Ty) -> bool {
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
            (Ty::Map(from_key, from_value), Ty::Map(to_key, to_value)) => {
                self.cast_possible(from_key, to_key)
                    && self.cast_possible(from_value, to_value)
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

    pub(super) fn require_bool(&mut self, ty: &Ty, token: &Token, context: &str) {
        if !matches!(ty, Ty::Bool | Ty::Unknown) {
            self.error(
                token,
                format!("{} must be Bool, got '{}'.", context, Self::format_ty(ty)),
            );
        }
    }

    pub(super) fn int_literal(expression: &Rc<Expression>) -> Option<i64> {
        match expression.as_ref() {
            Expression::Literal(literal) => match &literal.value {
                Some(Object::Integer(value)) => Some(*value),
                _ => None,
            },
            Expression::Grouping(grouping) => Self::int_literal(&grouping.expression),
            _ => None,
        }
    }

    pub(super) fn arrow_binary_type(&mut self, operator: &Token, left: Ty, right: Ty) -> Ty {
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

    pub(super) fn collect_generic_names(ty: &Ty, names: &mut HashSet<String>) {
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
            Ty::Map(key, value) => {
                Self::collect_generic_names(key, names);
                Self::collect_generic_names(value, names);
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

    pub(super) fn check_type_call(
        &mut self,
        type_name: &str,
        _type_args: &[Ty],
        arguments: &[Rc<Expression>],
        token: &Token,
    ) -> Ty {
        if type_name == "Map" {
            for argument in arguments {
                self.check_expr(argument);
            }
            if !arguments.is_empty() {
                self.error(
                    token,
                    format!(
                        "Expected 0 argument(s) for 'Map' but got {}.",
                        arguments.len()
                    ),
                );
            }
            return match self.inference_hint.take() {
                Some(Ty::Map(key, value)) => Ty::Map(key, value),
                _ => Ty::Map(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
            };
        }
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

}
