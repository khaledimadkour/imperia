#![deny(unsafe_code)]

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
#[allow(unsafe_code)]
mod loader;
mod module_loader;
mod native;
mod parser;
mod pattern;
mod program;
pub use loader::plugin_abi;
mod resolver;
mod statement;
mod token;
mod token_type;

pub use class::{ClassData, NativeClass as Class, NativeInstance as Instance};
pub use datatype::{DataType, Path as TypePath, PrimitiveDataType};
pub use diagnostics::{DiagnosticEntry, DiagnosticKind};
pub use environment::Env as Environment;
pub use error::{ControlFlowSignal, Diagnostic, ExecOutcome, ParseError, RuntimeError, TypeError};
pub use function::{BoundMethod, Function};
pub use interner::{Interner, SharedInterner, Symbol};
pub use interpreter::Interpreter;
pub use module_loader::{ModuleId, ModuleLoader};
pub use native::{FromObject, IntoObject, Module, NativeFunction};
pub use program::CheckedProgram;
pub use plugin_abi::{AbiSlice, AbiValue, HostApi, PluginDescriptor};
pub use token::{ForeignValue, Object as Value, SourceFile, Token};

use std::{path::PathBuf, sync::Arc};

use crate::{
    diagnostics::Diagnostics,
    lexer::Lexer,
    parser::Parser,
    resolver::{Resolver, ResolverState},
};

pub struct Imperia {
    is_repl: bool,
    had_error: bool,
    had_runtime_error: bool,
    script_dir: Option<PathBuf>,
    interpreter: Interpreter,
    resolver_state: ResolverState,
    diagnostics: Vec<DiagnosticEntry>,
}

impl Imperia {
    pub fn new(is_repl: bool) -> Self {
        Self {
            is_repl,
            had_error: false,
            had_runtime_error: false,
            script_dir: None,
            interpreter: Interpreter::new(is_repl),
            resolver_state: ResolverState::default(),
            diagnostics: Vec::new(),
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

    pub fn take_diagnostics(&mut self) -> Vec<DiagnosticEntry> {
        std::mem::take(&mut self.diagnostics)
    }

    pub fn set_script_dir(&mut self, dir: Option<PathBuf>) {
        self.script_dir = dir;
    }

    pub fn register_native_module(&mut self, module: Module) -> Result<(), String> {
        self.interpreter.register_native_module(module)
    }

    /// Loads a trusted native plugin from a shared library.
    ///
    /// Native plugins run in-process with the same privileges as Imperia.
    pub fn load_native_plugin(&mut self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        self.interpreter.load_native_plugin(path)
    }

    /// Scans the tokens and outputs them using the Lexer
    pub fn run(&mut self, source: &str, name: &str) {
        self.had_error = false;
        self.had_runtime_error = false;
        self.diagnostics.clear();
        let Self {
            is_repl,
            script_dir,
            interpreter,
            resolver_state,
            ..
        } = self;
        let mut diagnostics = Diagnostics::default();
        Self::run_with_interpreter(
            source,
            name,
            *is_repl,
            script_dir.as_deref(),
            interpreter,
            resolver_state,
            &mut diagnostics,
        );
        self.render_diagnostics(&mut diagnostics);
    }

    fn run_with_interpreter(
        source: &str,
        name: &str,
        is_repl: bool,
        script_dir: Option<&std::path::Path>,
        interpreter: &mut Interpreter,
        resolver_state: &mut ResolverState,
        diagnostics: &mut Diagnostics,
    ) {
        let lexer: Lexer = Lexer::with_interner(source, name, interpreter.interner());
        let tokens = lexer.scan_tokens(diagnostics);
        if !diagnostics.is_empty() {
            return;
        }
        let mut parser: Parser = Parser::new(tokens);
        let statements = match parser.parse(diagnostics, is_repl) {
            Ok(s) => s,
            _ => return,
        };
        if let Some(directory) = script_dir {
            interpreter.add_library_root(directory.to_path_buf());
        }
        let mut fresh_resolver_state = ResolverState::default();
        let resolver_state = if is_repl {
            resolver_state
        } else {
            &mut fresh_resolver_state
        };
        let mut resolver = Resolver::new(diagnostics, interpreter, resolver_state, is_repl);
        let program = resolver.resolve_statements(&statements);
        drop(resolver);
        if !diagnostics.is_empty() {
            return;
        }
        if let Err(error) = interpreter.interpret(program) {
            match error {
                ExecOutcome::Diagnostic(Diagnostic::Runtime(e)) => diagnostics.runtime_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Type(e)) => diagnostics.type_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Parse(e)) => diagnostics.parse_error(e),
                ExecOutcome::ControlFlow(_) => (),
            }
        }
    }

    fn render_diagnostics(&mut self, diagnostics: &mut Diagnostics) {
        for diagnostic in diagnostics.drain() {
            self.diagnostics.push(diagnostic.clone());
            match diagnostic.kind {
                DiagnosticKind::Compile => self.had_error = true,
                DiagnosticKind::Runtime => self.had_runtime_error = true,
            }
            self.report_at(
                diagnostic.line,
                diagnostic.column,
                diagnostic.length,
                &diagnostic.message,
                diagnostic.source.clone(),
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
