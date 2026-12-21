use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("iimper should be inside the workspace")
        .to_path_buf()
}

#[test]
fn examples_match_golden_output() {
    let root = workspace_root();
    let examples_dir = root.join("examples");
    let golden_dir = root.join("tests/golden");
    let mut examples: Vec<_> = fs::read_dir(&examples_dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", examples_dir.display()))
        .map(|entry| entry.expect("cannot read example entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "impr")
        })
        .collect();
    examples.sort();
    assert!(!examples.is_empty(), "no .impr examples found");

    for example in examples {
        let name = example
            .file_stem()
            .expect("example should have a filename")
            .to_str()
            .expect("example filename should be UTF-8");
        let stdout_path = golden_dir.join(format!("{name}.stdout"));
        let stderr_path = golden_dir.join(format!("{name}.stderr"));
        let expected_status = match name {
            "runtime_error" => 70,
            _ => 0,
        };

        let expected_stdout = fs::read(&stdout_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", stdout_path.display()));
        let expected_stderr = match fs::read(&stderr_path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => panic!("cannot read {}: {error}", stderr_path.display()),
        };

        let relative_example = example
            .strip_prefix(&root)
            .expect("example should be inside the workspace");
        let output = Command::new(env!("CARGO_BIN_EXE_iimper"))
            .current_dir(&root)
            .arg(relative_example)
            .output()
            .unwrap_or_else(|error| panic!("cannot run {}: {error}", example.display()));

        assert_eq!(
            output.status.code(),
            Some(expected_status),
            "unexpected exit status for {}",
            example.display()
        );
        assert_eq!(
            output.stdout,
            expected_stdout,
            "unexpected stdout for {}",
            example.display()
        );
        assert_eq!(
            output.stderr,
            expected_stderr,
            "unexpected stderr for {}",
            example.display()
        );
    }
}
