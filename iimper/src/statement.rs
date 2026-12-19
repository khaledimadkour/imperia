use crate::datatype::{DataType, Path};
use crate::expression::Expression;
use crate::pattern::Pattern;
use crate::token::Token;
use std::sync::Arc;

#[derive(PartialEq, Clone, Debug)]
pub enum Statement {
    Program(Token),
    Library(Token),
    Block(Block),
    Expr(ExprStatement),
    Let(Let),
    Assign(Assign),
    Proclaim(Proclaim),
    Raise(Raise),
    If(If),
    Case(Case),
    For(For),
    While(While),
    DoWhile(DoWhile),
    Try(Try),
    Return(Return),
    Break(Token),
    Continue(Token),
    Invoke(Invoke),
    Alias(Alias),
    Function(Function),
    FunctionSig(FunctionSig),
    Class(Class),
    Trait(Trait),
    Struct(Struct),
    Enum(Enum),
    Const(Const),
}

impl Statement {
    pub fn accept<T>(&self, visitor: &mut dyn Visitor<T>) -> T {
        match self {
            Statement::Program(identifier) => visitor.visit_program_statement(identifier),
            Statement::Library(identifier) => visitor.visit_library_statement(identifier),
            Statement::Block(expr) => visitor.visit_block_statement(expr),
            Statement::Expr(expr) => visitor.visit_expr_statement(expr),
            Statement::Let(expr) => visitor.visit_let_statement(expr),
            Statement::Assign(expr) => visitor.visit_assign_statement(expr),
            Statement::Proclaim(expr) => visitor.visit_proclaim_statement(expr),
            Statement::Raise(expr) => visitor.visit_raise_statement(expr),
            Statement::If(expr) => visitor.visit_if_statement(expr),
            Statement::Case(expr) => visitor.visit_case_statement(expr),
            Statement::For(expr) => visitor.visit_for_statement(expr),
            Statement::While(expr) => visitor.visit_while_statement(expr),
            Statement::DoWhile(expr) => visitor.visit_dowhile_statement(expr),
            Statement::Try(expr) => visitor.visit_try_statement(expr),
            Statement::Return(expr) => visitor.visit_return_statement(expr),
            Statement::Break(keyword) => visitor.visit_break_statement(keyword),
            Statement::Continue(keyword) => visitor.visit_continue_statement(keyword),
            Statement::Invoke(expr) => visitor.visit_invoke_statement(expr),
            Statement::Alias(expr) => visitor.visit_alias_statement(expr),
            Statement::Function(expr) => visitor.visit_function_statement(expr),
            Statement::FunctionSig(expr) => visitor.visit_functionsig_statement(expr),
            Statement::Class(expr) => visitor.visit_class_statement(expr),
            Statement::Trait(expr) => visitor.visit_trait_statement(expr),
            Statement::Struct(expr) => visitor.visit_struct_statement(expr),
            Statement::Enum(expr) => visitor.visit_enum_statement(expr),
            Statement::Const(expr) => visitor.visit_const_statement(expr),
        }
    }
}

pub trait Visitor<T> {
    fn visit_program_statement(&mut self, identifier: &Token) -> T;
    fn visit_library_statement(&mut self, identifier: &Token) -> T;
    fn visit_block_statement(&mut self, statement: &Block) -> T;
    fn visit_expr_statement(&mut self, statement: &ExprStatement) -> T;
    fn visit_let_statement(&mut self, statement: &Let) -> T;
    fn visit_assign_statement(&mut self, statement: &Assign) -> T;
    fn visit_proclaim_statement(&mut self, statement: &Proclaim) -> T;
    fn visit_raise_statement(&mut self, statement: &Raise) -> T;
    fn visit_if_statement(&mut self, statement: &If) -> T;
    fn visit_case_statement(&mut self, statement: &Case) -> T;
    fn visit_for_statement(&mut self, statement: &For) -> T;
    fn visit_while_statement(&mut self, statement: &While) -> T;
    fn visit_dowhile_statement(&mut self, statement: &DoWhile) -> T;
    fn visit_try_statement(&mut self, statement: &Try) -> T;
    fn visit_return_statement(&mut self, statement: &Return) -> T;
    fn visit_break_statement(&mut self, keyword: &Token) -> T;
    fn visit_continue_statement(&mut self, keyword: &Token) -> T;
    fn visit_invoke_statement(&mut self, statement: &Invoke) -> T;
    fn visit_alias_statement(&mut self, statement: &Alias) -> T;
    fn visit_function_statement(&mut self, statement: &Function) -> T;
    fn visit_functionsig_statement(&mut self, statement: &FunctionSig) -> T;
    fn visit_class_statement(&mut self, statement: &Class) -> T;
    fn visit_trait_statement(&mut self, statement: &Trait) -> T;
    fn visit_struct_statement(&mut self, statement: &Struct) -> T;
    fn visit_enum_statement(&mut self, statement: &Enum) -> T;
    fn visit_const_statement(&mut self, statement: &Const) -> T;
}

#[derive(PartialEq, Clone, Debug)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub trailing_expr: Option<Arc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct ExprStatement {
    pub expression: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Let {
    pub name: Token,
    pub datatype: Option<DataType>,
    pub initializer: Option<Arc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Assign {
    pub target: Arc<Expression>,
    pub operator: Token,
    pub value: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Proclaim {
    pub expression: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Raise {
    pub keyword: Token,
    pub expression: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct If {
    pub condition: Arc<Expression>,
    pub then_branch: Box<Statement>,
    pub else_branch: Option<Box<Statement>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Case {
    pub subject: Arc<Expression>,
    pub arms: Vec<CaseArm>,
    pub otherwise_branch: Option<Box<Statement>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct For {
    pub name: Token,
    pub iterable: Arc<Expression>,
    pub range_end: Option<Arc<Expression>>,
    pub body: Box<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct While {
    pub condition: Arc<Expression>,
    pub body: Box<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct DoWhile {
    pub body: Box<Statement>,
    pub condition: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Try {
    pub block: Box<Statement>,
    pub catches: Vec<CatchClause>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Return {
    pub keyword: Token,
    pub value: Option<Arc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Invoke {
    pub path: Path,
    pub alias: Option<Token>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Alias {
    pub visibility: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub datatype: DataType,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Function {
    pub visibility: Option<Token>,
    pub purity: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub return_type: Option<DataType>,
    pub body: Box<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct FunctionSig {
    pub visibility: Option<Token>,
    pub purity: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub return_type: Option<DataType>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Class {
    pub visibility: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub supertypes: Vec<DataType>,
    pub fields: Vec<Field>,
    pub methods: Vec<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Trait {
    pub visibility: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub supertypes: Vec<DataType>,
    pub methods: Vec<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Struct {
    pub visibility: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub fields: Vec<Field>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Enum {
    pub visibility: Option<Token>,
    pub name: Token,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<EnumVariant>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Const {
    pub visibility: Option<Token>,
    pub name: Token,
    pub datatype: DataType,
    pub value: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Param {
    pub name: Token,
    pub datatype: DataType,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Field {
    pub visibility: Option<Token>,
    pub name: Token,
    pub datatype: DataType,
}

#[derive(PartialEq, Clone, Debug)]
pub struct GenericParam {
    pub name: Token,
    pub bounds: Vec<Path>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct EnumVariant {
    pub name: Token,
    pub fields: Vec<DataType>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CaseArm {
    pub pattern: Pattern,
    pub body: Box<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CatchClause {
    pub name: Token,
    pub datatype: DataType,
    pub body: Box<Statement>,
}

