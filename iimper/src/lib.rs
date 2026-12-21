mod callable;
mod class;
mod datatype;
mod diagnostics;
mod environment;
mod error;
mod expression;
mod function;
mod interner;
mod interpreter;
mod lexer;
mod module_loader;
mod native;
mod parser;
mod pattern;
mod resolver;
mod statement;
mod token;
mod token_type;

pub use class::{
    ClassData, NativeClass, NativeClass as Class, NativeInstance, NativeInstance as Instance,
};
pub use datatype::{DataType, Path as TypePath, PrimitiveDataType};
pub use environment::Env as Environment;
pub use error::{ControlFlowSignal, Diagnostic, ExecOutcome, ParseError, RuntimeError, TypeError};
pub use function::{BoundMethod, Function};
pub use interner::Symbol;
pub use interpreter::Interpreter;
pub use module_loader::{ModuleId, ModuleLoader};
pub use native::{FromObject, IntoObject, Module, NativeFunction};
pub use token::{ForeignValue, Object, Object as Value, Token};

use std::{path::PathBuf, sync::Arc};

use crate::{
    diagnostics::{DiagnosticKind, Diagnostics},
    lexer::Lexer,
    parser::Parser,
    resolver::{Resolver, ResolverState},
    token::SourceFile,
};

pub struct Imperia {
    is_repl: bool,
    had_error: bool,
    had_runtime_error: bool,
    script_dir: Option<PathBuf>,
    interpreter: Option<Interpreter>,
    resolver_state: ResolverState,
}

impl Imperia {
    pub fn new(is_repl: bool) -> Self {
        Self {
            is_repl,
            had_error: false,
            had_runtime_error: false,
            script_dir: None,
            interpreter: Some(Interpreter::new(is_repl)),
            resolver_state: ResolverState::default(),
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
        let mut diagnostics = Diagnostics::default();
        let lexer: Lexer = Lexer::with_interner(source, name, interpreter.interner());
        let tokens = lexer.scan_tokens(&mut diagnostics);
        if !diagnostics.is_empty() {
            self.render_diagnostics(&mut diagnostics);
            return;
        }
        let mut parser: Parser = Parser::new(tokens);
        let statements = match parser.parse(&mut diagnostics, self.is_repl) {
            Ok(s) => s,
            _ => {
                self.render_diagnostics(&mut diagnostics);
                return;
            }
        };
        if let Some(directory) = &self.script_dir {
            interpreter.add_library_root(directory.clone());
        }
        let mut resolver_state = if self.is_repl {
            self.resolver_state.clone()
        } else {
            ResolverState::default()
        };
        let mut resolver: Resolver = Resolver::new(
            &mut diagnostics,
            interpreter,
            &mut resolver_state,
            self.is_repl,
        );
        resolver.resolve_statements(&statements);
        drop(resolver);
        if !diagnostics.is_empty() {
            self.render_diagnostics(&mut diagnostics);
            return;
        }
        if self.is_repl {
            self.resolver_state = resolver_state;
        }
        if let Err(error) = interpreter.interpret(statements) {
            match error {
                ExecOutcome::Diagnostic(Diagnostic::Runtime(e)) => diagnostics.runtime_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Type(e)) => diagnostics.type_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Parse(e)) => diagnostics.parse_error(e),
                ExecOutcome::ControlFlow(_) => (),
            }
        }
        self.render_diagnostics(&mut diagnostics);
    }

    fn render_diagnostics(&mut self, diagnostics: &mut Diagnostics) {
        for diagnostic in diagnostics.drain() {
            match diagnostic.kind {
                DiagnosticKind::Compile => self.had_error = true,
                DiagnosticKind::Runtime => self.had_runtime_error = true,
            }
            self.report_at(
                diagnostic.line,
                diagnostic.column,
                diagnostic.length,
                &diagnostic.message,
                diagnostic.source,
            );
        }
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
