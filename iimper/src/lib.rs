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
mod resolver;
mod statement;
mod stdlib;
mod token;
mod token_type;

pub use loader::plugin_abi;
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

use std::path::PathBuf;

use crate::{
    diagnostics::Diagnostics,
    lexer::Lexer,
    parser::Parser,
    resolver::{Resolver, ResolverState},
};

/// The main Imperia interpreter struct that manages the state of the interpreter.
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

    // Getters
    pub fn is_repl(&self) -> bool { self.is_repl }
    pub fn had_error(&self) -> bool { self.had_error }
    pub fn had_runtime_error(&self) -> bool { self.had_runtime_error }

    /// Returns the diagnostics collected during the last run and clears the internal diagnostics vector.
    pub fn take_diagnostics(&mut self) -> Vec<DiagnosticEntry> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Script directory setter
    pub fn set_script_dir(&mut self, dir: Option<PathBuf>) { self.script_dir = dir; }

    /// Adds a directory (or plugin file) to the lazy native-plugin search roots.
    pub fn add_plugin_root(&mut self, directory: impl Into<PathBuf>) {
        self.interpreter.add_plugin_root(directory.into());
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

    /// Runs the Imperia source code, collecting diagnostics and reporting them to stderr.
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

    /// Runs the Imperia source code with a given interpreter and resolver state, collecting diagnostics.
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
        if !diagnostics.is_empty() { return; }

        let mut parser: Parser = Parser::new(tokens);
        let statements = match parser.parse(diagnostics, is_repl) {
            Ok(s) => s,
            _ => return,
        };

        // If the script directory is set, add it as a library and plugin root
        // for module resolution. A `plugins/` subdirectory is also searched.
        if let Some(directory) = script_dir
            && !directory.as_os_str().is_empty()
        {
            interpreter.add_library_root(directory.to_path_buf());
            interpreter.add_plugin_root(directory.to_path_buf());
            let plugins = directory.join("plugins");
            if plugins.is_dir() {
                interpreter.add_plugin_root(plugins);
            }
        }
        
        // If we're running in REPL mode, we want to preserve the resolver state across runs.
        // Otherwise, we create a fresh resolver state for each run.
        let mut fresh_resolver_state = ResolverState::default();
        let resolver_state = if is_repl {
            resolver_state
        } else {
            &mut fresh_resolver_state
        };
        
        let mut resolver = Resolver::new(diagnostics, interpreter, resolver_state, is_repl);
        let program = resolver.resolve_statements(&statements);
        drop(resolver);

        if !diagnostics.is_empty() { return; }

        if let Err(error) = interpreter.interpret(program) {
            match error {
                ExecOutcome::Diagnostic(Diagnostic::Runtime(e)) => diagnostics.runtime_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Type(e))       => diagnostics.type_error(e),
                ExecOutcome::Diagnostic(Diagnostic::Parse(e))     => diagnostics.parse_error(e),
                ExecOutcome::ControlFlow(_) => (),
            }
        }
    }

    /// Renders the collected diagnostics to stderr and updates the error flags.
    fn render_diagnostics(&mut self, diagnostics: &mut Diagnostics) {
        for diagnostic in diagnostics.drain() {
            self.diagnostics.push(diagnostic.clone());
            match diagnostic.kind {
                DiagnosticKind::Compile => self.had_error = true,
                DiagnosticKind::Runtime => self.had_runtime_error = true,
            }
            crate::diagnostics::render(&diagnostic);
        }
    }

}
