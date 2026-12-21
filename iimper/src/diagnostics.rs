use std::sync::Arc;

use crate::{
    error::{ParseError, RuntimeError, TypeError},
    token::{SourceFile, Token},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    Compile,
    Runtime,
}

#[derive(Clone, Debug)]
pub struct DiagnosticEntry {
    pub kind: DiagnosticKind,
    pub line: u32,
    pub column: Option<u32>,
    pub length: usize,
    pub message: String,
    pub source: Option<Arc<SourceFile>>,
}

#[derive(Default)]
pub(crate) struct Diagnostics {
    entries: Vec<DiagnosticEntry>,
}

impl Diagnostics {
    pub fn error(
        &mut self,
        line: u32,
        column: u32,
        message: impl Into<String>,
        source: Option<Arc<SourceFile>>,
    ) {
        self.push(
            DiagnosticKind::Compile,
            line,
            Some(column),
            1,
            message,
            source,
        );
    }

    pub fn token_error(&mut self, token: &Token, message: impl Into<String>) {
        self.push(
            DiagnosticKind::Compile,
            token.line(),
            Some(token.column()),
            token.length(),
            message,
            token.source().cloned(),
        );
    }

    pub fn parse_error(&mut self, error: ParseError) {
        let (line, column, length, source) = match &error.token {
            Some(token) => (
                token.line(),
                Some(token.column()),
                token.length(),
                token.source().cloned(),
            ),
            None => (1, None, 1, None),
        };
        self.push(
            DiagnosticKind::Compile,
            line,
            column,
            length,
            error.message,
            source,
        );
    }

    pub fn runtime_error(&mut self, error: RuntimeError) {
        let location = error.name;
        self.push(
            DiagnosticKind::Runtime,
            location.line,
            Some(location.column),
            location.length,
            error.message,
            location.source,
        );
    }

    pub fn type_error(&mut self, error: TypeError) {
        let location = error.name;
        self.push(
            DiagnosticKind::Runtime,
            location.line,
            Some(location.column),
            location.length,
            error.message,
            location.source,
        );
    }

    pub fn checkpoint(&self) -> usize {
        self.entries.len()
    }

    pub fn rollback(&mut self, checkpoint: usize) {
        self.entries.truncate(checkpoint);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = DiagnosticEntry> + '_ {
        self.entries.drain(..)
    }

    fn push(
        &mut self,
        kind: DiagnosticKind,
        line: u32,
        column: Option<u32>,
        length: usize,
        message: impl Into<String>,
        source: Option<Arc<SourceFile>>,
    ) {
        self.entries.push(DiagnosticEntry {
            kind,
            line,
            column,
            length,
            message: message.into(),
            source,
        });
    }
}
