use std::sync::Arc;

use crate::{
    error::{ParseError, RuntimeError, TypeError},
    token::{SourceFile, Token},
};

/// Represents the kind of diagnostic, either compile-time or runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    Compile,
    Runtime,
}

/// Represents a single diagnostic entry, including its kind, location, message, and optional source file.
#[derive(Clone, Debug)]
pub struct DiagnosticEntry {
    pub kind: DiagnosticKind,
    pub line: u32,
    pub column: Option<u32>,
    pub length: usize,
    pub message: String,
    pub source: Option<Arc<SourceFile>>,
}

/// Represents a collection of diagnostic entries, allowing for error reporting and management.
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

/// Prints one diagnostic with its source line and an underline below the token.
pub(crate) fn render(entry: &DiagnosticEntry) {
    let line = entry.line;
    let column = entry.column;
    let length = entry.length;
    let message = entry.message.as_str();
    let source = entry.source.clone();

        let color = std::io::IsTerminal::is_terminal(&std::io::stderr());
        let (bold, red, blue, reset) = if color {
            ("\x1b[1m", "\x1b[31m", "\x1b[34m", "\x1b[0m")
        } else {
            ("", "", "", "")
        };

        eprintln!("{}{}error{}: {}", bold, red, reset, message);

        let name = source
            .as_ref()
            .map(|source| source.name.clone())
            .unwrap_or_else(|| "<script>".to_string());
        
        match column {
            Some(column) if column > 0 => eprintln!("{} --> {}:{}:{}", blue, name, line, column),
            _ => eprintln!("{} --> {}:{}", blue, name, line),
        }

        let Some(source) = source else { return; };
        let Some(text) = source.text.split('\n').nth(line.saturating_sub(1) as usize) else { return; };

        let text = text.trim_end_matches('\r');
        let number = line.to_string();
        let gutter = " ".repeat(number.len());

        eprintln!("{}{} |{}", blue, gutter, reset);
        eprintln!("{}{} |{} {}", blue, number, reset, text);

        if let Some(column) = column && column > 0 {
            let display_width = |c| if c == '\t' { 4 } else { 1 };

            let prefix: usize = text
                .chars()
                .take(column as usize - 1)
                .map(display_width)
                .sum();
            
            let width: usize = text
                .chars()
                .skip(column as usize - 1)
                .scan(0, |bytes, character| {
                    if *bytes >= length.max(1) {
                        return None;
                    }
                    *bytes += character.len_utf8();
                    Some(character)
                })
                .map(display_width)
                .sum::<usize>()
                .max(1);
            
            eprintln!(
                "{}{} |{} {}{}{}{}",
                blue,
                gutter,
                reset,
                " ".repeat(prefix),
                red,
                "^".repeat(width),
                reset
            );
        }
    }
