use crate::expression::Expression;
use crate::datatype::Path;
use crate::token::Token;
use std::sync::Arc;

#[derive(PartialEq, Clone, Debug)]
pub enum Pattern {
    Wildcard,
    Literal(LiteralPattern),
    Capture(CapturePattern),
    Struct(StructPattern),
    TupleVariant(TupleVariantPattern),
    Tuple(TuplePattern),
}

#[derive(PartialEq, Clone, Debug)]
pub struct LiteralPattern {
    pub value: Arc<Expression>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct CapturePattern {
    pub path: Path,
}

#[derive(PartialEq, Clone, Debug)]
pub struct StructPattern {
    pub name: Path,
    pub fields: Vec<FieldPattern>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TupleVariantPattern {
    pub name: Path,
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

