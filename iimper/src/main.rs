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
    println!("{USAGE}");
    println!("       iimper --plugin <path> [script]\n");
    println!("Arguments:");
    println!("  [script]             Run an Imperia source file\n");
    println!("Options:");
    println!("  --plugin <path>      Load a native plugin library or plugin directory");
    println!("                       (may be repeated; trusted code runs in-process)");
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

/// Loads explicit `--plugin` arguments before running a script or the REPL.
fn load_plugins(imperia: &mut Imperia, plugins: &[String]) {
    for plugin in plugins {
        if let Err(error) = imperia.load_native_plugin(plugin) {
            eprintln!("PluginError: {error}");
            exit(70); // Sysexit code EX_SOFTWARE
        }
    }
}

/// The main entry point for the Imperia interpreter.
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut plugins = Vec::new();
    let mut script: Option<String> = None;
    let mut options = true;
    let mut index = 0;

    while index < args.len() {
        let argument = &args[index];
        if options && argument == "--" {
            options = false;
            index += 1;
            continue;
        }
        if options && (argument == "-h" || argument == "--help") {
            print_help();
            return;
        }
        if options && (argument == "-V" || argument == "--version") {
            println!("iimper {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        if options && argument == "--plugin" {
            index += 1;
            let Some(path) = args.get(index).filter(|path| !path.is_empty()) else {
                usage_error(Some("option '--plugin' requires a path"));
            };
            plugins.push(path.clone());
            index += 1;
            continue;
        }
        if options
            && let Some(path) = argument.strip_prefix("--plugin=")
        {
            if path.is_empty() {
                usage_error(Some("option '--plugin' requires a path"));
            }
            plugins.push(path.to_string());
            index += 1;
            continue;
        }
        if options && argument != "-" && argument.starts_with('-') {
            usage_error(Some(&format!("unknown option '{argument}'")));
        }
        if script.is_some() {
            usage_error(None);
        }
        script = Some(argument.clone());
        index += 1;
    }

    match script {
        Some(path) => run_file(&path, &plugins),
        None => run_prompt(&plugins),
    }
}

/// Runs the Imperia file
fn run_file(path: &str, plugins: &[String]) {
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

    let mut imperia = Imperia::new(false);
    imperia.set_script_dir(
        std::path::Path::new(path)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| parent.to_path_buf()),
    );
    load_plugins(&mut imperia, plugins);

    imperia.run(&contents, path);

    if imperia.had_runtime_error() {
        exit(70); /* Sysexit code EX_SOFTWARE */
    }
    if imperia.had_error() {
        exit(65); /* Sysexit code EX_DATAERR */
    }
}

/// Runs the REPL
fn run_prompt(plugins: &[String]) {
    let mut imperia = Imperia::new(true);
    load_plugins(&mut imperia, plugins);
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
