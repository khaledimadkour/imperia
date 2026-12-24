use super::*;

impl<'a> Resolver<'a> {
    pub(super) fn subst_ty(ty: &Ty, map: &TypeArguments) -> Ty {
        match ty {
            Ty::Generic(name) => map.get(name).cloned().unwrap_or_else(|| ty.clone()),
            Ty::Array(inner) => Ty::Array(Box::new(Self::subst_ty(inner, map))),
            Ty::Tuple(elements) => {
                Ty::Tuple(elements.iter().map(|t| Self::subst_ty(t, map)).collect())
            }
            Ty::Map(key, value) => Ty::Map(
                Box::new(Self::subst_ty(key, map)),
                Box::new(Self::subst_ty(value, map)),
            ),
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

    pub(super) fn format_ty(ty: &Ty) -> String {
        match ty {
            Ty::Str => "Str".to_string(),
            Ty::Char => "Char".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Int => "Int".to_string(),
            Ty::Int64 => "Int64".to_string(),
            Ty::Float => "Float".to_string(),
            Ty::Float64 => "Float64".to_string(),
            Ty::Void => "Void".to_string(),
            Ty::Foreign => "Foreign".to_string(),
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
            Ty::Map(key, value) => {
                format!("Map<{}, {}>", Self::format_ty(key), Self::format_ty(value))
            }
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

    pub(super) fn is_numeric(ty: &Ty) -> bool {
        matches!(ty, Ty::Int | Ty::Int64 | Ty::Float | Ty::Float64)
    }

    pub(super) fn is_float(ty: &Ty) -> bool {
        matches!(ty, Ty::Float | Ty::Float64)
    }

    pub(super) fn is_int(ty: &Ty) -> bool {
        matches!(ty, Ty::Int | Ty::Int64)
    }

    pub(super) fn same_family(expected: &Ty, actual: &Ty) -> bool {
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

    pub(super) fn resolve_datatype_value(
        &self,
        datatype: &DataType,
        generics: &TypeArguments,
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
                PrimitiveDataType::Foreign => Ty::Foreign,
                PrimitiveDataType::Value => Ty::Unknown,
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
                if path.segments.len() == 1 && key == "Map" {
                    let key_ty = resolved_args.first().cloned().unwrap_or(Ty::Unknown);
                    let value_ty = resolved_args.get(1).cloned().unwrap_or(Ty::Unknown);
                    return Ty::Map(Box::new(key_ty), Box::new(value_ty));
                }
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

    pub(super) fn ty_is_subtype(&self, actual: &Ty, expected: &Ty) -> bool {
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

    pub(super) fn assignable(&self, expected: &Ty, actual: &Ty) -> bool {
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
            (Ty::Map(expected_key, expected_value), Ty::Map(actual_key, actual_value)) => {
                self.assignable(expected_key, actual_key)
                    && self.assignable(actual_key, expected_key)
                    && self.assignable(expected_value, actual_value)
                    && self.assignable(actual_value, expected_value)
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

    pub(super) fn is_subtype_name(&self, actual: &str, expected: &str) -> bool {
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

    pub(super) fn types_compatible(&self, left: &Ty, right: &Ty) -> bool {
        self.assignable(left, right) || self.assignable(right, left)
    }

    pub(super) fn ty_from_datatype(
        &mut self,
        datatype: &DataType,
        generics: &TypeArguments,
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
                PrimitiveDataType::Foreign => Ty::Foreign,
                PrimitiveDataType::Value => Ty::Unknown,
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
                let converted_args: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.ty_from_datatype(arg, generics, alias_stack))
                    .collect();
                if path.segments.len() == 1 && key == "Map" {
                    if converted_args.len() != 2 {
                        self.error(
                            token,
                            format!(
                                "Type 'Map' expects 2 type argument(s) but got {}.",
                                converted_args.len()
                            ),
                        );
                    }
                    let key_ty = converted_args.first().cloned().unwrap_or(Ty::Unknown);
                    let value_ty = converted_args.get(1).cloned().unwrap_or(Ty::Unknown);
                    return Ty::Map(Box::new(key_ty), Box::new(value_ty));
                }
                if let Some(alias) = self.aliases.get(&key).cloned() {
                    if alias_stack.contains(&key) {
                        self.error(token, format!("Cyclic alias '{}'.", key));
                        return Ty::Unknown;
                    }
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

    pub(super) fn convert_current_dt(&mut self, datatype: &DataType) -> Ty {
        let generics = self.generics.clone();
        let mut stack = vec![];
        self.ty_from_datatype(datatype, &generics, &mut stack)
    }

    pub(super) fn sig_to_func_ty(&mut self, sig: &FuncSigInfo, outer_generics: &TypeArguments) -> Ty {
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

    pub(super) fn field_decl_ty(&mut self, declaring: &str, field: &FieldDecl, args: &[Ty]) -> Ty {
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

    pub(super) fn method_ty(&mut self, declaring: &str, sig: &FuncSigInfo, args: &[Ty]) -> Ty {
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

    pub(super) fn convert_supertype(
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

    pub(super) fn find_field_decl(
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

    pub(super) fn find_method_decl(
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

    pub(super) fn lookup_member_in_type(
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

    pub(super) fn check_member_visibility(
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

    pub(super) fn collect_missing_fields(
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

    pub(super) fn generic_placeholder_types(generics: &[GenericParam]) -> TypeArguments {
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

    pub(super) fn generic_value_map(&self, owner: &str, args: &[Ty]) -> TypeArguments {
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

    pub(super) fn sig_shape(
        &mut self,
        sig: &FuncSigInfo,
        type_map: &TypeArguments,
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

    pub(super) fn method_generic_bounds(sig: &FuncSigInfo) -> Vec<Vec<String>> {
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

    pub(super) fn visibility_compatible(&self, required: &Option<Token>, provided: &Option<Token>) -> bool {
        let required_private = required
            .as_ref()
            .is_some_and(|t| t.token_type() == TokenType::Private);
        let provided_private = provided
            .as_ref()
            .is_some_and(|t| t.token_type() == TokenType::Private);
        required_private || !provided_private
    }

    pub(super) fn purity_compatible(required: &Purity, provided: &Purity) -> bool {
        match required {
            Purity::Pure => provided == &Purity::Pure,
            Purity::Impure => provided != &Purity::Pure,
            Purity::Default => true,
        }
    }

    pub(super) fn compare_methods(
        &mut self,
        required: &MethodDecl,
        required_map: &TypeArguments,
        provided: &MethodDecl,
        provided_map: &TypeArguments,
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

    pub(super) fn collect_trait_methods(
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

    pub(super) fn find_class_chain_method(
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

    pub(super) fn validate_trait_implementations(&mut self, class_name: &str) {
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

    pub(super) fn validate_trait_overrides(&mut self, trait_name: &str) {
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

    pub(super) fn enum_name_for_key(&mut self, key: &str) -> Option<String> {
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

    pub(super) fn cover_pattern(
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

    pub(super) fn check_pattern_type_compatible(&mut self, pattern_ty: &Ty, subject_ty: &Ty, token: &Token) {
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

    pub(super) fn pattern_type_path(&mut self, path: &Path) -> Ty {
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

    pub(super) fn check_pattern(&mut self, pattern: &Pattern, subject_ty: &Ty) {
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
                    capture.slot.set(self.declare_var(token, subject_ty.clone()));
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
                        field_pattern
                            .slot
                            .set(self.declare_var(&field_pattern.name, found.ty));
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
                let map: TypeArguments = info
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
