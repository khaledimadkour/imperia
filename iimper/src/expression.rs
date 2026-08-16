use crate::{statement::{Param, Statement}, token::Token};
use std::{hash::{Hasher, Hash}, rc::Rc};
use crate::token::Object;
use crate::datatype::DataType;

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
    pub fn accept<T>(&self, visitor: &mut dyn Visitor<T>) -> T {
        match self {
            Expression::Comma(expr) => visitor.visit_comma_expression(expr),
            Expression::Cast(expr) => visitor.visit_cast_expression(expr),
            Expression::Ternary(expr) => visitor.visit_ternary_expression(expr),
            Expression::Logical(expr) => visitor.visit_logical_expression(expr),
            Expression::Binary(expr) => visitor.visit_binary_expression(expr),
            Expression::Unary(expr) => visitor.visit_unary_expression(expr),
            Expression::Call(expr) => visitor.visit_call_expression(expr),
            Expression::Get(expr) => visitor.visit_get_expression(expr),
            Expression::Index(expr) => visitor.visit_index_expression(expr),
            Expression::Slice(expr) => visitor.visit_slice_expression(expr),
            Expression::Grouping(expr) => visitor.visit_grouping_expression(expr),
            Expression::Literal(expr) => visitor.visit_literal_expression(expr),
            Expression::Interpolated(expr) => visitor.visit_interpolated_expression(expr),
            Expression::Array(expr) => visitor.visit_array_expression(expr),
            Expression::Tuple(expr) => visitor.visit_tuple_expression(expr),
            Expression::StructInit(expr) => visitor.visit_structinit_expression(expr),
            Expression::Lambda(expr) => visitor.visit_lambda_expression(expr),
            Expression::Variable(expr) => visitor.visit_variable_expression(expr),
        }
    }
}
pub trait Visitor<T> {
    fn visit_comma_expression(&mut self, expression: &CommaExpr) -> T;
    fn visit_cast_expression(&mut self, expression: &CastExpr) -> T;
    fn visit_ternary_expression(&mut self, expression: &TernaryExpr) -> T;
    fn visit_logical_expression(&mut self, expression: &LogicalExpr) -> T;
    fn visit_binary_expression(&mut self, expression: &BinaryExpr) -> T;
    fn visit_unary_expression(&mut self, expression: &UnaryExpr) -> T;
    fn visit_call_expression(&mut self, expression: &CallExpr) -> T;
    fn visit_get_expression(&mut self, expression: &GetExpr) -> T;
    fn visit_index_expression(&mut self, expression: &IndexExpr) -> T;
    fn visit_slice_expression(&mut self, expression: &SliceExpr) -> T;
    fn visit_grouping_expression(&mut self, expression: &GroupingExpr) -> T;
    fn visit_literal_expression(&mut self, expression: &LiteralExpr) -> T;
    fn visit_interpolated_expression(&mut self, expression: &InterpolatedExpr) -> T;
    fn visit_array_expression(&mut self, expression: &ArrayExpr) -> T;
    fn visit_tuple_expression(&mut self, expression: &TupleExpr) -> T;
    fn visit_structinit_expression(&mut self, expression: &StructInitExpr) -> T;
    fn visit_lambda_expression(&mut self, expression: &LambdaExpr) -> T;
    fn visit_variable_expression(&mut self, expression: &VariableExpr) -> T;
}

#[derive(PartialEq, Clone, Debug)]
pub struct CommaExpr {
    pub expressions: Vec<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CastExpr {
    pub expression: Box<Expression>,
    pub as_operator: Token,
    pub datatype: DataType,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TernaryExpr {
    pub predicate: Box<Expression>,
    pub conditional_operator: Token,
    pub true_expr: Box<Expression>,
    pub else_operator: Token,
    pub false_expr: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct LogicalExpr {
    pub left: Box<Expression>,
    pub operator: Token,
    pub right: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct BinaryExpr {
    pub left: Box<Expression>,
    pub operator: Token,
    pub right: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct UnaryExpr {
    pub operator: Token,
    pub right: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CallExpr {
    pub callee: Box<Expression>,
    pub paren: Token,
    pub arguments: Vec<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct GetExpr {
    pub object: Box<Expression>,
    pub name: Token,
}

#[derive(PartialEq, Clone, Debug)]
pub struct IndexExpr {
    pub object: Box<Expression>,
    pub bracket: Token,
    pub index: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct SliceExpr {
    pub object: Box<Expression>,
    pub bracket: Token,
    pub start: Option<Box<Expression>>,
    pub end: Option<Box<Expression>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct GroupingExpr {
    pub expression: Box<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct LiteralExpr {
    pub value: Option<Object>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct InterpolatedExpr {
    pub parts: Vec<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct ArrayExpr {
    pub elements: Vec<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TupleExpr {
    pub elements: Vec<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct StructInitExpr {
    pub name: Token,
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
}

#[derive(PartialEq, Clone, Debug)]
pub struct FieldInit {
    pub name: Token,
    pub value: Option<Expression>,
}

#[derive(Clone)]
pub struct ExpressionKey(pub Rc<Expression>);

impl PartialEq for ExpressionKey {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ExpressionKey {}

impl Hash for ExpressionKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // hash the pointer address
        (&*self.0 as *const Expression).hash(state);
    }
}

