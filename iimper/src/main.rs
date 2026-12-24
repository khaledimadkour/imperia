use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    process::exit,
};

use iimper::Imperia;

const USAGE: &str = "Usage: iimper [script]";

/// Prints the command-line help text.
fn print_help() {
    println!("Imperia programming language interpreter\n");
    println!("{USAGE}\n");
    println!("Arguments:");
    println!("  [script]             Run an Imperia source file\n");
    println!("Options:");
    println!("  -h, --help           Print this help message");
    println!("  -V, --version        Print version information");
}

/// Prints a usage error and exits with EX_USAGE.
fn usage_error(message: Option<&str>) -> ! {
    if let Some(message) = message {
        eprintln!("iimper: {message}");
    }
    eprintln!("{USAGE}");
    eprintln!("Try 'iimper --help' for more information.");
    exit(64); // Sysexit code EX_USAGE
}

/// The main entry point for the Imperia interpreter.
fn main() {
    let args: Vec<String> = env::args().collect();

    match args.as_slice() {
        // e.g. ```iimper```
        [_] => run_prompt(),
        [_, flag] if flag == "-h" || flag == "--help" => print_help(),
        [_, flag] if flag == "-V" || flag == "--version" => {
            println!("iimper {}", env!("CARGO_PKG_VERSION"));
        }
        [_, script] if script != "-" && script.starts_with('-') => {
            usage_error(Some(&format!("unknown option '{script}'")));
        }
        // e.g. ```iimper example.impr```
        [_, script] => run_file(script),
        _ => usage_error(None),
    }
}

/// Runs the Imperia file
fn run_file(path: &str) {
    let mut imperia = Imperia::new(false);

    imperia.set_script_dir(
        std::path::Path::new(path)
            .parent()
            .map(|parent| parent.to_path_buf()),
    );
    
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
    
    imperia.run(&contents, path);

    if imperia.had_runtime_error() {
        exit(70); /* Sysexit code EX_SOFTWARE */
    }
    if imperia.had_error() {
        exit(65); /* Sysexit code EX_DATAERR */
    }
}

/// Runs the REPL
fn run_prompt() {
    let mut imperia = Imperia::new(true);
    loop {
        print!(">> ");

        io::stdout().flush().unwrap();

        let mut line = String::new();
        match io::stdin().read_line(&mut line) {
            Err(_) | Ok(0) => break, // EOF
            Ok(_) => (),
        };

        imperia.run(&line, "<stdin>");
    }
}
