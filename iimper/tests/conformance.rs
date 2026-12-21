use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn crate_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn run(executable: &OsStr, example: &Path, working_dir: &Path) -> Output {
    Command::new(executable)
        .current_dir(working_dir)
        .arg(example)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {}: {error}", executable.to_string_lossy()))
}

#[test]
fn examples_match_golden_output() {
    let root = crate_dir();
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

    let vm_executable = std::env::var_os("IIMPER_VM_BIN");
    for example in examples {
        let name = example
            .file_stem()
            .expect("example should have a filename")
            .to_str()
            .expect("example filename should be UTF-8");
        let stdout_path = golden_dir.join(format!("{name}.stdout"));
        let stderr_path = golden_dir.join(format!("{name}.stderr"));
        let status_path = golden_dir.join(format!("{name}.exit"));
        let expected_status = match fs::read_to_string(&status_path) {
            Ok(status) => status.trim().parse::<i32>().unwrap_or_else(|error| {
                panic!("invalid exit status in {}: {error}", status_path.display())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            Err(error) => panic!("cannot read {}: {error}", status_path.display()),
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
            .expect("example should be inside the crate");
        let reference = run(
            OsStr::new(env!("CARGO_BIN_EXE_iimper")),
            relative_example,
            &root,
        );

        assert_eq!(
            reference.status.code(),
            Some(expected_status),
            "unexpected exit status for {}",
            example.display()
        );
        assert_eq!(
            reference.stdout,
            expected_stdout,
            "unexpected stdout for {}",
            example.display()
        );
        assert_eq!(
            reference.stderr,
            expected_stderr,
            "unexpected stderr for {}",
            example.display()
        );

        if let Some(vm_executable) = &vm_executable {
            let vm = run(vm_executable, relative_example, &root);
            assert_eq!(
                vm.status.code(),
                reference.status.code(),
                "VM exit status differs for {}",
                example.display()
            );
            assert_eq!(
                vm.stdout,
                reference.stdout,
                "VM stdout differs for {}",
                example.display()
            );
            assert_eq!(
                vm.stderr,
                reference.stderr,
                "VM stderr differs for {}",
                example.display()
            );
        }
    }
}
