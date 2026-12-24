use std::cell::Cell;
use std::{rc::Rc, vec};

use crate::{
    datatype::{DataType, Path},
    diagnostics::Diagnostics,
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

type FunctionHead = (Token, Vec<GenericParam>, Vec<Param>, Option<DataType>);

/// A Parser, responsible for parsing tokens into an abstract syntax tree (AST) representation of statements and expressions.
pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
    allow_struct: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser {
            tokens,
            current: 0,
            allow_struct: true,
        }
    }

    pub fn parse(
        &mut self,
        diagnostics: &mut Diagnostics,
        is_repl: bool,
    ) -> Result<Vec<Statement>, ParseError> {
        let has_script_header = matches!(
            self.peek().token_type(),
            TokenType::Program | TokenType::Library
        );
        let mut statements = if is_repl && !has_script_header {
            vec![]
        } else {
            vec![self.script_declaration(diagnostics)?]
        };
        while !self.is_at_end() {
            statements.push(if is_repl {
                self.statement(diagnostics)?
            } else {
                self.globals(diagnostics)?
            });
        }

        Ok(statements)
    }

    fn script_declaration(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        match self.peek().token_type() {
            TokenType::Program => {
                self.consume(diagnostics, TokenType::Program, "Expect Program keyword.")?;
                let id = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect program identifier.",
                )?;
                self.consume(
                    diagnostics,
                    TokenType::Semicolon,
                    "Expect ';' after script declaration.",
                )?;
                Ok(Statement::Program(id))
            }
            TokenType::Library => {
                self.consume(diagnostics, TokenType::Library, "Expect Library keyword.")?;
                let id = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect library identifier.",
                )?;
                self.consume(
                    diagnostics,
                    TokenType::Semicolon,
                    "Expect ';' after script declaration.",
                )?;
                Ok(Statement::Library(id))
            }
            _ => Err(Self::error(
                diagnostics,
                self.previous(),
                "Expect script declaration.",
            )),
        }
    }

    fn error(diagnostics: &mut Diagnostics, token: &Token, message: &str) -> ParseError {
        diagnostics.token_error(token, message);
        ParseError::new(Some(token.clone()), message)
    }

    fn expression(&mut self, diagnostics: &mut Diagnostics) -> Result<Expression, ParseError> {
        self.comma_expression(diagnostics)
    }

    fn statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        
        if self.check(TokenType::LeftBrace) { return self.block_statement(diagnostics); }
        
        // Check for statement keywords and delegate to the corresponding parsing functions
        if self.match_next(&[TokenType::Let])      { return self.let_statement(diagnostics);      }
        if self.match_next(&[TokenType::Proclaim]) { return self.proclaim_statement(diagnostics); }
        if self.match_next(&[TokenType::If])       { return self.if_statement(diagnostics);       }
        if self.match_next(&[TokenType::Case])     { return self.case_statement(diagnostics);     }
        if self.match_next(&[TokenType::For])      { return self.for_statement(diagnostics);      }
        if self.match_next(&[TokenType::While])    { return self.while_statement(diagnostics);    }
        if self.match_next(&[TokenType::Do])       { return self.do_statement(diagnostics);       }
        if self.match_next(&[TokenType::Try])      { return self.try_statement(diagnostics);      }

        if self.check(TokenType::Return) { return self.return_statement(diagnostics); }

        if self.match_next(&[TokenType::Continue]) {
            let keyword = self.previous().clone();
            return self.continue_statement(&keyword, diagnostics);
        }
        if self.match_next(&[TokenType::Break]) {
            let keyword = self.previous().clone();
            return self.break_statement(&keyword, diagnostics);
        }
        
        if self.check(TokenType::Raise) { return self.raise_statement(diagnostics); }
        if self.starts_global() { return self.globals(diagnostics); }
        
        let expression = Rc::new(self.expression(diagnostics)?);
        if self.check_many(&[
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
            TokenType::StarStarEqual
        ]) {
            return self.assignment_statement(expression, diagnostics);
        }
        self.expression_statement(expression, diagnostics)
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
            TokenType::Func => self
                .tokens
                .get(self.current + 1)
                .is_some_and(|token| token.token_type() != TokenType::Pipe),
            _ => false,
        }
    }

    fn globals(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let visibility_modifier = if self.match_next(&[TokenType::Public, TokenType::Private]) {
            Some(self.previous().clone())
        } else {
            None
        };

        match self.peek().token_type() {
            TokenType::Invoke => {
                self.consume(
                    diagnostics,
                    TokenType::Invoke,
                    "Expect Invoke keyword in Invokation statement.",
                )?;
                let path = self.path(diagnostics)?;
                let alias = if self.match_next(&[TokenType::As]) {
                    Some(self.consume(
                        diagnostics,
                        TokenType::Identifier,
                        "Expect alias name for Invokation after As keyword.",
                    )?)
                } else {
                    None
                };
                self.consume(
                    diagnostics,
                    TokenType::Semicolon,
                    "Expect ';' after Invokation.",
                )?;
                Ok(Statement::Invoke(Invoke { path, alias, slot: Cell::new(None) }))
            }
            TokenType::Func => self.function_declaration(visibility_modifier, None, diagnostics),
            TokenType::Pure | TokenType::Impure => {
                let purity = self.advance();
                self.function_declaration(visibility_modifier, Some(purity), diagnostics)
            }
            TokenType::Class => {
                self.consume(
                    diagnostics,
                    TokenType::Class,
                    "Expect Class keyword in Class declaration.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Class declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(diagnostics)?
                } else {
                    vec![]
                };
                let inherits = if self.match_next(&[TokenType::Colon]) {
                    let mut datatypes = vec![];
                    loop {
                        datatypes.push(self.datatype(diagnostics)?);
                        if !self.match_next(&[TokenType::Comma]) {
                            break;
                        }
                        if self.check(TokenType::LeftParen) {
                            break;
                        }
                    }
                    datatypes
                } else {
                    vec![]
                };
                self.consume(
                    diagnostics,
                    TokenType::LeftParen,
                    "Expect '(' before field declaration.",
                )?;
                let fields = self.field_declaration(diagnostics)?;
                self.consume(
                    diagnostics,
                    TokenType::RightParen,
                    "Expect ')' after field declaration.",
                )?;
                self.consume(
                    diagnostics,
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
                    methods.push(self.method_declaration(diagnostics)?)
                }
                self.consume(
                    diagnostics,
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
                self.consume(
                    diagnostics,
                    TokenType::Trait,
                    "Expect Trait keyword in Trait declaration.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Trait declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(diagnostics)?
                } else {
                    vec![]
                };
                let inherits = if self.match_next(&[TokenType::Colon]) {
                    let mut datatypes = vec![];
                    loop {
                        datatypes.push(self.datatype(diagnostics)?);
                        if !self.match_next(&[TokenType::Comma]) {
                            break;
                        }
                        if self.check(TokenType::LeftBrace) {
                            break;
                        }
                    }
                    datatypes
                } else {
                    vec![]
                };
                self.consume(
                    diagnostics,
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
                    methods.push(self.trait_member(diagnostics)?);
                }
                self.consume(
                    diagnostics,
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
                self.consume(
                    diagnostics,
                    TokenType::Struct,
                    "Expect Struct keyword in Struct declaration.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Struct declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(diagnostics)?
                } else {
                    vec![]
                };
                self.consume(
                    diagnostics,
                    TokenType::LeftBrace,
                    "Expect '{' before method declaration.",
                )?;
                let fields = self.field_declaration(diagnostics)?;
                self.consume(
                    diagnostics,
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
                self.consume(
                    diagnostics,
                    TokenType::Enum,
                    "Expect Invoke keyword in Enum declaration.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Enum declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(diagnostics)?
                } else {
                    vec![]
                };
                self.consume(
                    diagnostics,
                    TokenType::LeftBrace,
                    "Expect '{' before enum variants.",
                )?;
                let mut variants = vec![];
                loop {
                    variants.push(self.enum_variant(diagnostics)?);
                    if !self.match_next(&[TokenType::Comma]) {
                        break;
                    }
                    if self.check(TokenType::RightBrace) {
                        break;
                    }
                }
                self.consume(
                    diagnostics,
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
                self.consume(
                    diagnostics,
                    TokenType::Alias,
                    "Expect Alias keyword in Alias statement.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Alias declaration.",
                )?;
                let generics = if self.check(TokenType::Lesser) {
                    self.generic_params(diagnostics)?
                } else {
                    vec![]
                };
                self.consume(
                    diagnostics,
                    TokenType::Equal,
                    "Expect '=' before Alias initialization.",
                )?;
                let datatype = self.datatype(diagnostics)?;
                self.consume(
                    diagnostics,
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
                self.consume(
                    diagnostics,
                    TokenType::Const,
                    "Expect Const keyword in Constant declaration.",
                )?;
                let name = self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier after Constant declaration.",
                )?;
                self.consume(diagnostics, TokenType::Colon, "Expect ':' before datatype.")?;
                let datatype = self.datatype(diagnostics)?;
                self.consume(
                    diagnostics,
                    TokenType::Equal,
                    "Expect '=' before Constant initialization.",
                )?;
                let value = Rc::new(self.ternary_expression(diagnostics)?);
                self.consume(
                    diagnostics,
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
                diagnostics,
                self.previous(),
                "Expect global statement.",
            )),
        }
    }

    fn enum_variant(&mut self, diagnostics: &mut Diagnostics) -> Result<EnumVariant, ParseError> {
        let name = self.consume(
            diagnostics,
            TokenType::Identifier,
            "Expect identifier after Variant declaration.",
        )?;
        Ok(match self.peek().token_type() {
            TokenType::Colon => {
                self.consume(diagnostics, TokenType::Colon, "Expect ':' before datatype.")?;
                let datatype = self.datatype(diagnostics)?;
                EnumVariant {
                    name,
                    fields: vec![datatype],
                }
            }
            TokenType::LeftParen => {
                self.consume(
                    diagnostics,
                    TokenType::LeftParen,
                    "Expect '(' before datatype(s).",
                )?;
                let mut datatypes = vec![];
                loop {
                    datatypes.push(self.datatype(diagnostics)?);
                    if !self.match_next(&[TokenType::Comma]) {
                        break;
                    }
                    if self.check(TokenType::RightParen) {
                        break;
                    }
                }
                self.consume(
                    diagnostics,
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
        })
    }

    fn field_declaration(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Vec<Field>, ParseError> {
        let mut fields = vec![];
        loop {
            let visibility_modifier = if self.match_next(&[TokenType::Public, TokenType::Private]) {
                Some(self.previous().clone())
            } else {
                None
            };
            if !self.check(TokenType::Identifier) {
                break;
            }
            let name = self.consume(
                diagnostics,
                TokenType::Identifier,
                "Expect identifier after Field declaration.",
            )?;
            self.consume(diagnostics, TokenType::Colon, "Expect ':' before datatype.")?;
            let datatype = self.datatype(diagnostics)?;
            fields.push(Field {
                visibility: visibility_modifier,
                name,
                datatype,
            });
            if !self.match_next(&[TokenType::Comma]) {
                break;
            }
        }
        Ok(fields)
    }

    fn method_declaration(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        let visibility = if self.match_next(&[TokenType::Public, TokenType::Private]) {
            Some(self.previous().clone())
        } else {
            None
        };
        let purity = if self.match_next(&[TokenType::Pure, TokenType::Impure]) {
            Some(self.previous().clone())
        } else {
            None
        };
        self.function_declaration(visibility, purity, diagnostics)
    }

    fn trait_member(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let visibility = if self.match_next(&[TokenType::Public, TokenType::Private]) {
            Some(self.previous().clone())
        } else {
            None
        };
        let purity = if self.match_next(&[TokenType::Pure, TokenType::Impure]) {
            Some(self.previous().clone())
        } else {
            None
        };
        let (name, generics, params, return_type) = self.parse_function_head(diagnostics)?;
        if self.match_next(&[TokenType::Semicolon]) {
            Ok(Statement::FunctionSig(FunctionSig {
                visibility,
                purity,
                name,
                generics,
                params,
                return_type,
            }))
        } else {
            let body = self.block_statement(diagnostics)?;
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

    fn function_declaration(
        &mut self,
        visibility: Option<Token>,
        purity: Option<Token>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        let (name, generics, params, return_type) = self.parse_function_head(diagnostics)?;
        let body = self.block_statement(diagnostics)?;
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

    fn parse_function_head(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<FunctionHead, ParseError> {
        self.consume(
            diagnostics,
            TokenType::Func,
            "Expect keyword Func during Function declaration.",
        )?;
        let name = self.consume(
            diagnostics,
            TokenType::Identifier,
            "Expect identifier after Function declaration.",
        )?;
        let generics = if self.check(TokenType::Lesser) {
            self.generic_params(diagnostics)?
        } else {
            vec![]
        };
        self.consume(
            diagnostics,
            TokenType::LeftParen,
            "Expect '(' before parameters.",
        )?;
        let mut parameters = vec![];
        while self.match_next(&[TokenType::SelfTerm, TokenType::Identifier]) {
            let param_name = self.previous().clone();
            if param_name.token_type() == TokenType::SelfTerm {
                parameters.push(Param {
                    name: param_name,
                    datatype: DataType::SelfType(self.previous().clone()),
                    slot: Cell::new(None),
                });
                if !self.check(TokenType::RightParen) {
                    self.consume(
                        diagnostics,
                        TokenType::Comma,
                        "Expect ',' between parameters.",
                    )?;
                }
                continue;
            }
            self.consume(
                diagnostics,
                TokenType::Colon,
                "Expect ':' after parameter name.",
            )?;
            let datatype = self.datatype(diagnostics)?;
            parameters.push(Param {
                name: param_name,
                datatype,
                slot: Cell::new(None),
            });
            if !self.check(TokenType::RightParen) {
                self.consume(
                    diagnostics,
                    TokenType::Comma,
                    "Expect ',' between parameters.",
                )?;
            }
        }
        self.consume(
            diagnostics,
            TokenType::RightParen,
            "Expect ')' after parameters.",
        )?;
        let return_datatype = if self.match_next(&[TokenType::Colon]) {
            Some(self.datatype(diagnostics)?)
        } else {
            None
        };
        Ok((name, generics, parameters, return_datatype))
    }

    fn generic_param(&mut self, diagnostics: &mut Diagnostics) -> Result<GenericParam, ParseError> {
        let name = self.consume(
            diagnostics,
            TokenType::Identifier,
            "Expect generic parameter identifier.",
        )?;
        let mut bounds = vec![];
        if self.match_next(&[TokenType::Colon]) {
            loop {
                bounds.push(self.path(diagnostics)?);
                if !self.match_next(&[TokenType::Plus]) {
                    break;
                }
            }
        }
        Ok(GenericParam { name, bounds })
    }

    fn generic_params(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Vec<GenericParam>, ParseError> {
        self.consume(
            diagnostics,
            TokenType::Lesser,
            "Expect '<' before Generic parameters.",
        )?;
        let mut generics = vec![];
        loop {
            generics.push(self.generic_param(diagnostics)?);
            if !self.match_next(&[TokenType::Comma]) {
                break;
            }
            if self.check(TokenType::Greater) {
                break;
            }
        }
        self.consume(
            diagnostics,
            TokenType::Greater,
            "Expect '>' after Generic parameters.",
        )?;
        Ok(generics)
    }

    fn consume_angle_close(
        &mut self,
        diagnostics: &mut Diagnostics,
        message: &str,
    ) -> Result<Token, ParseError> {
        if self.check(TokenType::Greater) {
            return Ok(self.advance());
        }
        if self.check(TokenType::GreaterGreater) {
            let line = self.peek().line();
            let token = Token::new(TokenType::Greater, ">".to_string(), None, line);
            self.tokens[self.current] = token.clone();
            return Ok(token);
        }
        Err(Self::error(diagnostics, self.peek(), message))
    }

    fn path(&mut self, diagnostics: &mut Diagnostics) -> Result<Path, ParseError> {
        let mut path = Path {
            segments: vec![self.consume(
                diagnostics,
                TokenType::Identifier,
                "Expect identifier.",
            )?],
        };
        while self.match_next(&[TokenType::Dot]) {
            path.segments.push(self.consume(
                diagnostics,
                TokenType::Identifier,
                "Expect identifier in path segments.",
            )?);
        }
        Ok(path)
    }

    fn expression_statement(
        &mut self,
        expression: Rc<Expression>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after expression.",
        )?;
        Ok(Statement::Expr(ExprStatement { expression }))
    }

    fn assignment_statement(
        &mut self,
        expression: Rc<Expression>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        let operator = if self.match_next(&[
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
            self.previous().clone()
        } else {
            return Err(Self::error(
                diagnostics,
                self.previous(),
                "Expect assignment operator.",
            ));
        };
        let value = Rc::new(self.ternary_expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after expression.",
        )?;
        Ok(Statement::Assign(Assign {
            target: expression,
            operator,
            value,
        }))
    }

    fn block_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::LeftBrace,
            "Expect '{' before block.",
        )?;
        let mut statements = vec![];
        let mut trailing_expr = None;
        while !self.check(TokenType::RightBrace) && !self.is_at_end() {
            let previous_current = self.current;
            let checkpoint = diagnostics.checkpoint();
            if self.can_start_expression() {
                if let Ok(expr) = self.expression(diagnostics) {
                    if self.check(TokenType::RightBrace) {
                        trailing_expr = Some(Rc::new(expr));
                        break;
                    } else {
                        self.current = previous_current;
                        diagnostics.rollback(checkpoint);
                    }
                } else {
                    self.current = previous_current;
                    diagnostics.rollback(checkpoint);
                }
            }
            statements.push(self.statement(diagnostics)?);
        }

        self.consume(
            diagnostics,
            TokenType::RightBrace,
            "Expect '}' after block.",
        )?;
        Ok(Statement::Block(Block {
            statements,
            trailing_expr,
        }))
    }

    fn let_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let identifier = self.consume(
            diagnostics,
            TokenType::Identifier,
            "Expect identifier for variable declaration.",
        )?;
        let mut datatype = None;
        if self.check(TokenType::Colon) {
            self.consume(
                diagnostics,
                TokenType::Colon,
                "Expect ':' after variable declaration.",
            )?;
            datatype = Some(self.datatype(diagnostics)?);
            if self.check(TokenType::Semicolon) {
                self.consume(
                    diagnostics,
                    TokenType::Semicolon,
                    "Expect ';' after statement.",
                )?;
                return Ok(Statement::Let(Let {
                    name: identifier,
                    datatype,
                    initializer: None,
                    slot: Cell::new(None),
                }));
            }
        }
        let initializer = Rc::new(self.assignment(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after statement.",
        )?;
        Ok(Statement::Let(Let {
            name: identifier,
            datatype,
            initializer: Some(initializer),
            slot: Cell::new(None),
        }))
    }

    fn assignment(&mut self, diagnostics: &mut Diagnostics) -> Result<Expression, ParseError> {
        if self.match_next(&[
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
            return self.ternary_expression(diagnostics);
        }
        Err(Self::error(
            diagnostics,
            self.previous(),
            "Expect assignment operator during initialization.",
        ))
    }

    fn proclaim_statement(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        let value = Rc::new(self.expression(diagnostics)?);
        self.consume(diagnostics, TokenType::Semicolon, "Expect ';' after value.")?;
        Ok(Statement::Proclaim(Proclaim { expression: value }))
    }

    fn if_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::LeftParen,
            "Expect '(' before If condition.",
        )?;
        let predicate = Rc::new(self.expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::RightParen,
            "Expect ')' after If condition.",
        )?;
        let then_block = self.block_statement(diagnostics)?;
        if self.check(TokenType::Else) {
            self.consume(
                diagnostics,
                TokenType::Else,
                "Expect Else after If statement.",
            )?;
            let else_block = if self.match_next(&[TokenType::If]) {
                self.if_statement(diagnostics)?
            } else {
                self.block_statement(diagnostics)?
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

    fn case_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::LeftParen,
            "Expect '(' before Case condition.",
        )?;
        let expression = Rc::new(self.expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::RightParen,
            "Expect ')' after Case condition.",
        )?;
        self.consume(
            diagnostics,
            TokenType::LeftBrace,
            "Expect '{' before Case block.",
        )?;
        let mut case_arms = vec![];
        loop {
            self.consume(
                diagnostics,
                TokenType::When,
                "Expect at least one pattern in Case statement.",
            )?;
            self.consume(
                diagnostics,
                TokenType::LeftParen,
                "Expect '(' before Case pattern.",
            )?;
            let pattern: Pattern = self.pattern(diagnostics)?;
            self.consume(
                diagnostics,
                TokenType::RightParen,
                "Expect ')' after Case pattern.",
            )?;
            self.consume(
                diagnostics,
                TokenType::Colon,
                "Expect ':' before Case pattern block.",
            )?;
            let body = self.block_statement(diagnostics)?;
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
                diagnostics,
                TokenType::Otherwise,
                "Expect an Otherwise clause in Case statement.",
            )?;
            Some(Box::new(self.block_statement(diagnostics)?))
        } else {
            None
        };
        self.consume(
            diagnostics,
            TokenType::RightBrace,
            "Expect '}' after Case block.",
        )?;

        Ok(Statement::Case(Case {
            subject: expression,
            arms: case_arms,
            otherwise_branch: otherwise_block,
        }))
    }

    fn pattern(&mut self, diagnostics: &mut Diagnostics) -> Result<Pattern, ParseError> {
        match self.peek().token_type() {
            TokenType::Underscore => {
                self.advance();
                Ok(Pattern::Wildcard)
            }
            TokenType::Identifier => {
                let path = self.path(diagnostics)?;
                match self.peek().token_type() {
                    TokenType::LeftBrace => {
                        self.consume(
                            diagnostics,
                            TokenType::LeftBrace,
                            "Expect '{' before struct pattern.",
                        )?;
                        let mut field_patterns = vec![];
                        if !self.check(TokenType::RightBrace) {
                            loop {
                                let identifier = self.consume(
                                    diagnostics,
                                    TokenType::Identifier,
                                    "Expect field name in struct pattern.",
                                )?;
                                let pattern = if self.match_next(&[TokenType::Colon]) {
                                    Some(self.pattern(diagnostics)?)
                                } else {
                                    None
                                };
                                field_patterns.push(FieldPattern {
                                    name: identifier,
                                    pattern,
                                    slot: Cell::new(None),
                                });
                                if !self.match_next(&[TokenType::Comma]) {
                                    break;
                                }
                                if self.check(TokenType::RightBrace) {
                                    break;
                                }
                            }
                        }
                        self.consume(
                            diagnostics,
                            TokenType::RightBrace,
                            "Expect '}' in Struct Case pattern.",
                        )?;
                        Ok(Pattern::Struct(StructPattern {
                            name: path,
                            fields: field_patterns,
                        }))
                    }
                    TokenType::LeftParen => {
                        self.consume(
                            diagnostics,
                            TokenType::LeftParen,
                            "Expect '(' before Tuple.",
                        )?;
                        let mut patterns = vec![];
                        loop {
                            patterns.push(self.pattern(diagnostics)?);
                            if self.match_next(&[TokenType::RightParen]) {
                                break;
                            }
                            self.consume(
                                diagnostics,
                                TokenType::Comma,
                                "Expect ',' between tuple items.",
                            )?;
                            if self.match_next(&[TokenType::RightParen]) {
                                break;
                            }
                        }
                        Ok(Pattern::TupleVariant(TupleVariantPattern {
                            name: path,
                            elements: patterns,
                        }))
                    }
                    _ => Ok(Pattern::Capture(CapturePattern { path, slot: Cell::new(None) })),
                }
            }
            TokenType::LeftParen => {
                self.consume(
                    diagnostics,
                    TokenType::LeftParen,
                    "Expect '(' before Tuple.",
                )?;
                let mut elements = vec![];
                elements.push(self.pattern(diagnostics)?);
                self.consume(
                    diagnostics,
                    TokenType::Comma,
                    "Expect at least one ',' after tuple pattern.",
                )?;
                while !self.match_next(&[TokenType::RightParen]) {
                    elements.push(self.pattern(diagnostics)?);
                    if self.match_next(&[TokenType::RightParen]) {
                        break;
                    }
                    self.consume(
                        diagnostics,
                        TokenType::Comma,
                        "Expect ',' between tuple pattern.",
                    )?;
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
                value: Rc::new(self.ternary_expression(diagnostics)?),
            })),
            _ => Err(Self::error(diagnostics, self.peek(), "Expect pattern.")),
        }
    }

    fn for_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let name = self.consume(
            diagnostics,
            TokenType::Identifier,
            "Expect identifier after For keyword.",
        )?;
        self.consume(diagnostics, TokenType::In, "Expect 'In' before iterable.")?;
        let previous_allow_struct = self.allow_struct;
        self.allow_struct = false;
        let iterable_result = self.expression(diagnostics);
        let range_end_result = if iterable_result.is_ok() && self.match_next(&[TokenType::DotDot]) {
            Some(self.expression(diagnostics))
        } else {
            None
        };
        self.allow_struct = previous_allow_struct;
        let iterable = Rc::new(iterable_result?);
        let range_end = match range_end_result {
            Some(result) => Some(Rc::new(result?)),
            None => None,
        };
        let body = self.block_statement(diagnostics)?;
        Ok(Statement::For(For {
            name,
            iterable,
            range_end,
            body: Box::new(body),
            slot: Cell::new(None),
        }))
    }

    fn while_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::LeftParen,
            "Expect '(' before While condition.",
        )?;
        let predicate = Rc::new(self.expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::RightParen,
            "Expect ')' after While condition.",
        )?;
        let body = self.block_statement(diagnostics)?;
        Ok(Statement::While(While {
            condition: predicate,
            body: Box::new(body),
        }))
    }

    fn do_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let body = self.block_statement(diagnostics)?;
        self.consume(
            diagnostics,
            TokenType::While,
            "Expect 'While' after Do block statement.",
        )?;
        self.consume(
            diagnostics,
            TokenType::LeftParen,
            "Expect '(' before While condition.",
        )?;
        let predicate = Rc::new(self.expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::RightParen,
            "Expect ')' after While condition.",
        )?;
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after While condition.",
        )?;
        Ok(Statement::DoWhile(DoWhile {
            condition: predicate,
            body: Box::new(body),
        }))
    }

    fn try_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let body = self.block_statement(diagnostics)?;
        let mut catch_clauses = vec![];
        loop {
            self.consume(
                diagnostics,
                TokenType::Catch,
                "Expect 'Catch' after Try block.",
            )?;
            let identifier = self.consume(
                diagnostics,
                TokenType::Identifier,
                "Expect identifier after Catch.",
            )?;
            self.consume(
                diagnostics,
                TokenType::Colon,
                "Expect ':' before Error datatype.",
            )?;
            let datatype = self.datatype(diagnostics)?;
            let body = self.block_statement(diagnostics)?;
            catch_clauses.push(CatchClause {
                name: identifier,
                datatype,
                body: Box::new(body),
                slot: Cell::new(None),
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

    fn return_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let keyword = self.advance();
        let mut return_value = None;
        if !self.check(TokenType::Semicolon) {
            return_value = Some(Rc::new(self.expression(diagnostics)?))
        }
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after statement.",
        )?;
        Ok(Statement::Return(Return {
            keyword,
            value: return_value,
        }))
    }

    fn continue_statement(
        &mut self,
        keyword: &Token,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after statement.",
        )?;
        Ok(Statement::Continue(keyword.clone()))
    }

    fn break_statement(
        &mut self,
        keyword: &Token,
        diagnostics: &mut Diagnostics,
    ) -> Result<Statement, ParseError> {
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after statement.",
        )?;
        Ok(Statement::Break(keyword.clone()))
    }

    fn raise_statement(&mut self, diagnostics: &mut Diagnostics) -> Result<Statement, ParseError> {
        let keyword = self.consume(diagnostics, TokenType::Raise, "Expect Raise keyword.")?;
        let raise_error = Rc::new(self.expression(diagnostics)?);
        self.consume(
            diagnostics,
            TokenType::Semicolon,
            "Expect ';' after statement.",
        )?;
        Ok(Statement::Raise(Raise {
            keyword,
            expression: raise_error,
        }))
    }

    fn comma_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.ternary_expression(diagnostics)?;
        while self.match_next(&[TokenType::Comma]) {
            let right = Rc::new(self.ternary_expression(diagnostics)?);
            expression = Expression::Comma(CommaExpr {
                expressions: vec![Rc::new(expression), right],
            });
        }
        Ok(expression)
    }

    fn cast_expression(&mut self, diagnostics: &mut Diagnostics) -> Result<Expression, ParseError> {
        let mut expression = self.exponent_expression(diagnostics)?;
        while self.match_next(&[TokenType::As]) {
            let as_operator = self.previous().clone();
            let datatype = self.datatype(diagnostics)?;
            expression = Expression::Cast(CastExpr {
                expression: Rc::new(expression),
                as_operator,
                datatype,
            })
        }
        Ok(expression)
    }

    fn datatype(&mut self, diagnostics: &mut Diagnostics) -> Result<DataType, ParseError> {
        Ok(match self.peek().token_type() {
            _ if self.match_next(&[TokenType::Str]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Str,
            ),
            _ if self.match_next(&[TokenType::CharTerm]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Char,
            ),
            _ if self.match_next(&[TokenType::Bool]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Bool,
            ),
            _ if self.match_next(&[TokenType::Int]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Int,
            ),
            _ if self.match_next(&[TokenType::Int64]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Int64,
            ),
            _ if self.match_next(&[TokenType::FloatTerm]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Float,
            ),
            _ if self.match_next(&[TokenType::Float64]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Float64,
            ),
            _ if self.match_next(&[TokenType::Void]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Void,
            ),
            _ if self.match_next(&[TokenType::ForeignTerm]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Foreign,
            ),
            _ if self.match_next(&[TokenType::ValueTerm]) => DataType::Primitive(
                self.previous().clone(),
                crate::datatype::PrimitiveDataType::Value,
            ),
            _ if self.match_next(&[TokenType::SelfTerm]) => {
                DataType::SelfType(self.previous().clone())
            }
            TokenType::LeftBracket => {
                let bracket = self.consume(
                    diagnostics,
                    TokenType::LeftBracket,
                    "Expect '[' for Array type.",
                )?;
                let datatype = self.datatype(diagnostics)?;
                self.consume(
                    diagnostics,
                    TokenType::RightBracket,
                    "Expect ']' for Array type.",
                )?;
                DataType::Array(bracket, Box::new(datatype))
            }
            TokenType::LeftParen => {
                let paren = self.consume(
                    diagnostics,
                    TokenType::LeftParen,
                    "Expect '(' for Tuple type.",
                )?;
                let mut datatypes: Vec<DataType> = vec![self.datatype(diagnostics)?];
                self.consume(
                    diagnostics,
                    TokenType::Comma,
                    "Expect at least one ',' after Tuple datatype.",
                )?;
                while !self.check(TokenType::RightParen) {
                    datatypes.push(self.datatype(diagnostics)?);
                    if !self.match_next(&[TokenType::Comma]) {
                        break;
                    }
                }
                self.consume(
                    diagnostics,
                    TokenType::RightParen,
                    "Expect ')' for Tuple type.",
                )?;

                DataType::Tuple(paren, datatypes)
            }
            TokenType::Func => {
                let func = self.consume(
                    diagnostics,
                    TokenType::Func,
                    "Expect 'Func' for Function type.",
                )?;
                self.consume(
                    diagnostics,
                    TokenType::LeftParen,
                    "Expect '(' for Function type.",
                )?;
                let mut datatypes = vec![];
                while !self.match_next(&[TokenType::RightParen]) {
                    datatypes.push(self.datatype(diagnostics)?);
                    if !self.check(TokenType::RightParen) {
                        self.consume(
                            diagnostics,
                            TokenType::Comma,
                            "Expect ',' between parameters.",
                        )?;
                    }
                }
                let mut return_type = None;
                if self.match_next(&[TokenType::Colon]) {
                    return_type = Some(Box::new(self.datatype(diagnostics)?));
                }
                DataType::Function(func, datatypes, return_type)
            }

            TokenType::Identifier => {
                self.consume(
                    diagnostics,
                    TokenType::Identifier,
                    "Expect identifier for named type.",
                )?;
                let mut path: Path = Path {
                    segments: vec![self.previous().clone()],
                };
                while self.match_next(&[TokenType::Dot]) {
                    self.consume(
                        diagnostics,
                        TokenType::Identifier,
                        "Expect identifier for path.",
                    )?;
                    path.segments.push(self.previous().clone());
                }
                let mut generics = vec![];
                if self.match_next(&[TokenType::Lesser]) {
                    generics.push(self.datatype(diagnostics)?);
                    while self.match_next(&[TokenType::Comma]) {
                        if self.check(TokenType::Greater)
                            || self.check(TokenType::GreaterGreater)
                        {
                            break;
                        }
                        generics.push(self.datatype(diagnostics)?);
                    }
                    self.consume_angle_close(diagnostics, "Expect '>' after generic parameters.")?;
                }

                DataType::Named(path.segments[0].clone(), path, generics)
            }
            _ => {
                return Err(Self::error(
                    diagnostics,
                    self.peek(),
                    "No such datatype exists.",
                ));
            }
        })
    }

    fn ternary_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let expression = self.or_expression(diagnostics)?;

        if self.match_next(&[TokenType::Question]) {
            let conditional_operator = self.previous().clone();
            let true_expr = self.or_expression(diagnostics)?;
            let else_operator = self.consume(
                diagnostics,
                TokenType::Colon,
                "Expect ':' in ternary expression.",
            )?;
            let false_expr = self.ternary_expression(diagnostics)?;
            return Ok(Expression::Ternary(TernaryExpr {
                predicate: Rc::new(expression),
                conditional_operator,
                true_expr: Rc::new(true_expr),
                else_operator,
                false_expr: Rc::new(false_expr),
            }));
        }

        Ok(expression)
    }

    fn or_expression(&mut self, diagnostics: &mut Diagnostics) -> Result<Expression, ParseError> {
        let mut expression = self.and_expression(diagnostics)?;
        while self.match_next(&[TokenType::Or]) {
            let operator = self.previous().clone();
            let right = self.and_expression(diagnostics)?;
            expression = Expression::Logical(LogicalExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }
        Ok(expression)
    }

    fn and_expression(&mut self, diagnostics: &mut Diagnostics) -> Result<Expression, ParseError> {
        let mut expression = self.bitor_expression(diagnostics)?;
        while self.match_next(&[TokenType::And]) {
            let operator = self.previous().clone();
            let right = self.bitor_expression(diagnostics)?;
            expression = Expression::Logical(LogicalExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitor_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.bitxor_expression(diagnostics)?;
        while self.match_next(&[TokenType::Pipe]) {
            let operator = self.previous().clone();
            let right = self.bitxor_expression(diagnostics)?;
            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitxor_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.bitand_expression(diagnostics)?;
        while self.match_next(&[TokenType::Caret]) {
            let operator = self.previous().clone();
            let right = self.bitand_expression(diagnostics)?;
            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }
        Ok(expression)
    }

    fn bitand_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.equality_expression(diagnostics)?;
        while self.match_next(&[TokenType::Ampersand]) {
            let operator = self.previous().clone();
            let right = self.equality_expression(diagnostics)?;
            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }
        Ok(expression)
    }

    fn equality_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.comparison_expression(diagnostics)?;

        while self.match_next(&[TokenType::EqualEqual, TokenType::BangEqual]) {
            let operator = self.previous().clone();
            let right = self.comparison_expression(diagnostics)?;

            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }

        Ok(expression)
    }

    fn comparison_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.shift_expression(diagnostics)?;

        while self.match_next(&[
            TokenType::Lesser,
            TokenType::LesserEqual,
            TokenType::Greater,
            TokenType::GreaterEqual,
        ]) {
            let operator = self.previous().clone();
            let right = self.shift_expression(diagnostics)?;

            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }

        Ok(expression)
    }

    fn shift_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.additive_expression(diagnostics)?;

        while self.match_next(&[TokenType::LesserLesser, TokenType::GreaterGreater]) {
            let operator = self.previous().clone();
            let right = self.additive_expression(diagnostics)?;

            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }

        Ok(expression)
    }

    fn additive_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.multiplicative_expression(diagnostics)?;

        while self.match_next(&[TokenType::Plus, TokenType::Minus]) {
            let operator = self.previous().clone();
            let right = self.multiplicative_expression(diagnostics)?;

            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }

        Ok(expression)
    }

    fn multiplicative_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.cast_expression(diagnostics)?;

        while self.match_next(&[TokenType::Star, TokenType::Slash, TokenType::Percent]) {
            let operator = self.previous().clone();
            let right = self.cast_expression(diagnostics)?;

            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            })
        }

        Ok(expression)
    }

    fn exponent_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.unary_expression(diagnostics)?;
        if self.match_next(&[TokenType::StarStar]) {
            let operator = self.previous().clone();
            let right = self.exponent_expression(diagnostics)?;
            expression = Expression::Binary(BinaryExpr {
                left: Rc::new(expression),
                operator,
                right: Rc::new(right),
            });
        }

        Ok(expression)
    }

    fn unary_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        if self.match_next(&[TokenType::Bang, TokenType::Minus, TokenType::Not]) {
            let operator = self.previous().clone();
            let right = self.unary_expression(diagnostics)?;
            return Ok(Expression::Unary(UnaryExpr {
                operator,
                right: Rc::new(right),
            }));
        }

        self.postfix_expression(diagnostics)
    }

    fn postfix_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        let mut expression = self.primary_expression(diagnostics)?;
        loop {
            match self.peek().token_type() {
                TokenType::Dot => {
                    self.match_next(&[TokenType::Dot]);
                    self.consume(
                        diagnostics,
                        TokenType::Identifier,
                        "Expect member identifier after '.' get operator.",
                    )?;
                    let member = self.previous().clone();
                    expression = Expression::Get(GetExpr {
                        object: Rc::new(expression),
                        name: member,
                    });
                }
                TokenType::LeftParen => {
                    let paren = self.consume(
                        diagnostics,
                        TokenType::LeftParen,
                        "Expect '(' before arguments.",
                    )?;
                    let mut arguments = vec![];
                    if !self.match_next(&[TokenType::RightParen]) {
                        loop {
                            arguments.push(Rc::new(self.ternary_expression(diagnostics)?));
                            if self.match_next(&[TokenType::RightParen]) {
                                break;
                            }
                            self.consume(
                                diagnostics,
                                TokenType::Comma,
                                "Expect ',' between arguments.",
                            )?;
                            if self.match_next(&[TokenType::RightParen]) {
                                break;
                            }
                        }
                    }
                    expression = Expression::Call(CallExpr {
                        callee: Rc::new(expression),
                        paren,
                        arguments,
                    });
                }
                TokenType::LeftBracket => {
                    let bracket = self.consume(
                        diagnostics,
                        TokenType::LeftBracket,
                        "Expect '[' before indexing.",
                    )?;
                    if self.match_next(&[TokenType::DotDot]) {
                        if self.match_next(&[TokenType::RightBracket]) {
                            expression = Expression::Slice(SliceExpr {
                                object: Rc::new(expression),
                                bracket,
                                start: None,
                                end: None,
                            });
                        } else {
                            let end = self.expression(diagnostics)?;
                            self.consume(
                                diagnostics,
                                TokenType::RightBracket,
                                "Expect ']' after slice.",
                            )?;
                            expression = Expression::Slice(SliceExpr {
                                object: Rc::new(expression),
                                bracket,
                                start: None,
                                end: Some(Rc::new(end)),
                            });
                        }
                    } else {
                        let start = self.expression(diagnostics)?;
                        if self.match_next(&[TokenType::RightBracket]) {
                            expression = Expression::Index(IndexExpr {
                                object: Rc::new(expression),
                                bracket,
                                index: Rc::new(start),
                            });
                        } else {
                            self.consume(
                                diagnostics,
                                TokenType::DotDot,
                                "Expect '..' slice operator.",
                            )?;
                            if self.match_next(&[TokenType::RightBracket]) {
                                expression = Expression::Slice(SliceExpr {
                                    object: Rc::new(expression),
                                    bracket,
                                    start: Some(Rc::new(start)),
                                    end: None,
                                });
                            } else {
                                let end = self.expression(diagnostics)?;
                                self.consume(
                                    diagnostics,
                                    TokenType::RightBracket,
                                    "Expect ']' after slice.",
                                )?;
                                expression = Expression::Slice(SliceExpr {
                                    object: Rc::new(expression),
                                    bracket,
                                    start: Some(Rc::new(start)),
                                    end: Some(Rc::new(end)),
                                });
                            }
                        }
                    }
                }
                _ => return Ok(expression),
            }
        }
    }

    fn primary_expression(
        &mut self,
        diagnostics: &mut Diagnostics,
    ) -> Result<Expression, ParseError> {
        if self.match_next(&[TokenType::Identifier]) {
            let first = self.previous().clone();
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
                self.consume(
                    diagnostics,
                    TokenType::LeftBrace,
                    "Expect '{' after struct identifier.",
                )?;
                let mut fields = vec![];
                if !self.check(TokenType::RightBrace) {
                    loop {
                        let field_name =
                            self.consume(diagnostics, TokenType::Identifier, "Expect field name.")?;
                        let value = if self.match_next(&[TokenType::Colon]) {
                            Some(Rc::new(self.ternary_expression(diagnostics)?))
                        } else {
                            // Shorthand `Point { x }` is a normal variable use, so
                            // resolution assigns it a frame slot like any other.
                            Some(Rc::new(Expression::Variable(
                                VariableExpr::from_token(field_name.clone()),
                            )))
                        };
                        fields.push(FieldInit {
                            name: field_name,
                            value,
                        });
                        if !self.match_next(&[TokenType::Comma]) {
                            break;
                        }
                        if self.check(TokenType::RightBrace) {
                            break;
                        }
                    }
                }
                self.consume(
                    diagnostics,
                    TokenType::RightBrace,
                    "Expect '}' after struct fields.",
                )?;
                return Ok(Expression::StructInit(StructInitExpr {
                    name: Path { segments },
                    fields,
                }));
            }
            return Ok(Expression::Variable(VariableExpr::from_token(first)));
        }

        if self.match_next(&[TokenType::LeftParen]) {
            let expression = Rc::new(self.ternary_expression(diagnostics)?);
            if self.match_next(&[TokenType::RightParen]) {
                return Ok(Expression::Grouping(GroupingExpr { expression }));
            }
            let mut tuple_items = vec![expression];
            self.consume(
                diagnostics,
                TokenType::Comma,
                "Expect ',' for Tuple literal.",
            )?;
            while !self.check(TokenType::RightParen) {
                tuple_items.push(Rc::new(self.ternary_expression(diagnostics)?));
                if !self.match_next(&[TokenType::Comma]) {
                    break;
                }
            }
            self.consume(
                diagnostics,
                TokenType::RightParen,
                "Expect ')' after Tuple items.",
            )?;
            return Ok(Expression::Tuple(TupleExpr {
                elements: tuple_items,
            }));
        }

        if self.match_next(&[TokenType::LeftBracket]) {
            let mut array_items = vec![];
            while !self.check(TokenType::RightBracket) {
                array_items.push(Rc::new(self.ternary_expression(diagnostics)?));
                if !self.match_next(&[TokenType::Comma]) {
                    break;
                }
            }
            self.consume(
                diagnostics,
                TokenType::RightBracket,
                "Expect ']' after Array items.",
            )?;
            return Ok(Expression::Array(ArrayExpr {
                elements: array_items,
            }));
        }

        if self.match_next(&[
            TokenType::String,
            TokenType::Integer,
            TokenType::Float,
            TokenType::Char,
        ]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: self.previous().literal().clone(),
            }));
        }

        if self.match_next(&[TokenType::SelfTerm]) {
            return Ok(Expression::Variable(VariableExpr::from_token(
                self.previous().clone(),
            )));
        }

        if self.match_next(&[TokenType::Null]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Void),
            }));
        }

        if self.match_next(&[TokenType::True]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Boolean(true)),
            }));
        }

        if self.match_next(&[TokenType::False]) {
            return Ok(Expression::Literal(LiteralExpr {
                value: Some(crate::token::Object::Boolean(false)),
            }));
        }

        if self.match_next(&[TokenType::TemplateStart]) {
            let mut parts = vec![];
            loop {
                if self.match_next(&[TokenType::TemplateText]) {
                    if let Some(crate::token::Object::String(text)) =
                        self.previous().literal().clone()
                    {
                        parts.push(InterpolationPart::Text(text));
                    }
                } else if self.match_next(&[TokenType::InterpolationStart]) {
                    let expr = Rc::new(self.expression(diagnostics)?);
                    self.consume(
                        diagnostics,
                        TokenType::InterpolationEnd,
                        "Expect '}' after interpolated expression.",
                    )?;
                    parts.push(InterpolationPart::Expression(expr));
                } else if self.match_next(&[TokenType::TemplateEnd]) {
                    break;
                } else {
                    return Err(Self::error(
                        diagnostics,
                        self.peek(),
                        "Unterminated interpolated string.",
                    ));
                }
            }
            return Ok(Expression::Interpolated(InterpolatedExpr { parts }));
        }

        if self.match_next(&[TokenType::Func]) {
            self.consume(
                diagnostics,
                TokenType::Pipe,
                "Expect opened '|' after Lambda function.",
            )?;
            let mut parameters = vec![];
            if !self.check(TokenType::Pipe) {
                loop {
                    if parameters.len() >= 255 {
                        return Err(Self::error(
                            diagnostics,
                            self.previous(),
                            "Argument count must be less than 256.",
                        ));
                    }
                    let name =
                        self.consume(diagnostics, TokenType::Identifier, "Expect parameter name.")?;
                    self.consume(
                        diagnostics,
                        TokenType::Colon,
                        "Expect ':' after parameter name.",
                    )?;
                    let datatype = self.datatype(diagnostics)?;
                    parameters.push(Param { name, datatype, slot: Cell::new(None) });
                    if !self.match_next(&[TokenType::Comma]) {
                        break;
                    }
                    if self.check(TokenType::Pipe) {
                        break;
                    }
                }
            }
            self.consume(
                diagnostics,
                TokenType::Pipe,
                "Expect closed '|' after Lambda parameters.",
            )?;
            let datatype: Option<DataType> = if self.match_next(&[TokenType::Colon]) {
                Some(self.datatype(diagnostics)?)
            } else {
                None
            };
            let body = if self.check(TokenType::LeftBrace) {
                self.block_statement(diagnostics)?
            } else {
                Statement::Expr(ExprStatement {
                    expression: Rc::new(self.ternary_expression(diagnostics)?),
                })
            };

            return Ok(Expression::Lambda(LambdaExpr {
                params: parameters,
                return_type: datatype,
                body: Box::new(body),
            }));
        }

        Err(Self::error(diagnostics, self.peek(), "Expect expression."))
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

    fn match_next(&mut self, token_types: &[TokenType]) -> bool {
        for token_type in token_types {
            if self.check(*token_type) {
                self.current += 1;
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

    fn check_many(&self, token_types: &[TokenType]) -> bool {
        if self.is_at_end() {
            return false;
        }
        token_types.contains(&self.peek().token_type())
    }

    fn advance(&mut self) -> Token {
        if !self.is_at_end() {
            self.current += 1
        }
        self.previous().clone()
    }

    fn is_at_end(&self) -> bool {
        self.peek().token_type() == TokenType::Eof
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.current).unwrap()
    }

    fn previous(&self) -> &Token {
        self.tokens
            .get(self.current.saturating_sub(1))
            .expect("parser requires a token stream ending in EOF")
    }

    fn consume(
        &mut self,
        diagnostics: &mut Diagnostics,
        token_type: TokenType,
        message: &str,
    ) -> Result<Token, ParseError> {
        if self.check(token_type) {
            return Ok(self.advance());
        }
        Err(Self::error(diagnostics, self.peek(), message))
    }
}

#[cfg(test)]
#[path = "tests/parser.rs"]
mod tests;
