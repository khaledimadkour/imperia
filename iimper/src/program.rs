use crate::statement::{Statement, order_statements};

/// The output of the resolver: statements ordered so that runtime
/// execution never has to reorder declarations, plus the resolved
/// metadata written into the AST (variable slots).
#[derive(Debug, Clone)]
pub struct CheckedProgram {
    statements: Vec<Statement>,
}

impl CheckedProgram {
    pub fn new(statements: Vec<Statement>) -> Self {
        Self {
            statements: order_statements(&statements),
        }
    }

    pub fn statements(&self) -> &[Statement] {
        &self.statements
    }

    pub(crate) fn into_statements(self) -> Vec<Statement> {
        self.statements
    }
}
