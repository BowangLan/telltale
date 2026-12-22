use std::process::Command;

#[test]
fn job_owns_its_output_and_exit_code() {
    let output = Command::new(env!("CARGO_BIN_EXE_telltale"))
        .args([
            "run",
            "--project",
            "test",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"$1\"; printf 'oops' >&2; exit 7",
            "sh",
            "two words $HOME",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(output.stdout, b"two words $HOME");
    assert_eq!(output.stderr, b"oops");
}

#[test]
fn explicit_report_records_result_without_arguments_or_output() {
    let path = std::env::temp_dir().join(format!("report-{}.json", std::process::id()));
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_telltale"))
            .arg("run")
            .arg("--report")
            .arg(&path)
            .args(["--", "/bin/sh", "-c", "echo private; exit 4"])
            .output()
            .unwrap()
    };
    let out = run();
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(out.stdout, b"private\n");
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("Failed (4)"));
    assert!(!report.contains("private"));
    assert_eq!(run().status.code(), Some(2));
    std::fs::remove_file(path).unwrap();
}
