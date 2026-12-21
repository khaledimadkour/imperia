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

pub use interpreter::Interpreter;
pub use native::{Module, NativeFunction};
pub use token::{Object, Token};

use std::{path::PathBuf, sync::Arc};

use crate::{
    error::{Diagnostic, ExecOutcome, RuntimeError, TypeError},
    lexer::Lexer,
    parser::Parser,
    resolver::Resolver,
    token::SourceFile,
};

pub struct Imperia {
    is_repl: bool,
    had_error: bool,
    had_runtime_error: bool,
    script_dir: Option<PathBuf>,
    sources: Vec<Arc<SourceFile>>,
    interpreter: Option<Interpreter>,
}

impl Imperia {
    pub fn new(is_repl: bool) -> Self {
        Self {
            is_repl,
            had_error: false,
            had_runtime_error: false,
            script_dir: None,
            sources: vec![],
            interpreter: Some(Interpreter::new(is_repl)),
        }
    }

    pub fn is_repl(&self) -> bool {
        self.is_repl
    }

    pub fn had_error(&self) -> bool {
        self.had_error
    }

    pub fn had_runtime_error(&self) -> bool {
        self.had_runtime_error
    }

    pub fn set_script_dir(&mut self, dir: Option<PathBuf>) {
        self.script_dir = dir;
    }

    pub fn register_native_module(&mut self, module: Module) -> Result<(), String> {
        self.interpreter
            .as_mut()
            .expect("interpreter is unavailable while running a script")
            .register_native_module(module)
    }

    /// Scans the tokens and outputs them using the Lexer
    pub fn run(&mut self, source: &str, name: &str) {
        self.had_error = false;
        self.had_runtime_error = false;
        let mut interpreter = self
            .interpreter
            .take()
            .expect("interpreter is already running a script");
        self.run_with_interpreter(source, name, &mut interpreter);
        self.interpreter = Some(interpreter);
    }

    fn run_with_interpreter(&mut self, source: &str, name: &str, interpreter: &mut Interpreter) {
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
        if let Some(directory) = &self.script_dir {
            interpreter.add_library_root(directory.clone());
        }
        let mut resolver: Resolver = Resolver::new(self, interpreter);
        resolver.resolve_statements(&statements);
        if self.had_error {
            return;
        }
        if let Err(error) = interpreter.interpret(self, statements) {
            match error {
                ExecOutcome::Diagnostic(Diagnostic::Runtime(e)) => self.runtime_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Type(e)) => self.type_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Parse(_)) | ExecOutcome::ControlFlow(_) => (),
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

    fn token_error(&mut self, token: &Token, message: &str) {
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
        self.report_at(
            name.line,
            Some(name.column),
            name.length,
            &message,
            name.source,
        );
        self.had_runtime_error = true;
    }

    fn type_error(&mut self, error: TypeError) {
        let TypeError { name, message } = error;
        self.report_at(
            name.line,
            Some(name.column),
            name.length,
            &message,
            name.source,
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
}
