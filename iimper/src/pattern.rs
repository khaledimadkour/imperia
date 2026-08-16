use crate::datatype::Path;
use crate::token::Token;
use crate::expression::Expression as Expr;

#[derive(PartialEq, Clone, Debug)]
pub enum Pattern {
    Wildcard,
    Literal(LiteralPattern),
    Capture(CapturePattern),
    Struct(StructPattern),
    TupleVariant(TupleVariantPattern),
    Tuple(TuplePattern),
}

impl Pattern {
    pub fn accept<T>(&self, visitor: &mut dyn Visitor<T>) -> T {
        match self {
            Pattern::Wildcard => visitor.visit_wildcard_pattern(),
            Pattern::Literal(expr) => visitor.visit_literal_pattern(expr),
            Pattern::Capture(expr) => visitor.visit_capture_pattern(expr),
            Pattern::Struct(expr) => visitor.visit_struct_pattern(expr),
            Pattern::TupleVariant(expr) => visitor.visit_tuplevariant_pattern(expr),
            Pattern::Tuple(expr) => visitor.visit_tuple_pattern(expr),
        }
    }
}
pub trait Visitor<T> {
    fn visit_wildcard_pattern(&mut self) -> T;
    fn visit_literal_pattern(&mut self, pattern: &LiteralPattern) -> T;
    fn visit_capture_pattern(&mut self, pattern: &CapturePattern) -> T;
    fn visit_struct_pattern(&mut self, pattern: &StructPattern) -> T;
    fn visit_tuplevariant_pattern(&mut self, pattern: &TupleVariantPattern) -> T;
    fn visit_tuple_pattern(&mut self, pattern: &TuplePattern) -> T;
}

#[derive(PartialEq, Clone, Debug)]
pub struct LiteralPattern {
    pub value: Expr,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CapturePattern {
    pub path: Path,
}

#[derive(PartialEq, Clone, Debug)]
pub struct StructPattern {
    pub name: Token,
    pub fields: Vec<FieldPattern>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TupleVariantPattern {
    pub name: Token,
    pub elements: Vec<Pattern>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TuplePattern {
    pub elements: Vec<Pattern>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct FieldPattern {
    pub name: Token,
    pub pattern: Option<Pattern>,
}

