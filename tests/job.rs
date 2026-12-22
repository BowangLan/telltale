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
