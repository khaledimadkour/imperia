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
