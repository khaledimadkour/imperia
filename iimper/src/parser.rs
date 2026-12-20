use std::{sync::Arc, vec};

use crate::{
    Imperia,
    datatype::{DataType, Path},
    error::ParseError,
    expression::{
        ArrayExpr, BinaryExpr, CallExpr, CastExpr, CommaExpr, Expression, FieldInit, GetExpr,
        GroupingExpr, IndexExpr, InterpolatedExpr, InterpolationPart, LambdaExpr, LiteralExpr,
        LogicalExpr, SliceExpr, StructInitExpr, TernaryExpr, TupleExpr, UnaryExpr, VariableExpr,
    },
    pattern::{
        CapturePattern, FieldPattern, LiteralPattern, Pattern, StructPattern, TuplePattern,
        TupleVariantPattern,
    },
    statement::{
        Alias, Assign, Block, Case, CaseArm, CatchClause, Class, Const, DoWhile, Enum, EnumVariant,
        ExprStatement, Field, For, Function, FunctionSig, GenericParam, If, Invoke, Let, Param,
        Proclaim, Raise, Return, Statement, Struct, Trait, Try, While,
    },
    token::Token,
    token_type::TokenType,
};

pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
    allow_struct: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser { tokens, current: 0, allow_struct: true }
    }

    pub fn parse(&mut self, imperia: &mut Imperia) -> Result<Vec<Statement>, ParseError> {
        let mut statements: Vec<Statement> = vec![self.script_declaration(imperia)?];
        while !self.is_at_end() {
            statements.push(self.globals(imperia)?);
        }

        Ok(statements)
    }

    fn script_declaration(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        return match self.peek().token_type() {
            TokenType::Program => {
                self.consume(imperia, TokenType::Program, "Expect Program keyword.")?;
                let id = self.consume(imperia, TokenType::Identifier, "Expect program identifier.")?;
                self.consume(imperia, TokenType::Semicolon, "Expect ';' after script declaration.")?;
                Ok(Statement::Program(id))
            },
            TokenType::Library => {
                self.consume(imperia, TokenType::Library, "Expect Library keyword.")?;
                let id = self.consume(imperia, TokenType::Identifier, "Expect library identifier.")?;
                self.consume(imperia, TokenType::Semicolon, "Expect ';' after script declaration.")?;
                Ok(Statement::Library(id))
            },
            _ => Err(Self::error(
                imperia,
                self.previous(),
                "Expect script declaration.",
            )),
        };
    }

    fn error(imperia: &mut Imperia, token: Token, message: &str) -> ParseError {
        imperia.token_error(token, message);
        ParseError {}
    }

    fn expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        return self.comma_expression(imperia);
    }

    fn statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        if self.check(TokenType::LeftBrace) {
            return self.block_statement(imperia);
        }
        if self.match_next(vec![TokenType::Let]) {
            return self.let_statement(imperia);
        }
        if self.match_next(vec![TokenType::Proclaim]) {
            return self.proclaim_statement(imperia);
        }
        if self.match_next(vec![TokenType::If]) {
            return self.if_statement(imperia);
        }
        if self.match_next(vec![TokenType::Case]) {
            return self.case_statement(imperia);
        }
        if self.match_next(vec![TokenType::For]) {
            return self.for_statement(imperia);
        }
        if self.match_next(vec![TokenType::While]) {
            return self.while_statement(imperia);
        }
        if self.match_next(vec![TokenType::Do]) {
            return self.do_statement(imperia);
        }
        if self.match_next(vec![TokenType::Try]) {
            return self.try_statement(imperia);
        }
        if self.check(TokenType::Return) {
            return self.return_statement(imperia);
        }
        if self.match_next(vec![TokenType::Continue]) {
            let keyword = self.previous();
            return self.continue_statement(keyword, imperia);
        }
        if self.match_next(vec![TokenType::Break]) {
            let keyword = self.previous();
            return self.break_statement(keyword, imperia);
        }
        if self.check(TokenType::Raise) {
            return self.raise_statement(imperia);
        }
        if self.starts_global() {
            return self.globals(imperia);
        }
        let expression = Arc::new(self.expression(imperia)?);
        if self.check_many(vec![
            TokenType::Equal,
            TokenType::PlusEqual,
            TokenType::MinusEqual,
            TokenType::StarEqual,
            TokenType::SlashEqual,
            TokenType::PercentEqual,
            TokenType::GreaterGreaterEqual,
            TokenType::LesserLesserEqual,
            TokenType::PipeEqual,
            TokenType::CaretEqual,
            TokenType::AmpersandEqual,
            TokenType::StarStarEqual,
        ]) {
            return self.assignment_statement(expression, imperia);
        }
        self.expression_statement(expression, imperia)
    }

    fn starts_global(&self) -> bool {
        match self.peek().token_type() {
            TokenType::Public
            | TokenType::Private
            | TokenType::Invoke
            | TokenType::Class
            | TokenType::Trait
            | TokenType::Struct
            | TokenType::Enum
            | TokenType::Alias
            | TokenType::Const
            | TokenType::Pure
            | TokenType::Impure => true,
            TokenType::Func => self.tokens.get(self.current + 1)
                .is_some_and(|token| token.token_type() != TokenType::Pipe),
            _ => false,
        }
    }

    fn globals(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let visibility_modifier = if self.match_next(vec![TokenType::Public, TokenType::Private]) {
            Some(self.previous())
        } else {
            None
        };

        match self.peek().token_type() {
            TokenType::Invoke => {
                self.consume(imperia, TokenType::Invoke, "Expect Invoke keyword in Invokation statement.")?;
                let path = self.path(imperia)?;
                let alias = if self.match_next(vec![TokenType::As]) {
                    Some(self.consume(
                        imperia,
                        TokenType::Identifier,
                        "Expect alias name for Invokation after As keyword.",
                    )?)
                } else {
                    None
                };
                self.consume(
                    imperia,
                    TokenType::Semicolon,
                    "Expect ';' after Invokation.",
                )?;
                Ok(Statement::Invoke(Invoke { path, alias }))
            }
            TokenType::Func => self.function_declaration(visibility_modifier, None, imperia),
            TokenType::Pure | TokenType::Impure => {
                let purity = self.advance();
                self.function_declaration(visibility_modifier, Some(purity), imperia)
            }
            TokenType::Class => {
                self.consume(imperia, TokenType::Class, "Expect Class keyword in Class declaration.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Class declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(imperia)?
                } else {
                    vec![]
                };
                let inherits = if self.match_next(vec![TokenType::Colon]) {
                    let mut datatypes = vec![];
                    loop {
                        datatypes.push(self.datatype(imperia)?);
                        if !self.match_next(vec![TokenType::Comma]) {
                            break;
                        }
                    }
                    datatypes
                } else {
                    vec![]
                };
                self.consume(
                    imperia,
                    TokenType::LeftParen,
                    "Expect '(' before field declaration.",
                )?;
                let fields = self.field_declaration(imperia)?;
                self.consume(
                    imperia,
                    TokenType::RightParen,
                    "Expect ')' after field declaration.",
                )?;
                self.consume(
                    imperia,
                    TokenType::LeftBrace,
                    "Expect '{' before method declaration.",
                )?;
                let mut methods = vec![];
                while self.check(TokenType::Private)
                    || self.check(TokenType::Public)
                    || self.check(TokenType::Func)
                    || self.check(TokenType::Pure)
                    || self.check(TokenType::Impure)
                {
                    methods.push(self.method_declaration(imperia)?)
                }
                self.consume(
                    imperia,
                    TokenType::RightBrace,
                    "Expect '}' after method declaration.",
                )?;
                Ok(Statement::Class(Class {
                    visibility: visibility_modifier,
                    name,
                    generics,
                    supertypes: inherits,
                    fields,
                    methods,
                }))
            }
            TokenType::Trait => {
                self.consume(imperia, TokenType::Trait, "Expect Trait keyword in Trait declaration.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Trait declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(imperia)?
                } else {
                    vec![]
                };
                let inherits = if self.match_next(vec![TokenType::Colon]) {
                    let mut datatypes = vec![];
                    loop {
                        datatypes.push(self.datatype(imperia)?);
                        if !self.match_next(vec![TokenType::Comma]) {
                            break;
                        }
                    }
                    datatypes
                } else {
                    vec![]
                };
                self.consume(
                    imperia,
                    TokenType::LeftBrace,
                    "Expect '{' before method declaration.",
                )?;
                let mut methods = vec![];
                while self.check(TokenType::Private)
                    || self.check(TokenType::Public)
                    || self.check(TokenType::Func)
                    || self.check(TokenType::Pure)
                    || self.check(TokenType::Impure)
                {
                    methods.push(self.trait_member(imperia)?);
                }
                self.consume(
                    imperia,
                    TokenType::RightBrace,
                    "Expect '}' after method declaration.",
                )?;
                Ok(Statement::Trait(Trait {
                    visibility: visibility_modifier,
                    name,
                    generics,
                    supertypes: inherits,
                    methods,
                }))
            }
            TokenType::Struct => {
                self.consume(imperia, TokenType::Struct, "Expect Struct keyword in Struct declaration.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Struct declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(imperia)?
                } else {
                    vec![]
                };
                self.consume(
                    imperia,
                    TokenType::LeftBrace,
                    "Expect '{' before method declaration.",
                )?;
                let fields = self.field_declaration(imperia)?;
                self.consume(
                    imperia,
                    TokenType::RightBrace,
                    "Expect '}' after method declaration.",
                )?;
                Ok(Statement::Struct(Struct {
                    visibility: visibility_modifier,
                    name,
                    generics,
                    fields,
                }))
            }
            TokenType::Enum => {
                self.consume(imperia, TokenType::Enum, "Expect Invoke keyword in Enum declaration.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Enum declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(imperia)?
                } else {
                    vec![]
                };
                self.consume(
                    imperia,
                    TokenType::LeftBrace,
                    "Expect '{' before enum variants.",
                )?;
                let mut variants = vec![];
                loop {
                    variants.push(self.enum_variant(imperia)?);
                    if !self.match_next(vec![TokenType::Comma]) {
                        break;
                    }
                }
                self.consume(
                    imperia,
                    TokenType::RightBrace,
                    "Expect '}' after enum variants.",
                )?;
                Ok(Statement::Enum(Enum {
                    visibility: visibility_modifier,
                    name,
                    generics,
                    variants,
                }))
            }
            TokenType::Alias => {
                self.consume(imperia, TokenType::Alias, "Expect Alias keyword in Alias statement.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Alias declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(imperia)?
                } else {
                    vec![]
                };
                self.consume(
                    imperia,
                    TokenType::Equal,
                    "Expect '=' before Alias initialization.",
                )?;
                let datatype = self.datatype(imperia)?;
                self.consume(
                    imperia,
                    TokenType::Semicolon,
                    "Expect ';' after Alias statement.",
                )?;
                Ok(Statement::Alias(Alias {
                    visibility: visibility_modifier,
                    name,
                    generics,
                    datatype,
                }))
            }
            TokenType::Const => {
                self.consume(imperia, TokenType::Const, "Expect Const keyword in Constant declaration.")?;
                let name = self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier after Constant declaration.",
                )?;
                self.consume(imperia, TokenType::Colon, "Expect ':' before datatype.")?;
                let datatype = self.datatype(imperia)?;
                self.consume(
                    imperia,
                    TokenType::Equal,
                    "Expect '=' before Constant initialization.",
                )?;
                let value = Arc::new(self.ternary_expression(imperia)?);
                self.consume(
                    imperia,
                    TokenType::Semicolon,
                    "Expect ';' after Constant initialization statement.",
                )?;
                Ok(Statement::Const(Const {
                    visibility: visibility_modifier,
                    name,
                    datatype,
                    value,
                }))
            }
            _ => Err(Self::error(
                imperia,
                self.previous(),
                "Expect global statement.",
            )),
        }
    }

    fn enum_variant(&mut self, imperia: &mut Imperia) -> Result<EnumVariant, ParseError> {
        let name = self.consume(
            imperia,
            TokenType::Identifier,
            "Expect identifier after Variant declaration.",
        )?;
        return Ok(match self.peek().token_type() {
            TokenType::Colon => {
                self.consume(imperia, TokenType::Colon, "Expect ':' before datatype.")?;
                let datatype = self.datatype(imperia)?;
                EnumVariant {
                    name,
                    fields: vec![datatype],
                }
            }
            TokenType::LeftParen => {
                self.consume(
                    imperia,
                    TokenType::LeftParen,
                    "Expect '(' before datatype(s).",
                )?;
                let mut datatypes = vec![];
                loop {
                    datatypes.push(self.datatype(imperia)?);
                    if !self.match_next(vec![TokenType::Comma]) {
                        break;
                    }
                }
                self.consume(
                    imperia,
                    TokenType::RightParen,
                    "Expect ')' after datatype(s).",
                )?;
                EnumVariant {
                    name,
                    fields: datatypes,
                }
            }
            _ => EnumVariant {
                name,
                fields: vec![],
            },
        });
    }

    fn field_declaration(&mut self, imperia: &mut Imperia) -> Result<Vec<Field>, ParseError> {
        let mut fields = vec![];
        loop {
            let visibility_modifier =
                if self.match_next(vec![TokenType::Public, TokenType::Private]) {
                    Some(self.previous())
                } else {
                    None
                };
            if !self.check(TokenType::Identifier) {break;}
            let name = self.consume(
                imperia,
                TokenType::Identifier,
                "Expect identifier after Field declaration.",
            )?;
            self.consume(imperia, TokenType::Colon, "Expect ':' before datatype.")?;
            let datatype = self.datatype(imperia)?;
            fields.push(Field {
                visibility: visibility_modifier,
                name,
                datatype,
            });
            if !self.match_next(vec![TokenType::Comma]) {
                break;
            }
        }
        Ok(fields)
    }

    fn method_declaration(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let visibility = if self.match_next(vec![TokenType::Public, TokenType::Private]) {
            Some(self.previous())
        } else {
            None
        };
        let purity = if self.match_next(vec![TokenType::Pure, TokenType::Impure]) {
            Some(self.previous())
        } else {
            None
        };
        self.function_declaration(visibility, purity, imperia)
    }

    fn trait_member(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let visibility = if self.match_next(vec![TokenType::Public, TokenType::Private]) {
            Some(self.previous())
        } else {
            None
        };
        let purity = if self.match_next(vec![TokenType::Pure, TokenType::Impure]) {
            Some(self.previous())
        } else {
            None
        };
        let (name, generics, params, return_type) = self.parse_function_head(imperia)?;
        if self.match_next(vec![TokenType::Semicolon]) {
            Ok(Statement::FunctionSig(FunctionSig {
                visibility,
                purity,
                name,
                generics,
                params,
                return_type,
            }))
        } else {
            let body = self.block_statement(imperia)?;
            Ok(Statement::Function(Function {
                visibility,
                purity,
                name,
                generics,
                params,
                return_type,
                body: Box::new(body),
            }))
        }
    }

    fn function_declaration(&mut self, visibility: Option<Token>, purity: Option<Token>, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let (name, generics, params, return_type) = self.parse_function_head(imperia)?;
        let body = self.block_statement(imperia)?;
        Ok(Statement::Function(Function {
            visibility,
            purity,
            name,
            generics,
            params,
            return_type,
            body: Box::new(body),
        }))
    }

    fn parse_function_head(&mut self, imperia: &mut Imperia) -> Result<(Token, Vec<GenericParam>, Vec<Param>, Option<DataType>), ParseError> {
        self.consume(imperia, TokenType::Func, "Expect keyword Func during Function declaration.")?;
        let name = self.consume(
            imperia,
            TokenType::Identifier,
            "Expect identifier after Function declaration.",
        )?;
        let generics = if self.check(TokenType::Lesser) {
            self.generic_params(imperia)?
        } else {
            vec![]
        };
        self.consume(
            imperia,
            TokenType::LeftParen,
            "Expect '(' before parameters.",
        )?;
        let mut parameters = vec![];
        while self.match_next(vec![TokenType::SelfTerm, TokenType::Identifier]) {
            let param_name = self.previous();
            if param_name.token_type() == TokenType::SelfTerm {
                parameters.push(Param {
                    name: param_name,
                    datatype: DataType::SelfType(self.previous()),
                });
                if !self.check(TokenType::RightParen) {
                    self.consume(imperia, TokenType::Comma, "Expect ',' between parameters.")?;
                }
                continue;
            }
            self.consume(
                imperia,
                TokenType::Colon,
                "Expect ':' after parameter name.",
            )?;
            let datatype = self.datatype(imperia)?;
            parameters.push(Param {
                name: param_name,
                datatype,
            });
            if !self.check(TokenType::RightParen) {
                self.consume(imperia, TokenType::Comma, "Expect ',' between parameters.")?;
            }
        }
        self.consume(
            imperia,
            TokenType::RightParen,
            "Expect ')' after parameters.",
        )?;
        let return_datatype = if self.match_next(vec![TokenType::Colon]) {
            Some(self.datatype(imperia)?)
        } else {
            None
        };
        Ok((name, generics, parameters, return_datatype))
    }

    fn generic_param(&mut self, imperia: &mut Imperia) -> Result<GenericParam, ParseError> {
        let name = self.consume(
            imperia,
            TokenType::Identifier,
            "Expect generic parameter identifier.",
        )?;
        let mut bounds = vec![];
        if self.match_next(vec![TokenType::Colon]) {
            loop {
                bounds.push(self.path(imperia)?);
                if !self.match_next(vec![TokenType::Plus]) {
                    break;
                }
            }
        }
        Ok(GenericParam { name, bounds })
    }

    fn generic_params(&mut self, imperia: &mut Imperia) -> Result<Vec<GenericParam>, ParseError> {
        self.consume(
            imperia,
            TokenType::Lesser,
            "Expect '<' before Generic parameters.",
        )?;
        let mut generics = vec![];
        loop {
            generics.push(self.generic_param(imperia)?);
            if !self.match_next(vec![TokenType::Comma]) {
                break;
            }
        }
        self.consume(
            imperia,
            TokenType::Greater,
            "Expect '>' after Generic parameters.",
        )?;
        Ok(generics)
    }

    fn consume_angle_close(&mut self, imperia: &mut Imperia, message: &str) -> Result<Token, ParseError> {
        if self.check(TokenType::Greater) {
            self.advance();
            return Ok(self.previous());
        }
        if self.check(TokenType::GreaterGreater) {
            let line = self.peek().line();
            let token = Token::new(TokenType::Greater, ">".to_string(), None, line);
            self.tokens[self.current] = token.clone();
            return Ok(token);
        }
        Err(Self::error(imperia, self.peek(), message))
    }

    fn path(&mut self, imperia: &mut Imperia) -> Result<Path, ParseError> {
        let mut path = Path {
            segments: vec![self.consume(imperia, TokenType::Identifier, "Expect identifier.")?],
        };
        while self.match_next(vec![TokenType::Dot]) {
            path.segments.push(self.consume(
                imperia,
                TokenType::Identifier,
                "Expect identifier in path segments.",
            )?);
        }
        Ok(path)
    }

    fn expression_statement(&mut self, expression: Arc<Expression>, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(
            imperia,
            TokenType::Semicolon,
            "Expect ';' after expression.",
        )?;
        Ok(Statement::Expr(ExprStatement { expression }))
    }

    fn assignment_statement(&mut self, expression: Arc<Expression>, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let operator = if self.match_next(vec![
            TokenType::Equal,
            TokenType::PlusEqual,
            TokenType::MinusEqual,
            TokenType::StarEqual,
            TokenType::SlashEqual,
            TokenType::PercentEqual,
            TokenType::GreaterGreaterEqual,
            TokenType::LesserLesserEqual,
            TokenType::PipeEqual,
            TokenType::CaretEqual,
            TokenType::AmpersandEqual,
            TokenType::StarStarEqual,
        ]) {
            self.previous()
        } else {
            return Err(Self::error(
                imperia,
                self.previous(),
                "Expect assignment operator.",
            ));
        };
        let value = Arc::new(self.ternary_expression(imperia)?);
        self.consume(
            imperia,
            TokenType::Semicolon,
            "Expect ';' after expression.",
        )?;
        Ok(Statement::Assign(Assign {
            target: expression,
            operator,
            value,
        }))
    }

    fn block_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(imperia, TokenType::LeftBrace, "Expect '{' before block.")?;
        let mut statements = vec![];
        let mut trailing_expr = None;
        while !self.check(TokenType::RightBrace) && !self.is_at_end() {
            let previous_current = self.current;
            let previous_error = imperia.had_error;
            if self.can_start_expression() {
                if let Ok(expr) = self.expression(imperia) {
                    if self.check(TokenType::RightBrace) {
                        trailing_expr = Some(Arc::new(expr));
                        break;
                    } else {
                        self.current = previous_current;
                        imperia.had_error = previous_error;
                    }
                } else {
                    self.current = previous_current;
                    imperia.had_error = previous_error;
                }
            }
            statements.push(self.statement(imperia)?);
        }

        self.consume(imperia, TokenType::RightBrace, "Expect '}' after block.")?;
        Ok(Statement::Block(Block {
            statements,
            trailing_expr,
        }))
    }

    fn let_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let identifier = self.consume(
            imperia,
            TokenType::Identifier,
            "Expect identifier for variable declaration.",
        )?;
        let mut datatype = None;
        if self.check(TokenType::Colon) {
            self.consume(
                imperia,
                TokenType::Colon,
                "Expect ':' after variable declaration.",
            )?;
            datatype = Some(self.datatype(imperia)?);
            if self.check(TokenType::Semicolon) {
                self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
                return Ok(Statement::Let(Let {
                    name: identifier,
                    datatype,
                    initializer: None,
                }));
            }
        }
        let initializer = Arc::new(self.assignment(imperia)?);
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
        Ok(Statement::Let(Let {
            name: identifier,
            datatype,
            initializer: Some(initializer),
        }))
    }

    fn assignment(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        if self.match_next(vec![
            TokenType::Equal,
            TokenType::PlusEqual,
            TokenType::MinusEqual,
            TokenType::StarEqual,
            TokenType::SlashEqual,
            TokenType::PercentEqual,
            TokenType::GreaterGreaterEqual,
            TokenType::LesserLesserEqual,
            TokenType::PipeEqual,
            TokenType::CaretEqual,
            TokenType::AmpersandEqual,
            TokenType::StarStarEqual,
        ]) {
            return self.ternary_expression(imperia);
        }
        Err(Self::error(
            imperia,
            self.previous(),
            "Expect assignment operator during initialization.",
        ))
    }

    fn proclaim_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let value = Arc::new(self.expression(imperia)?);
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after value.")?;
        Ok(Statement::Proclaim(Proclaim { expression: value }))
    }

    fn if_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(
            imperia,
            TokenType::LeftParen,
            "Expect '(' before If condition.",
        )?;
        let predicate = Arc::new(self.expression(imperia)?);
        self.consume(
            imperia,
            TokenType::RightParen,
            "Expect ')' after If condition.",
        )?;
        let then_block = self.block_statement(imperia)?;
        if self.check(TokenType::Else) {
            self.consume(imperia, TokenType::Else, "Expect Else after If statement.")?;
            let else_block = if self.check(TokenType::If) {
                self.if_statement(imperia)?
            } else {
                self.block_statement(imperia)?
            };
            Ok(Statement::If(If {
                condition: predicate,
                then_branch: Box::new(then_block),
                else_branch: Some(Box::new(else_block)),
            }))
        } else {
            Ok(Statement::If(If {
                condition: predicate,
                then_branch: Box::new(then_block),
                else_branch: None,
            }))
        }
    }

    fn case_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(
            imperia,
            TokenType::LeftParen,
            "Expect '(' before Case condition.",
        )?;
        let expression = Arc::new(self.expression(imperia)?);
        self.consume(
            imperia,
            TokenType::RightParen,
            "Expect ')' after Case condition.",
        )?;
        self.consume(
            imperia,
            TokenType::LeftBrace,
            "Expect '{' before Case block.",
        )?;
        let mut case_arms = vec![];
        loop {
            self.consume(
                imperia,
                TokenType::When,
                "Expect at least one pattern in Case statement.",
            )?;
            self.consume(
                imperia,
                TokenType::LeftParen,
                "Expect '(' before Case pattern.",
            )?;
            let pattern: Pattern = self.pattern(imperia)?;
            self.consume(
                imperia,
                TokenType::RightParen,
                "Expect ')' after Case pattern.",
            )?;
            self.consume(
                imperia,
                TokenType::Colon,
                "Expect ':' before Case pattern block.",
            )?;
            let body = self.block_statement(imperia)?;
            case_arms.push(CaseArm {
                pattern,
                body: Box::new(body),
            });

            if !self.check(TokenType::When) {
                break;
            }
        }

        let otherwise_block = if self.check(TokenType::Otherwise) {
            self.consume(
                imperia,
                TokenType::Otherwise,
                "Expect an Otherwise clause in Case statement.",
            )?;
            Some(Box::new(self.block_statement(imperia)?))
        } else {
            None
        };
        self.consume(
            imperia,
            TokenType::RightBrace,
            "Expect '}' after Case block.",
        )?;

        Ok(Statement::Case(Case {
            subject: expression,
            arms: case_arms,
            otherwise_branch: otherwise_block,
        }))
    }

    fn pattern(&mut self, imperia: &mut Imperia) -> Result<Pattern, ParseError> {
        match self.peek().token_type() {
            TokenType::Underscore => {
                self.advance();
                Ok(Pattern::Wildcard)
            }
            TokenType::Identifier => {
                let path = self.path(imperia)?;
                match self.peek().token_type() {
                    TokenType::LeftBrace => {
                        self.consume(imperia, TokenType::LeftBrace, "Expect '{' before struct pattern.")?;
                        let mut field_patterns = vec![];
                        if !self.check(TokenType::RightBrace) {
                            loop {
                                let identifier = self.consume(imperia, TokenType::Identifier, "Expect field name in struct pattern.")?;
                                let pattern = if self.match_next(vec![TokenType::Colon]) {
                                    Some(self.pattern(imperia)?)
                                } else {
                                    None
                                };
                                field_patterns.push(FieldPattern {
                                    name: identifier,
                                    pattern,
                                });
                                if !self.match_next(vec![TokenType::Comma]) {
                                    break;
                                }
                                if self.check(TokenType::RightBrace) {
                                    break;
                                }
                            }
                        }
                        self.consume(
                            imperia,
                            TokenType::RightBrace,
                            "Expect '}' in Struct Case pattern.",
                        )?;
                        Ok(Pattern::Struct(StructPattern {
                            name: path,
                            fields: field_patterns,
                        }))
                    }
                    TokenType::LeftParen => {
                        self.consume(imperia, TokenType::LeftParen, "Expect '(' before Tuple.")?;
                        let mut patterns = vec![];
                        loop {
                            patterns.push(self.pattern(imperia)?);
                            if self.match_next(vec![TokenType::RightParen]) {
                                break;
                            }
                            self.consume(
                                imperia,
                                TokenType::Comma,
                                "Expect ',' between tuple items.",
                            )?;
                        }
                        Ok(Pattern::TupleVariant(TupleVariantPattern {
                            name: path,
                            elements: patterns,
                        }))
                    }
                    _ => Ok(Pattern::Capture(CapturePattern { path })),
                }
            }
            TokenType::LeftParen => {
                self.consume(imperia, TokenType::LeftParen, "Expect '(' before Tuple.")?;
                let mut elements = vec![];
                elements.push(self.pattern(imperia)?);
                self.consume(
                    imperia,
                    TokenType::Comma,
                    "Expect at least one ',' after tuple pattern.",
                )?;
                if !self.match_next(vec![TokenType::RightParen]) {
                    elements.push(self.pattern(imperia)?);
                    while !self.match_next(vec![TokenType::RightParen]) {
                        self.consume(
                            imperia,
                            TokenType::Comma,
                            "Expect ',' between tuple pattern.",
                        )?;
                        elements.push(self.pattern(imperia)?);
                    }
                }
                Ok(Pattern::Tuple(TuplePattern { elements }))
            }
            TokenType::String
            | TokenType::Integer
            | TokenType::Float
            | TokenType::Char
            | TokenType::Null
            | TokenType::True
            | TokenType::False
            | TokenType::LeftBracket => Ok(Pattern::Literal(LiteralPattern {
                value: Arc::new(self.ternary_expression(imperia)?),
            })),
            _ => Err(Self::error(imperia, self.peek(), "Expect pattern.")),
        }
    }

    fn for_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let name = self.consume(
            imperia,
            TokenType::Identifier,
            "Expect identifier after For keyword.",
        )?;
        self.consume(imperia, TokenType::In, "Expect 'In' before iterable.")?;
        let previous_allow_struct = self.allow_struct;
        self.allow_struct = false;
        let iterable_result = self.expression(imperia);
        let range_end_result = if iterable_result.is_ok() && self.match_next(vec![TokenType::DotDot]) {
            Some(self.expression(imperia))
        } else {
            None
        };
        self.allow_struct = previous_allow_struct;
        let iterable = Arc::new(iterable_result?);
        let range_end = match range_end_result {
            Some(result) => Some(Arc::new(result?)),
            None => None,
        };
        let body = self.block_statement(imperia)?;
        Ok(Statement::For(For {
            name,
            iterable,
            range_end,
            body: Box::new(body),
        }))
    }

    fn while_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(
            imperia,
            TokenType::LeftParen,
            "Expect '(' before While condition.",
        )?;
        let predicate = Arc::new(self.expression(imperia)?);
        self.consume(
            imperia,
            TokenType::RightParen,
            "Expect ')' after While condition.",
        )?;
        let body = self.block_statement(imperia)?;
        Ok(Statement::While(While {
            condition: predicate,
            body: Box::new(body),
        }))
    }

    fn do_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let body = self.block_statement(imperia)?;
        self.consume(
            imperia,
            TokenType::While,
            "Expect 'While' after Do block statement.",
        )?;
        self.consume(
            imperia,
            TokenType::LeftParen,
            "Expect '(' before While condition.",
        )?;
        let predicate = Arc::new(self.expression(imperia)?);
        self.consume(
            imperia,
            TokenType::RightParen,
            "Expect ')' after While condition.",
        )?;
        self.consume(
            imperia,
            TokenType::Semicolon,
            "Expect ';' after While condition.",
        )?;
        Ok(Statement::DoWhile(DoWhile {
            condition: predicate,
            body: Box::new(body),
        }))
    }

    fn try_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let body = self.block_statement(imperia)?;
        let mut catch_clauses = vec![];
        loop {
            self.consume(imperia, TokenType::Catch, "Expect 'Catch' after Try block.")?;
            let identifier = self.consume(
                imperia,
                TokenType::Identifier,
                "Expect identifier after Catch.",
            )?;
            self.consume(
                imperia,
                TokenType::Colon,
                "Expect ':' before Error datatype.",
            )?;
            let datatype = self.datatype(imperia)?;
            let body = self.block_statement(imperia)?;
            catch_clauses.push(CatchClause {
                name: identifier,
                datatype,
                body: Box::new(body),
            });

            if !self.check(TokenType::Catch) {
                break;
            }
        }
        Ok(Statement::Try(Try {
            block: Box::new(body),
            catches: catch_clauses,
        }))
    }

    fn return_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let keyword = self.advance();
        let mut return_value = None;
        if !self.check(TokenType::Semicolon) {
            return_value = Some(Arc::new(self.expression(imperia)?))
        }
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
        Ok(Statement::Return(Return {
            keyword,
            value: return_value,
        }))
    }

    fn continue_statement(&mut self, keyword: Token, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
        Ok(Statement::Continue(keyword))
    }

    fn break_statement(&mut self, keyword: Token, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
        Ok(Statement::Break(keyword))
    }

    fn raise_statement(&mut self, imperia: &mut Imperia) -> Result<Statement, ParseError> {
        let keyword = self.consume(imperia, TokenType::Raise, "Expect Raise keyword.")?;
        let raise_error = Arc::new(self.expression(imperia)?);
        self.consume(imperia, TokenType::Semicolon, "Expect ';' after statement.")?;
        Ok(Statement::Raise(Raise {
            keyword,
            expression: raise_error,
        }))
    }

    fn comma_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.cast_expression(imperia)?;
        while self.match_next(vec![TokenType::Comma]) {
            let right = Arc::new(self.cast_expression(imperia)?);
            expression = Expression::Comma(CommaExpr {
                expressions: vec![Arc::new(expression), right],
            });
        }
        Ok(expression)
    }

    fn cast_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.ternary_expression(imperia)?;
        while self.match_next(vec![TokenType::As]) {
            let as_operator = self.previous();
            let datatype = self.datatype(imperia)?;
            expression = Expression::Cast(CastExpr {
                expression: Arc::new(expression),
                as_operator,
                datatype,
            })
        }
        Ok(expression)
    }

    fn datatype(&mut self, imperia: &mut Imperia) -> Result<DataType, ParseError> {
        Ok(match self.peek().token_type() {
            _ if self.match_next(vec![TokenType::Str]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Str),
            _ if self.match_next(vec![TokenType::CharTerm]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Char),
            _ if self.match_next(vec![TokenType::Bool]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Bool),
            _ if self.match_next(vec![TokenType::Int]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Int),
            _ if self.match_next(vec![TokenType::Int64]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Int64),
            _ if self.match_next(vec![TokenType::FloatTerm]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Float),
            _ if self.match_next(vec![TokenType::Float64]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Float64),
            _ if self.match_next(vec![TokenType::Void]) => DataType::Primitive(self.previous(), crate::datatype::PrimitiveDataType::Void),
            _ if self.match_next(vec![TokenType::SelfTerm]) => DataType::SelfType(self.previous()),
            TokenType::LeftBracket => {
                let bracket = self.consume(
                    imperia,
                    TokenType::LeftBracket,
                    "Expect '[' for Array type.",
                )?;
                let datatype = self.datatype(imperia)?;
                self.consume(
                    imperia,
                    TokenType::RightBracket,
                    "Expect ']' for Array type.",
                )?;
                DataType::Array(bracket, Box::new(datatype))
            }
            TokenType::LeftParen => {
                let paren = self.consume(imperia, TokenType::LeftParen, "Expect '(' for Tuple type.")?;
                let mut datatypes: Vec<DataType> = vec![self.datatype(imperia)?];
                self.consume(
                    imperia,
                    TokenType::Comma,
                    "Expect at least one ',' after Tuple datatype.",
                )?;
                if !self.check(TokenType::RightParen) {
                    datatypes.push(self.datatype(imperia)?);
                    while !self.check(TokenType::RightParen) {
                        self.consume(
                            imperia,
                            TokenType::Comma,
                            "Expect ',' after Tuple datatype.",
                        )?;
                        datatypes.push(self.datatype(imperia)?);
                    }
                }
                self.consume(imperia, TokenType::RightParen, "Expect ')' for Tuple type.")?;

                DataType::Tuple(paren, datatypes)
            }
            TokenType::Func => {
                let func = self.consume(imperia, TokenType::Func, "Expect 'Func' for Function type.")?;
                self.consume(
                    imperia,
                    TokenType::LeftParen,
                    "Expect '(' for Function type.",
                )?;
                let mut datatypes = vec![];
                while !self.match_next(vec![TokenType::RightParen]) {
                    datatypes.push(self.datatype(imperia)?);
                    if !self.check(TokenType::RightParen) {
                        self.consume(imperia, TokenType::Comma, "Expect ',' between parameters.")?;
                    }
                }
                let mut return_type = None;
                if self.match_next(vec![TokenType::Colon]) {
                    return_type = Some(Box::new(self.datatype(imperia)?));
                }
                DataType::Function(func, datatypes, return_type)
            }

            TokenType::Identifier => {
                self.consume(
                    imperia,
                    TokenType::Identifier,
                    "Expect identifier for named type.",
                )?;
                let mut path: Path = Path {
                    segments: vec![self.previous()],
                };
                while self.match_next(vec![TokenType::Dot]) {
                    self.consume(
                        imperia,
                        TokenType::Identifier,
                        "Expect identifier for path.",
                    )?;
                    path.segments.push(self.previous());
                }
                let mut generics = vec![];
                if self.match_next(vec![TokenType::Lesser]) {
                    generics.push(self.datatype(imperia)?);
                    while self.match_next(vec![TokenType::Comma]) {
                        generics.push(self.datatype(imperia)?);
                    }
                    self.consume_angle_close(
                        imperia,
                        "Expect '>' after generic parameters.",
                    )?;
                }

                DataType::Named(path.segments[0].clone(), path, generics)
            }
            _ => {
                return Err(Self::error(
                    imperia,
                    self.peek(),
                    "No such datatype exists.",
                ));
            }
        })
    }

    fn ternary_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let expression = self.or_expression(imperia)?;

        if self.match_next(vec![TokenType::Question]) {
            let conditional_operator = self.previous();
            let true_expr = self.or_expression(imperia)?;
            let else_operator = self.consume(imperia, TokenType::Colon, "Expect ':' in ternary expression.")?;
            let false_expr = self.ternary_expression(imperia)?;
            return Ok(Expression::Ternary(TernaryExpr {
                predicate: Arc::new(expression),
                conditional_operator,
                true_expr: Arc::new(true_expr),
                else_operator,
                false_expr: Arc::new(false_expr),
            }));
        }

        Ok(expression)
    }

    fn or_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.and_expression(imperia)?;
        while self.match_next(vec![TokenType::Or]) {
            let operator = self.previous();
            let right = self.and_expression(imperia)?;
            expression = Expression::Logical(LogicalExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }
        Ok(expression)
    }

    fn and_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.bitor_expression(imperia)?;
        while self.match_next(vec![TokenType::And]) {
            let operator = self.previous();
            let right = self.bitor_expression(imperia)?;
            expression = Expression::Logical(LogicalExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitor_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.bitxor_expression(imperia)?;
        while self.match_next(vec![TokenType::Pipe]) {
            let operator = self.previous();
            let right = self.bitxor_expression(imperia)?;
            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitxor_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.bitand_expression(imperia)?;
        while self.match_next(vec![TokenType::Caret]) {
            let operator = self.previous();
            let right = self.bitand_expression(imperia)?;
            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitand_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.equality_expression(imperia)?;
        while self.match_next(vec![TokenType::Ampersand]) {
            let operator = self.previous();
            let right = self.equality_expression(imperia)?;
            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }
        Ok(expression)
    }

    fn equality_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.comparison_expression(imperia)?;

        while self.match_next(vec![TokenType::EqualEqual, TokenType::BangEqual]) {
            let operator = self.previous();
            let right = self.comparison_expression(imperia)?;

            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }

        Ok(expression)
    }

    fn comparison_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.shift_expression(imperia)?;

        while self.match_next(vec![
            TokenType::Lesser,
            TokenType::LesserEqual,
            TokenType::Greater,
            TokenType::GreaterEqual,
        ]) {
            let operator = self.previous();
            let right = self.shift_expression(imperia)?;

            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }

        Ok(expression)
    }

    fn shift_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.additive_expression(imperia)?;

        while self.match_next(vec![TokenType::LesserLesser, TokenType::GreaterGreater]) {
            let operator = self.previous();
            let right = self.additive_expression(imperia)?;

            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }

        Ok(expression)
    }

    fn additive_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.multiplicative_expression(imperia)?;

        while self.match_next(vec![TokenType::Plus, TokenType::Minus]) {
            let operator = self.previous();
            let right = self.multiplicative_expression(imperia)?;

            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }

        Ok(expression)
    }

    fn multiplicative_expression(
        &mut self,
        imperia: &mut Imperia,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.exponent_expression(imperia)?;

        while self.match_next(vec![TokenType::Star, TokenType::Slash, TokenType::Percent]) {
            let operator = self.previous();
            let right = self.exponent_expression(imperia)?;

            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            })
        }

        Ok(expression)
    }
    
    fn exponent_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.unary_expression(imperia)?;
        if self.match_next(vec![TokenType::StarStar]) {
            let operator = self.previous();
            let right = self.exponent_expression(imperia)?;
            expression = Expression::Binary(BinaryExpr {
                left: Arc::new(expression),
                operator,
                right: Arc::new(right),
            });
        }
        
        Ok(expression)
    }

    fn unary_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        if self.match_next(vec![TokenType::Bang, TokenType::Minus, TokenType::Not]) {
            let operator = self.previous();
            let right = self.unary_expression(imperia)?;
            return Ok(Expression::Unary(UnaryExpr {
                operator,
                right: Arc::new(right),
            }));
        }

        self.postfix_expression(imperia)
    }

    fn postfix_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        let mut expression = self.primary_expression(imperia)?;
        loop {
            match self.peek().token_type() {
                TokenType::Dot => {
                    self.match_next(vec![TokenType::Dot]);
                    self.consume(
                        imperia,
                        TokenType::Identifier,
                        "Expect member identifier after '.' get operator.",
                    )?;
                    let member = self.previous();
                    expression = Expression::Get(GetExpr {
                        object: Arc::new(expression),
                        name: member,
                    });
                }
                TokenType::LeftParen => {
                    let paren = self.consume(imperia, TokenType::LeftParen, "Expect '(' before arguments.")?;
                    let mut arguments = vec![];
                    if !self.check(TokenType::RightParen) {
                        arguments.push(Arc::new(self.ternary_expression(imperia)?));
                    }
                    while !self.match_next(vec![TokenType::RightParen]) {
                        self.consume(imperia, TokenType::Comma, "Expect ',' between arguments.")?;
                        arguments.push(Arc::new(self.ternary_expression(imperia)?));
                    }
                    expression = Expression::Call(CallExpr {
                        callee: Arc::new(expression),
                        paren,
                        arguments,
                    });
                }
                TokenType::LeftBracket => {
                    let bracket = self.consume(imperia, TokenType::LeftBracket, "Expect '[' before indexing.")?;
                    if self.match_next(vec![TokenType::DotDot]) {
                        if self.match_next(vec![TokenType::RightBracket]) {
                            expression = Expression::Slice(SliceExpr {
                                object: Arc::new(expression),
                                bracket,
                                start: None,
                                end: None,
                            });
                        } else {
                            let end = self.expression(imperia)?;
                            self.consume(imperia, TokenType::RightBracket, "Expect ']' after slice.")?;
                            expression = Expression::Slice(SliceExpr {
                                object: Arc::new(expression),
                                bracket,
                                start: None,
                                end: Some(Arc::new(end)),
                            });
                        }
                    } else {
                        let start = self.expression(imperia)?;
                        if self.match_next(vec![TokenType::RightBracket]) {
                            expression = Expression::Index(IndexExpr {
                                object: Arc::new(expression),
                                bracket,
                                index: Arc::new(start),
                            });
                        } else {
                            self.consume(imperia, TokenType::DotDot, "Expect '..' slice operator.")?;
                            if self.match_next(vec![TokenType::RightBracket]) {
                                expression = Expression::Slice(SliceExpr {
                                    object: Arc::new(expression),
                                    bracket,
                                    start: Some(Arc::new(start)),
                                    end: None,
                                });
                            } else {
                                let end = self.expression(imperia)?;
                                self.consume(imperia, TokenType::RightBracket, "Expect ']' after slice.")?;
                                expression = Expression::Slice(SliceExpr {
                                    object: Arc::new(expression),
                                    bracket,
                                    start: Some(Arc::new(start)),
                                    end: Some(Arc::new(end)),
                                });
                            }
                        }
                    }
                }
                _ => return Ok(expression),
            }
        }
    }

    fn primary_expression(&mut self, imperia: &mut Imperia) -> Result<Expression, ParseError> {
        if self.match_next(vec![TokenType::Identifier]) {
            let first = self.previous();
            let mut segments = vec![first.clone()];
            let mut lookahead = self.current;
            while self.tokens.get(lookahead).is_some_and(|t| t.token_type() == TokenType::Dot)
                && self.tokens.get(lookahead + 1).is_some_and(|t| t.token_type() == TokenType::Identifier)
            {
                segments.push(self.tokens[lookahead + 1].clone());
                lookahead += 2;
            }
            if self.allow_struct && self.tokens.get(lookahead).is_some_and(|t| t.token_type() == TokenType::LeftBrace) {
                self.current = lookahead;
                self.consume(imperia, TokenType::LeftBrace, "Expect '{' after struct identifier.")?;
                let mut fields = vec![];
                if !self.check(TokenType::RightBrace) {
                    loop {
                        let field_name = self.consume(imperia, TokenType::Identifier, "Expect field name.")?;
                        let value = if self.match_next(vec![TokenType::Colon]) {
                            Some(Arc::new(self.ternary_expression(imperia)?))
                        } else {
                            None
                        };
                        fields.push(FieldInit { name: field_name, value });
                        if !self.match_next(vec![TokenType::Comma]) {
                            break;
                        }
                        if self.check(TokenType::RightBrace) {
                            break;
                        }
                    }
                }
                self.consume(imperia, TokenType::RightBrace, "Expect '}' after struct fields.")?;
                return Ok(Expression::StructInit(StructInitExpr {
                    name: Path { segments },
                    fields,
                }));
            }
            return Ok(Expression::Variable(VariableExpr { name: first }));
        }

        if self.match_next(vec![TokenType::LeftParen]) {
            let expression = Arc::new(self.ternary_expression(imperia)?);
            if self.check(TokenType::RightParen) {
                self.consume(
                    imperia,
                    TokenType::RightParen,
                    "Expect ')' after expression.",
                )?;
                return Ok(Expression::Grouping(GroupingExpr {
                    expression: expression,
                }));
            }
            let mut tuple_items = vec![expression];
            self.consume(imperia, TokenType::Comma, "Expect ',' for Tuple literal.")?;
            if !self.check(TokenType::RightParen) {
                tuple_items.push(Arc::new(self.ternary_expression(imperia)?));
                while !self.check(TokenType::RightParen) {
                    self.consume(imperia, TokenType::Comma, "Expect ',' for Tuple literal.")?;
                    tuple_items.push(Arc::new(self.ternary_expression(imperia)?));
                }
            }
            self.consume(
                imperia,
                TokenType::RightParen,
                "Expect ')' after Tuple items.",
            )?;
            return Ok(Expression::Tuple(TupleExpr {
                elements: tuple_items,
            }));
        }

        if self.match_next(vec![TokenType::LeftBracket]) {
            let mut array_items = vec![];
            if !self.check(TokenType::RightBracket) {
                array_items.push(Arc::new(self.ternary_expression(imperia)?));
            }
            while !self.check(TokenType::RightBracket) {
                self.consume(imperia, TokenType::Comma, "Expect ',' between Array items.")?;
                array_items.push(Arc::new(self.ternary_expression(imperia)?));
            }
            self.consume(
                imperia,
                TokenType::RightBracket,
                "Expect ']' after Array items.",
            )?;
            return Ok(Expression::Array(ArrayExpr {
                elements: array_items,
            }));
        }

        if self.match_next(vec![
            TokenType::String,
            TokenType::Integer,
            TokenType::Float,
            TokenType::Char,
        ]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: self.previous().literal().clone(),
            }));
        }

        if self.match_next(vec![TokenType::SelfTerm]) {
            return Ok(Expression::Variable(VariableExpr { name: self.previous() }))
        }

        if self.match_next(vec![TokenType::Null]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Void),
            }));
        }

        if self.match_next(vec![TokenType::True]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Boolean(true)),
            }));
        }

        if self.match_next(vec![TokenType::False]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Boolean(false)),
            }));
        }

        if self.match_next(vec![TokenType::TemplateStart]) {
            let mut parts = vec![];
            loop {
                if self.match_next(vec![TokenType::TemplateText]) {
                    if let Some(crate::token::Object::String(text)) = self.previous().literal().clone() {
                        parts.push(InterpolationPart::Text(text));
                    }
                } else if self.match_next(vec![TokenType::InterpolationStart]) {
                    let expr = Arc::new(self.expression(imperia)?);
                    self.consume(imperia, TokenType::InterpolationEnd, "Expect '}' after interpolated expression.")?;
                    parts.push(InterpolationPart::Expression(expr));
                } else if self.match_next(vec![TokenType::TemplateEnd]) {
                    break;
                } else {
                    return Err(Self::error(imperia, self.peek(), "Unterminated interpolated string."));
                }
            }
            return Ok(Expression::Interpolated(InterpolatedExpr { parts }));
        }

        if self.match_next(vec![TokenType::Func]) {
            self.consume(
                imperia,
                TokenType::Pipe,
                "Expect opened '|' after Lambda function.",
            )?;
            let mut parameters = vec![];
            if !self.check(TokenType::Pipe) {
                loop {
                    if parameters.len() >= 255 {
                        return Err(Self::error(
                            imperia,
                            self.previous(),
                            "Argument count must be less than 256.",
                        ));
                    }
                    let name =
                        self.consume(imperia, TokenType::Identifier, "Expect parameter name.")?;
                    self.consume(
                        imperia,
                        TokenType::Colon,
                        "Expect ':' after parameter name.",
                    )?;
                    let datatype = self.datatype(imperia)?;
                    parameters.push(Param { name, datatype });
                    if !self.match_next(vec![TokenType::Comma]) {
                        break;
                    }
                }
            }
            self.consume(
                imperia,
                TokenType::Pipe,
                "Expect closed '|' after Lambda parameters.",
            )?;
            let datatype: Option<DataType> = if self.match_next(vec![TokenType::Colon]) {
                Some(self.datatype(imperia)?)
            } else {
                None
            };
            let body = if self.check(TokenType::LeftBrace) {
                self.block_statement(imperia)?
            } else {
                Statement::Expr(ExprStatement {
                    expression: Arc::new(self.ternary_expression(imperia)?),
                })
            };

            return Ok(Expression::Lambda(LambdaExpr {
                params: parameters,
                return_type: datatype,
                body: Box::new(body),
            }));
        }

        Err(Self::error(imperia, self.peek(), "Expect expression."))
    }

    fn can_start_expression(&self) -> bool {
        match self.peek().token_type() {
            TokenType::Identifier
            | TokenType::String
            | TokenType::TemplateStart
            | TokenType::Integer
            | TokenType::Float
            | TokenType::Char
            | TokenType::Null
            | TokenType::True
            | TokenType::False
            | TokenType::LeftParen
            | TokenType::LeftBracket
            | TokenType::SelfTerm
            | TokenType::Bang
            | TokenType::Minus
            | TokenType::Not => true,
            TokenType::Func => self
                .tokens
                .get(self.current + 1)
                .is_some_and(|token| token.token_type() == TokenType::Pipe),
            _ => false,
        }
    }

    fn match_next(&mut self, token_types: Vec<TokenType>) -> bool {
        for token_type in token_types {
            if self.check(token_type) {
                self.advance();
                return true;
            }
        }

        false
    }

    fn check(&self, token_type: TokenType) -> bool {
        if self.is_at_end() {
            return false;
        }
        self.peek().token_type() == token_type
    }

    fn check_many(&self, token_types: Vec<TokenType>) -> bool {
        if self.is_at_end() {
            return false;
        }
        token_types.contains(&self.peek().token_type())
    }

    fn advance(&mut self) -> Token {
        if !self.is_at_end() {
            self.current += 1
        }
        self.previous()
    }

    fn is_at_end(&self) -> bool {
        self.peek().token_type() == TokenType::EOF
    }

    fn peek(&self) -> Token {
        self.tokens.get(self.current).unwrap().clone()
    }

    fn previous(&self) -> Token {
        if self.current == 0 && self.tokens.is_empty() {return Token::new(TokenType::EOF, "".to_string(), None, 1)}
        if self.current == 0 {return self.tokens.get(0).unwrap().clone()}
        self.tokens.get(self.current - 1).unwrap().clone()
    }

    fn consume(
        &mut self,
        imperia: &mut Imperia,
        token_type: TokenType,
        message: &str,
    ) -> Result<Token, ParseError> {
        if self.check(token_type) {
            return Ok(self.advance());
        }
        Err(Self::error(imperia, self.peek(), message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn parse_source(source: &str) -> (Result<Vec<Statement>, ParseError>, bool) {
        let mut imperia = Imperia {
            is_repl: false,
            had_error: false,
            had_runtime_error: false,
            script_dir: None,
            sources: vec![],
        };
        let lexer = Lexer::new(source.chars().collect(), "<test>");
        let tokens = lexer.scan_tokens(&mut imperia);
        if imperia.had_error {
            return (Err(ParseError {}), true);
        }

        let mut parser = Parser::new(tokens);
        let result = parser.parse(&mut imperia);
        (result, imperia.had_error)
    }

    fn unwrap_parse(source: &str) -> Vec<Statement> {
        let (result, had_error) = parse_source(source);
        assert!(!had_error, "unexpected parser or lexer error for: {source}");
        result.expect("source should parse successfully")
    }

    fn function_body(statements: &[Statement]) -> &Block {
        let Statement::Function(function) = &statements[1] else {
            panic!("expected function declaration")
        };
        let Statement::Block(body) = function.body.as_ref() else {
            panic!("expected function body block")
        };
        body
    }

    #[test]
    fn parses_program_declaration_and_typed_let() {
        let statements = unwrap_parse("Program demo; Func main() { Let x: Int = 42; }");

        assert_eq!(statements.len(), 2);
        match &statements[0] {
            Statement::Program(name) => assert_eq!(name.lexeme(), "demo"),
            other => panic!("expected Program, got {other:?}"),
        }
        match &function_body(&statements).statements[0] {
            Statement::Let(declaration) => {
                assert_eq!(declaration.name.lexeme(), "x");
                assert!(matches!(declaration.datatype, Some(DataType::Primitive(_, _))));
                assert!(matches!(
                    declaration.initializer.as_deref(),
                    Some(Expression::Literal(LiteralExpr {
                        value: Some(crate::token::Object::Integer(42)),
                    }))
                ));
            }
            other => panic!("expected Let, got {other:?}"),
        }
    }

    #[test]
    fn parses_additive_expression_with_multiplication_precedence() {
        let statements = unwrap_parse("Program demo; Func main() { Let value = 1 + 2 * 3; }");
        let Statement::Let(declaration) = &function_body(&statements).statements[0] else {
            panic!("expected Let statement")
        };

        match declaration.initializer.as_deref().unwrap() {
            Expression::Binary(BinaryExpr { operator, right, .. }) => {
                assert_eq!(operator.token_type(), TokenType::Plus);
                assert!(matches!(right.as_ref(), Expression::Binary(BinaryExpr { operator, .. })
                    if operator.token_type() == TokenType::Star));
            }
            other => panic!("expected binary expression, got {other:?}"),
        }
    }

    #[test]
    fn parses_assignment_statement_and_operator() {
        let statements = unwrap_parse("Program demo; Func main() { total += 5; }");

        match &function_body(&statements).statements[0] {
            Statement::Assign(assign) => {
                assert_eq!(assign.operator.token_type(), TokenType::PlusEqual);
                assert!(matches!(assign.target.as_ref(), Expression::Variable(VariableExpr { name })
                    if name.lexeme() == "total"));
            }
            other => panic!("expected assignment, got {other:?}"),
        }
    }

    #[test]
    fn parses_function_parameters_and_trailing_expression() {
        let statements = unwrap_parse(
            "Program demo; Func add(a: Int, b: Int): Int { Let sum: Int = a + b; sum }",
        );

        match &statements[1] {
            Statement::Function(function) => {
                assert_eq!(function.name.lexeme(), "add");
                assert_eq!(function.params.len(), 2);
                assert!(matches!(function.return_type, Some(DataType::Primitive(_, _))));
                match function.body.as_ref() {
                    Statement::Block(block) => {
                        assert_eq!(block.statements.len(), 1);
                        assert!(matches!(block.trailing_expr.as_deref(), Some(Expression::Variable(_))));
                    }
                    other => panic!("expected function block, got {other:?}"),
                }
            }
            other => panic!("expected function, got {other:?}"),
        }
    }

    #[test]
    fn parses_if_else_and_nested_blocks() {
        let statements = unwrap_parse(
            "Program demo; Func main() { If (True) { Proclaim 1; } Else { Proclaim 2; } }",
        );

        match &function_body(&statements).statements[0] {
            Statement::If(if_statement) => {
                assert!(matches!(if_statement.condition.as_ref(), Expression::Literal(LiteralExpr {
                    value: Some(crate::token::Object::Boolean(true)),
                })));
                assert!(matches!(if_statement.then_branch.as_ref(), Statement::Block(_)));
                assert!(matches!(if_statement.else_branch.as_deref(), Some(Statement::Block(_))));
            }
            other => panic!("expected if statement, got {other:?}"),
        }
    }

    #[test]
    fn parses_calls_arrays_and_indexing() {
        let statements = unwrap_parse("Program demo; Func main() { foo([1, 2])[0]; }");

        match &function_body(&statements).statements[0] {
            Statement::Expr(expression) => match expression.expression.as_ref() {
                Expression::Index(index) => {
                    assert!(matches!(index.object.as_ref(), Expression::Call(CallExpr { arguments, .. })
                        if arguments.len() == 1));
                    assert!(matches!(index.index.as_ref(), Expression::Literal(LiteralExpr {
                        value: Some(crate::token::Object::Integer(0)),
                    })));
                }
                other => panic!("expected index expression, got {other:?}"),
            },
            other => panic!("expected expression statement, got {other:?}"),
        }
    }

    #[test]
    fn parses_case_with_wildcard_and_otherwise_patterns() {
        let statements = unwrap_parse(
            "Program demo; Func main() { Case (value) { When (_) : { 1 } Otherwise { 2 } } }",
        );

        match &function_body(&statements).statements[0] {
            Statement::Case(case_statement) => {
                assert_eq!(case_statement.arms.len(), 1);
                assert!(matches!(case_statement.arms[0].pattern, Pattern::Wildcard));
                assert!(case_statement.otherwise_branch.is_some());
            }
            other => panic!("expected case statement, got {other:?}"),
        }
    }

    #[test]
    fn parses_lambda_expression() {
        let statements = unwrap_parse(
            "Program demo; Func main() { Let double = Func |x: Int|: Int x * 2; }",
        );

        match &function_body(&statements).statements[0] {
            Statement::Let(declaration) => {
                assert!(matches!(declaration.initializer.as_deref(), Some(Expression::Lambda(LambdaExpr { params, return_type: Some(_), .. }))
                    if params.len() == 1));
            }
            other => panic!("expected let statement, got {other:?}"),
        }
    }

    #[test]
    fn rejects_missing_script_declaration() {
        let (result, had_error) = parse_source("Let x = 1;");
        assert!(result.is_err());
        assert!(had_error);
    }

    #[test]
    fn rejects_missing_semicolon_after_program() {
        let (result, had_error) = parse_source("Program demo");
        assert!(result.is_err());
        assert!(had_error);
    }
}