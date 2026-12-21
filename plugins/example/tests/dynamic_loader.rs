use iimper::{Imperia, Module};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

fn plugin_library() -> PathBuf {
    let executable = std::env::current_exe().expect("test executable path");
    let deps_directory = executable.parent().expect("test deps directory");
    let profile_directory = deps_directory.parent().expect("target profile directory");
    let filename = format!(
        "{}iimper_example_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );

    [profile_directory, deps_directory]
        .into_iter()
        .map(|directory| directory.join(&filename))
        .find(|path| path.is_file())
        .or_else(|| {
            [profile_directory, deps_directory]
                .into_iter()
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
        })
        .unwrap_or_else(|| {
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
        assert!(
            session
                .take_diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.message.contains(expected_message))
        );
    }
}
