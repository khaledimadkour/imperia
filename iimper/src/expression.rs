use std::{cell::Cell, rc::Rc};

use crate::{
    Symbol,
    datatype::{DataType, Path},
    statement::{Param, Statement},
    token::{Object, Token},
};

#[derive(PartialEq, Clone, Debug)]
pub enum Expression {
    Comma(CommaExpr),
    Cast(CastExpr),
    Ternary(TernaryExpr),
    Logical(LogicalExpr),
    Binary(BinaryExpr),
    Unary(UnaryExpr),
    Call(CallExpr),
    Get(GetExpr),
    Index(IndexExpr),
    Slice(SliceExpr),
    Grouping(GroupingExpr),
    Literal(LiteralExpr),
    Interpolated(InterpolatedExpr),
    Array(ArrayExpr),
    Tuple(TupleExpr),
    StructInit(StructInitExpr),
    Lambda(LambdaExpr),
    Variable(VariableExpr),
}

impl Expression {
    pub fn accept<T, V: Visitor<T>>(self: &Rc<Self>, visitor: &mut V) -> T {
        match self.as_ref() {
            Expression::Comma(expr) => visitor.visit_comma_expression(self, expr),
            Expression::Cast(expr) => visitor.visit_cast_expression(self, expr),
            Expression::Ternary(expr) => visitor.visit_ternary_expression(self, expr),
            Expression::Logical(expr) => visitor.visit_logical_expression(self, expr),
            Expression::Binary(expr) => visitor.visit_binary_expression(self, expr),
            Expression::Unary(expr) => visitor.visit_unary_expression(self, expr),
            Expression::Call(expr) => visitor.visit_call_expression(self, expr),
            Expression::Get(expr) => visitor.visit_get_expression(self, expr),
            Expression::Index(expr) => visitor.visit_index_expression(self, expr),
            Expression::Slice(expr) => visitor.visit_slice_expression(self, expr),
            Expression::Grouping(expr) => visitor.visit_grouping_expression(self, expr),
            Expression::Literal(expr) => visitor.visit_literal_expression(self, expr),
            Expression::Interpolated(expr) => visitor.visit_interpolated_expression(self, expr),
            Expression::Array(expr) => visitor.visit_array_expression(self, expr),
            Expression::Tuple(expr) => visitor.visit_tuple_expression(self, expr),
            Expression::StructInit(expr) => visitor.visit_structinit_expression(self, expr),
            Expression::Lambda(expr) => visitor.visit_lambda_expression(self, expr),
            Expression::Variable(expr) => visitor.visit_variable_expression(self, expr),
        }
    }
}
pub trait Visitor<T> {
    fn visit_comma_expression(&mut self, original: &Rc<Expression>, expression: &CommaExpr) -> T;
    fn visit_cast_expression(&mut self, original: &Rc<Expression>, expression: &CastExpr) -> T;
    fn visit_ternary_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &TernaryExpr,
    ) -> T;
    fn visit_logical_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &LogicalExpr,
    ) -> T;
    fn visit_binary_expression(&mut self, original: &Rc<Expression>, expression: &BinaryExpr) -> T;
    fn visit_unary_expression(&mut self, original: &Rc<Expression>, expression: &UnaryExpr) -> T;
    fn visit_call_expression(&mut self, original: &Rc<Expression>, expression: &CallExpr) -> T;
    fn visit_get_expression(&mut self, original: &Rc<Expression>, expression: &GetExpr) -> T;
    fn visit_index_expression(&mut self, original: &Rc<Expression>, expression: &IndexExpr) -> T;
    fn visit_slice_expression(&mut self, original: &Rc<Expression>, expression: &SliceExpr) -> T;
    fn visit_grouping_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &GroupingExpr,
    ) -> T;
    fn visit_literal_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &LiteralExpr,
    ) -> T;
    fn visit_interpolated_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &InterpolatedExpr,
    ) -> T;
    fn visit_array_expression(&mut self, original: &Rc<Expression>, expression: &ArrayExpr) -> T;
    fn visit_tuple_expression(&mut self, original: &Rc<Expression>, expression: &TupleExpr) -> T;
    fn visit_structinit_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &StructInitExpr,
    ) -> T;
    fn visit_lambda_expression(&mut self, original: &Rc<Expression>, expression: &LambdaExpr) -> T;
    fn visit_variable_expression(
        &mut self,
        original: &Rc<Expression>,
        expression: &VariableExpr,
    ) -> T;
}

#[derive(PartialEq, Clone, Debug)]
pub struct CommaExpr {
    pub expressions: Vec<Rc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CastExpr {
    pub expression: Rc<Expression>,
    pub as_operator: Token,
    pub datatype: DataType,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TernaryExpr {
    pub predicate: Rc<Expression>,
    pub conditional_operator: Token,
    pub true_expr: Rc<Expression>,
    pub else_operator: Token,
    pub false_expr: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct LogicalExpr {
    pub left: Rc<Expression>,
    pub operator: Token,
    pub right: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct BinaryExpr {
    pub left: Rc<Expression>,
    pub operator: Token,
    pub right: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct UnaryExpr {
    pub operator: Token,
    pub right: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CallExpr {
    pub callee: Rc<Expression>,
    pub paren: Token,
    pub arguments: Vec<Rc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct GetExpr {
    pub object: Rc<Expression>,
    pub name: Token,
}

#[derive(PartialEq, Clone, Debug)]
pub struct IndexExpr {
    pub object: Rc<Expression>,
    pub bracket: Token,
    pub index: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct SliceExpr {
    pub object: Rc<Expression>,
    pub bracket: Token,
    pub start: Option<Rc<Expression>>,
    pub end: Option<Rc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct GroupingExpr {
    pub expression: Rc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct LiteralExpr {
    pub value: Option<Object>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct InterpolatedExpr {
    pub parts: Vec<InterpolationPart>,
}

#[derive(PartialEq, Clone, Debug)]
pub enum InterpolationPart {
    Text(String),
    Expression(Rc<Expression>),
}

#[derive(PartialEq, Clone, Debug)]
pub struct ArrayExpr {
    pub elements: Vec<Rc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TupleExpr {
    pub elements: Vec<Rc<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct StructInitExpr {
    pub name: Path,
    pub fields: Vec<FieldInit>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct LambdaExpr {
    pub params: Vec<Param>,
    pub return_type: Option<DataType>,
    pub body: Box<Statement>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct VariableExpr {
    pub name: Token,
    pub symbol: Symbol,
    /// Lexical depth of the frame that owns this variable.
    pub slot: Cell<Option<usize>>,
    /// Index of the variable inside that frame.
    pub index: Cell<Option<usize>>,
}

impl VariableExpr {
    pub fn from_token(name: Token) -> Self {
        let symbol = name
            .symbol()
            .expect("variable token must have an interned symbol");
        Self {
            name,
            symbol,
            slot: Cell::new(None),
            index: Cell::new(None),
        }
    }
}

#[derive(PartialEq, Clone, Debug)]
pub struct FieldInit {
    pub name: Token,
    pub value: Option<Rc<Expression>>,
}
