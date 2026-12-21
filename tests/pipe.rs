use std::{
    io::Write,
    process::{Command, Stdio},
};

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_telltale"))
}

#[test]
fn help_and_invalid_input_need_no_display() {
    assert!(binary().arg("--help").output().unwrap().status.success());
    let out = binary().args(["chart", "--field", "x"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--format"));
}

#[test]
#[cfg(target_os = "linux")]
fn headless_viewer_ignores_dashboard_and_exits_at_eof() {
    let dir = std::env::temp_dir().join(format!("telltale-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let config = dir.join("unused.toml");
    let mut child = binary()
        .env("TELLTALE_CONFIG", &config)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .args(["chart", "--close-after", "5ms"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"1\n2\n3\n4")
        .unwrap();
    for _ in 0..200 {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            assert!(!config.exists());
            std::fs::remove_dir(dir).unwrap();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("viewer failed to exit")
}
