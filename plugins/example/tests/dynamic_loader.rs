use iimper::{DiagnosticKind, Imperia, Module};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

fn profile_directory() -> PathBuf {
    let executable = std::env::current_exe().expect("test executable path");
    let deps_directory = executable.parent().expect("test deps directory");
    deps_directory
        .parent()
        .expect("target profile directory")
        .to_path_buf()
}

fn plugin_library() -> PathBuf {
    let profile_directory = profile_directory();
    let deps_directory = profile_directory.join("deps");
    let filename = format!(
        "{}iimper_example_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );

    // Prefer Cargo's freshly built test artifact in `deps`. A top-level
    // artifact can be stale when only `cargo test` was rerun after edits.
    let directories = [&deps_directory, &profile_directory];
    let library = directories
        .iter()
        .map(|directory| directory.join(&filename))
        .find(|path| path.is_file())
        .or_else(|| {
            directories
                .iter()
                .flat_map(fs::read_dir)
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .find(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("libiimper_example_plugin-")
                                && name.ends_with(std::env::consts::DLL_SUFFIX)
                        })
                })
        });
    library.unwrap_or_else(|| {
        panic!(
            "could not find built plugin library under {}",
            profile_directory.display()
        )
    })
}

#[test]
fn loads_v1_plugin_and_round_trips_foreign_and_callable_handles() {
    let mut session = Imperia::new(false);
    session
        .load_native_plugin(Path::new(&plugin_library()))
        .unwrap();

    let observed = Rc::new(RefCell::new(Vec::new()));
    let observed_by_native = Rc::clone(&observed);
    let mut capture = Module::new("Capture");
    capture.func("record", move |value: i64| {
        observed_by_native.borrow_mut().push(value);
    });
    session.register_native_module(capture).unwrap();

    session.run(
        "Program dynamic; Invoke DynamicExample; Invoke Capture; Func callback(): Int { Return 19; } Func main(): Int { Capture.record(DynamicExample.plugin_value()); Let plugin_handle: Foreign = DynamicExample.make_handle(); Capture.record(DynamicExample.read_handle(plugin_handle)); Let callback_value: Value = callback; Capture.record(DynamicExample.invoke(callback_value)); Return 0; }",
        "<dynamic-plugin-test>",
    );

    assert!(
        !session.had_error(),
        "compile diagnostics: {:?}",
        session.take_diagnostics()
    );
    assert!(
        !session.had_runtime_error(),
        "runtime diagnostics: {:?}",
        session.take_diagnostics()
    );
    assert_eq!(*observed.borrow(), [42, 73, 19]);
}

#[test]
fn plugin_failures_and_return_type_mismatches_become_runtime_diagnostics() {
    let path = plugin_library();
    for (function, expected_message) in [
        ("report_failure()", "expected plugin failure"),
        ("wrong_return()", "does not match ABI type tag"),
    ] {
        let mut session = Imperia::new(false);
        session.load_native_plugin(&path).unwrap();
        session.run(
            &format!(
                "Program dynamic; Invoke DynamicExample; Func main() {{ DynamicExample.{function}; }}"
            ),
            "<dynamic-plugin-error-test>",
        );

        assert!(session.had_runtime_error());
        let diagnostics = session.take_diagnostics();
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message.contains(expected_message))
            .expect("expected plugin failure diagnostic");
        assert_eq!(diagnostic.kind, DiagnosticKind::Runtime);
        assert_eq!(diagnostic.line, 1);
        assert!(diagnostic.column.is_some());
        assert_eq!(
            diagnostic.source.as_ref().map(|source| source.name.as_str()),
            Some("<dynamic-plugin-error-test>")
        );
    }
}

#[test]
fn plugin_failure_diagnostics_point_at_the_call_site_in_the_script() {
    let mut session = Imperia::new(false);
    session.load_native_plugin(plugin_library()).unwrap();
    let source = "Program dynamic;\nInvoke DynamicExample;\nFunc main(): Void {\n    DynamicExample.report_failure();\n}\n";
    session.run(source, "<plugin-location-test>");

    assert!(session.had_runtime_error());
    let diagnostics = session.take_diagnostics();
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("expected plugin failure"))
        .expect("expected plugin failure diagnostic");
    assert_eq!(diagnostic.kind, DiagnosticKind::Runtime);
    assert_eq!(diagnostic.line, 4);
    assert!(diagnostic.column.is_some());
    assert_eq!(
        diagnostic.source.as_ref().map(|source| source.name.as_str()),
        Some("<plugin-location-test>")
    );
}

