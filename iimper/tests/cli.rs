use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_iimper"))
        .args(args)
        .output()
        .expect("failed to run iimper")
}

fn script_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("iimper-cli-tests-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn run_source(name: &str, source: &str) -> Output {
    let path = script_path(name);
    fs::write(&path, source).unwrap();
    let output = run(&[path.to_str().unwrap()]);
    let _ = fs::remove_file(&path);
    output
}

#[test]
fn help_flags_print_usage() {
    for flag in ["-h", "--help"] {
        let output = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "flag: {flag}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("Usage: iimper [script]"), "flag: {flag}");
        assert!(stdout.contains("-h, --help"), "flag: {flag}");
        assert!(stdout.contains("-V, --version"), "flag: {flag}");
        assert!(output.stderr.is_empty(), "flag: {flag}");
    }
}

#[test]
fn version_flags_print_package_version() {
    for flag in ["-V", "--version"] {
        let output = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "flag: {flag}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            stdout,
            format!("iimper {}\n", env!("CARGO_PKG_VERSION")),
            "flag: {flag}"
        );
        assert!(output.stderr.is_empty(), "flag: {flag}");
    }
}

#[test]
fn too_many_arguments_is_usage_error() {
    let output = run(&["one.impr", "two.impr"]);
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Usage: iimper [script]"));
}

#[test]
fn unknown_option_is_usage_error() {
    let output = run(&["--unknown"]);
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("unknown option '--unknown'"));
    assert!(stderr.contains("Usage: iimper [script]"));
}

#[test]
fn runs_else_if_casts_and_trailing_commas() {
    let source = r#"Program phase_a;

Enum Color {
    Red,
    Green(Int,),
    Custom(Int, Str,),
}

Struct Point {
    x: Float,
    y: Float,
}

Func sum(a: Int, b: Int, c: Int,): Int {
    a + b + c
}

Func describe(n: Int): Str {
    If (n > 10) {
        "big"
    } Else If (n > 5) {
        "medium"
    } Else {
        "small"
    }
}

Func make_point(x: Int, y: Int,): Point {
    Point { x: x As Float, y: y As Float, }
}

Func main(): Void {
    Let args = [1, 2, 3,];
    Let total: Int = sum(args[0], args[1], args[2] As Float As Int,);
    Let pair = (total, describe(total),);
    Let point = make_point(3, 4,);
    Let lambda = Func |value: Int,|: Float value As Float;
    Let color = Color.Custom(7 As Int, "x",);
    Proclaim total;
    Proclaim pair;
    Proclaim point.x + point.y;
    Proclaim lambda(total) As Int;
    Proclaim (1 + 2 As Float) As Int;
    Proclaim color;
    Proclaim describe(3);
    Proclaim describe(7);
    Proclaim describe(20);
    Proclaim [1 As Float As Int, 2, 3,];
}"#;
    let path = script_path("phase_a.impr");
    fs::write(&path, source).unwrap();

    let output = run(&[path.to_str().unwrap()]);
    let _ = fs::remove_file(&path);

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "6\n(6, medium)\n7\n6\n3\nColor.Custom(7, x)\nsmall\nmedium\nbig\n[1, 2, 3]\n"
    );
}

#[test]
fn stdlib_methods_are_type_checked() {
    let cases = [
        (
            "stdlib_pure.impr",
            "Program stdlib_pure;\nPure Func mutate(items: [Int]): Int {\n    items.push(1);\n    Return items.len();\n}\nFunc main(): Void { Proclaim mutate([1]); }\n",
            "Pure function cannot call 'push' because it is not Pure.",
        ),
        (
            "stdlib_args.impr",
            "Program stdlib_args;\nFunc main(): Void { Proclaim \"abc\".contains(1); }\n",
            "Argument 1 of 'contains' expects type 'Str' but got 'Int'.",
        ),
        (
            "stdlib_arity.impr",
            "Program stdlib_arity;\nFunc main(): Void { Proclaim \"abc\".split(); }\n",
            "Expected 1 argument(s) for 'split' but got 0.",
        ),
        (
            "stdlib_property.impr",
            "Program stdlib_property;\nFunc main(): Void { Proclaim \"abc\".missing(); }\n",
            "Undefined property 'missing' on type 'Str'.",
        ),
        (
            "stdlib_map_generics.impr",
            "Program stdlib_map_generics;\nFunc main(): Void { Let m: Map<Str> = Map(); }\n",
            "Type 'Map' expects 2 type argument(s) but got 1.",
        ),
    ];
    for (name, source, expected) in cases {
        let output = run_source(name, source);
        assert_eq!(
            output.status.code(),
            Some(65),
            "case: {name}, stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains(expected),
            "case: {name}, stderr: {stderr}"
        );
    }
}

#[test]
fn map_and_collection_runtime_errors_use_runtime_exit_code() {
    let cases = [
        (
            "map_missing_get.impr",
            "Program map_missing_get;\nFunc main(): Void {\n    Let m: Map<Str, Int> = Map();\n    Proclaim m.get(\"missing\");\n}\n",
            "Key 'missing' not found in map.",
        ),
        (
            "map_missing_remove.impr",
            "Program map_missing_remove;\nFunc main(): Void {\n    Let m: Map<Str, Int> = Map();\n    Proclaim m.remove(\"missing\");\n}\n",
            "Key 'missing' not found in map.",
        ),
        (
            "array_empty_pop.impr",
            "Program array_empty_pop;\nFunc main(): Void {\n    Let values: [Int] = [];\n    Proclaim values.pop();\n}\n",
            "Cannot pop from an empty array.",
        ),
        (
            "str_negative_repeat.impr",
            "Program str_negative_repeat;\nFunc main(): Void { Proclaim \"x\".repeat(-1); }\n",
            "Repeat count cannot be negative.",
        ),
        (
            "map_for_loop.impr",
            "Program map_for_loop;\nFunc main(): Void {\n    Let m: Map<Str, Int> = Map();\n    For entry In m { Proclaim entry; }\n}\n",
            "Cannot iterate over value of type 'Map<Str, Int>'.",
        ),
    ];
    for (name, source, expected) in cases {
        let output = run_source(name, source);
        let expected_code = if name == "map_for_loop.impr" { 65 } else { 70 };
        assert_eq!(
            output.status.code(),
            Some(expected_code),
            "case: {name}, stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains(expected),
            "case: {name}, stderr: {stderr}"
        );
    }
}
