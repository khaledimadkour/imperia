use std::{
    env, fs, io::{self, ErrorKind, Write}, process::exit
};

use crate::{lexer::Lexer, token::Token};

mod token_type;
mod token;
mod lexer;
mod expression;
mod pattern;
mod statement;
mod datatype;

pub struct Imperia {
    had_error: bool
}

impl Imperia {
    fn main() {
        let mut imperia = Imperia {had_error: false};
        let args: Vec<String> = env::args().collect();

        if args.len() > 2 {
            println!("Usage: iimper [script]");
            exit(64); // Sysexit code EX_USAGE
        } else if args.len() == 2 {
            // e.g. ```iimper example.impr```
            imperia.run_file(&args[1])
        } else {
            // e.g. ```iimper```
            imperia.run_prompt();
        }
    }

    /// Runs the Imperia file
    fn run_file(&mut self, path: &str) {
        let contents = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                let message = match e.kind() {
                    ErrorKind::NotFound => "File not found".to_string(),
                    ErrorKind::PermissionDenied => "Permission denied".to_string(),
                    _ => e.to_string(),
                };
                eprintln!("FileError: {}", message);
                exit(66); // Sysexit code EX_NOINPUT
            }
        };
        self.run(&contents);

        if self.had_error { exit(65); /* Sysexit code EX_DATAERR */ }
    }

    /// Runs the REPL
    fn run_prompt(&mut self) {

        loop {
            print!(">> ");

            io::stdout().flush().unwrap();
            
            let mut line = String::new();
            match io::stdin().read_line(&mut line) {
                Err(_) | Ok(0) => break, // EOF
                Ok(_) => (),
            };

            self.run(&line);
            self.had_error = false;
        }
    }

    /// Scans the tokens and outputs them using the Lexer
    fn run(&mut self, source: &str) {
        let lexer: Lexer = Lexer::new(source.chars().collect());
        let tokens: Vec<Token> = lexer.scan_tokens(self);

        for token in tokens {
            println!("{:?}", token);
        }
    }

    fn error(&mut self, line: u32, message: &str) {
        self.report(line, "", message);
    }

    /// Prints error and its location
    fn report(&mut self, line: u32, place: &str, message: &str) {
        eprintln!("[line {}] Error {}: {}", line, place, message);
        self.had_error = true;
    }
}

fn main() { Imperia::main(); }