#[test]
fn callable_handles_remain_valid_across_plugin_calls() {
    let mut session = Imperia::new(false);
    session
        .load_native_plugin(plugin_library())
        .unwrap();

    let observed = Rc::new(RefCell::new(Vec::new()));
    let observed_by_native = Rc::clone(&observed);
    let mut capture = Module::new("Capture");
    capture.func("record", move |value: i64| {
        observed_by_native.borrow_mut().push(value);
    });
    session.register_native_module(capture).unwrap();

    session.run(
        "Program persistent; Invoke DynamicExample; Invoke Capture; Func callback(): Int { Return 23; } Func main(): Int { DynamicExample.store_callback(callback); Capture.record(DynamicExample.invoke_stored()); Return 0; }",
        "<persistent-handle-test>",
    );

    assert!(
        !session.had_error(),
        "compile diagnostics: {:?}",
        session.take_diagnostics()
    );
    assert!(
        !session.had_runtime_error(),
        "runtime diagnostics: {:?}",
        session.take_diagnostics()
    );
    assert_eq!(*observed.borrow(), [23]);
}

#[test]
fn callback_errors_crossing_plugin_boundaries_keep_their_source_location() {
    let mut session = Imperia::new(false);
    session
        .load_native_plugin(plugin_library())
        .unwrap();

    let source = "Program callback_error;\nInvoke DynamicExample;\nFunc boom(): Int {\n    Let values: [Int] = [];\n    Return values.pop();\n}\nFunc main(): Int {\n    DynamicExample.store_callback(boom);\n    Return DynamicExample.invoke_stored();\n}\n";
    session.run(source, "<callback-error-location-test>");

    assert!(session.had_runtime_error());
    let diagnostics = session.take_diagnostics();
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("Cannot pop from an empty array"))
        .expect("expected callback runtime diagnostic");
    assert_eq!(diagnostic.kind, DiagnosticKind::Runtime);
    assert_eq!(diagnostic.line, 5);
    assert_eq!(
        diagnostic.source.as_ref().map(|source| source.name.as_str()),
        Some("<callback-error-location-test>")
    );
}

#[test]
fn swallowed_callback_errors_still_keep_their_source_location() {
    let mut session = Imperia::new(false);
    session
        .load_native_plugin(plugin_library())
        .unwrap();

    let source = "Program swallowed_callback_error;\nInvoke DynamicExample;\nFunc boom(): Int {\n    Let values: [Int] = [];\n    Return values.pop();\n}\nFunc main(): Int {\n    DynamicExample.store_callback(boom);\n    DynamicExample.invoke_stored_ignoring_failures();\n    Return 0;\n}\n";
    session.run(source, "<swallowed-callback-error-test>");

    assert!(session.had_runtime_error());
    let diagnostics = session.take_diagnostics();
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("Cannot pop from an empty array"))
        .expect("expected callback runtime diagnostic");
    assert_eq!(diagnostic.kind, DiagnosticKind::Runtime);
    assert_eq!(diagnostic.line, 5);
    assert_eq!(
        diagnostic.source.as_ref().map(|source| source.name.as_str()),
        Some("<swallowed-callback-error-test>")
    );
}

#[test]
fn cli_loads_plugins_from_flag_environment_and_module_directory() {
    let plugin = plugin_library();
    let binary = profile_directory().join(format!("iimper{}", std::env::consts::EXE_SUFFIX));
    if !binary.is_file() {
        return;
    }
    let root = std::env::temp_dir().join(format!(
        "iimper-plugin-cli-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let script = root.join("plugin_cli.impr");
    fs::write(
        &script,
        "Program plugin_cli;\nInvoke DynamicExample;\nFunc main(): Int { Proclaim DynamicExample.plugin_value(); Return 0; }\n",
    )
    .unwrap();

    let by_flag = Command::new(&binary)
        .arg("--plugin")
        .arg(&plugin)
        .arg(&script)
        .output()
        .unwrap();
    assert_eq!(by_flag.status.code(), Some(0));
    assert_eq!(String::from_utf8(by_flag.stdout).unwrap(), "42\n");
    assert!(by_flag.stderr.is_empty());

    let plugin_dir = root.join("plugins");
    fs::create_dir_all(&plugin_dir).unwrap();
    let conventional_name = format!(
        "{}iimper_dynamicexample_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let copied = plugin_dir.join(conventional_name);
    fs::copy(&plugin, &copied).unwrap();

    let by_environment = Command::new(&binary)
        .env("IMPERIA_PLUGIN_PATH", &plugin_dir)
        .arg(&script)
        .output()
        .unwrap();
    assert_eq!(by_environment.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(by_environment.stdout).unwrap(),
        "42\n"
    );

    let by_directory = Command::new(&binary)
        .arg("--plugin")
        .arg(&plugin_dir)
        .arg(&script)
        .output()
        .unwrap();
    assert_eq!(by_directory.status.code(), Some(0));
    assert_eq!(String::from_utf8(by_directory.stdout).unwrap(), "42\n");

    let _ = fs::remove_dir_all(&root);
}
