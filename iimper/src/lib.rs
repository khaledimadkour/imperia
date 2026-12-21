
mod callable;
mod class;
mod datatype;
mod environment;
mod error;
mod expression;
mod function;
mod interpreter;
mod lexer;
mod native;
mod parser;
mod pattern;
mod resolver;
mod statement;
mod token;
mod token_type;

use std::{path::PathBuf, sync::Arc};

use crate::{
    error::{Error, RuntimeError, TypeError},
    interpreter::Interpreter,
    lexer::Lexer,
    parser::Parser,
    resolver::Resolver,
    token::{SourceFile, Token},
};

pub struct Imperia {
    pub is_repl: bool,
    pub had_error: bool,
    pub had_runtime_error: bool,
    script_dir: Option<PathBuf>,
    sources: Vec<Arc<SourceFile>>,
}

impl Imperia {

    pub fn new(is_repl: bool) -> Self {
        Self {
            is_repl,
            had_error: false,
            had_runtime_error: false,
            script_dir: None,
            sources: vec![],
        }
    }

    pub fn set_script_dir(&mut self, dir: Option<PathBuf>) {
        self.script_dir = dir;
    }

    /// Scans the tokens and outputs them using the Lexer
    pub fn run(&mut self, source: &str, name: &str) {
        self.sources.clear();
        self.sources.push(Arc::new(SourceFile::new(name, source)));
        let lexer: Lexer = Lexer::new(source.chars().collect(), name);
        let tokens: Vec<Token> = lexer.scan_tokens(self);
        if self.had_error {
            return;
        }
        let mut parser: Parser = Parser::new(tokens);
        let statements = match parser.parse(self) {
            Ok(s) => s,
            _ => {
                self.had_error = true;
                return;
            }
        };
        let mut interpreter: Interpreter = Interpreter::new(self.is_repl);
        if let Some(directory) = &self.script_dir {
            interpreter.add_library_root(directory.clone());
        }
        let mut resolver: Resolver = Resolver::new(self, &mut interpreter);
        resolver.resolve_statements(&statements);
        if self.had_error {
            self.had_error = true;
            return;
        }
        if let Err(error) = interpreter.interpret(self, statements) {
            match error {
                Error::Runtime(e) => self.runtime_error(*e),
                Error::Type(e) => self.type_error(*e),
                _ => (),
            }
        }
    }

    pub fn push_source(&mut self, name: impl Into<String>, text: impl Into<String>) {
        self.sources.push(Arc::new(SourceFile::new(name, text)));
    }

    pub fn pop_source(&mut self) {
        if self.sources.len() > 1 {
            self.sources.pop();
        }
    }

    fn error(&mut self, line: u32, column: u32, message: &str) {
        self.report_at(line, Some(column), 1, message, None);
        self.had_error = true;
    }

    fn token_error(&mut self, token: Token, message: &str) {
        let source = token.source().cloned();
        self.report_at(
            token.line(),
            Some(token.column()),
            token.length(),
            message,
            source,
        );
        self.had_error = true;
    }

    fn runtime_error(&mut self, error: RuntimeError) {
        let RuntimeError { name, message, .. } = error;
        let source = name.source().cloned();
        self.report_at(
            name.line(),
            Some(name.column()),
            name.length(),
            &message,
            source,
        );
        self.had_runtime_error = true;
    }

    fn type_error(&mut self, error: TypeError) {
        let TypeError { name, message } = error;
        let source = name.source().cloned();
        self.report_at(
            name.line(),
            Some(name.column()),
            name.length(),
            &message,
            source,
        );
        self.had_runtime_error = true;
    }

    /// Prints an error diagnostic with its source line and a caret under the token.
    fn report_at(
        &mut self,
        line: u32,
        column: Option<u32>,
        length: usize,
        message: &str,
        source: Option<Arc<SourceFile>>,
    ) {
        let color = std::io::IsTerminal::is_terminal(&std::io::stderr());
        let (bold, red, blue, reset) = if color {
            ("\x1b[1m", "\x1b[31m", "\x1b[34m", "\x1b[0m")
        } else {
            ("", "", "", "")
        };

        eprintln!("{}{}error{}: {}", bold, red, reset, message);

        let source = source.or_else(|| self.sources.last().cloned());
        let name = source
            .as_ref()
            .map(|source| source.name.clone())
            .unwrap_or_else(|| "<script>".to_string());
        match column {
            Some(column) if column > 0 => eprintln!("{} --> {}:{}:{}", blue, name, line, column),
            _ => eprintln!("{} --> {}:{}", blue, name, line),
        }

        let Some(source) = source else {
            return;
        };
        let Some(text) = source.text.split('\n').nth(line.saturating_sub(1) as usize) else {
            return;
        };
        let text = text.trim_end_matches('\r');
        let number = line.to_string();
        let gutter = " ".repeat(number.len());

        eprintln!("{}{} |{}", blue, gutter, reset);
        eprintln!("{}{} |{} {}", blue, number, reset, text);

        if let Some(column) = column
            && column > 0
        {
            let display_width = |c| if c == '\t' { 4 } else { 1 };

            let prefix: usize = text
                .chars()
                .take(column as usize - 1)
                .map(display_width)
                .sum();
            let width: usize = text
                .chars()
                .skip(column as usize - 1)
                .take(length.max(1))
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
}