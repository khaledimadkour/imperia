use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    process::exit,
};

use iimper::Imperia;

/// The main entry point for the Imperia interpreter.
fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() > 2 {
        println!("Usage: iimper [script]");
        exit(64); // Sysexit code EX_USAGE
    } else if args.len() == 2 {
        // e.g. ```iimper example.impr```
        run_file(&args[1])
    } else {
        // e.g. ```iimper```
        run_prompt();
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
