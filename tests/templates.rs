use std::process::Command;

#[test]
fn show_and_invalid_arguments_need_no_dashboard() {
    let config = std::env::temp_dir().join(format!("unopened-{}.toml", std::process::id()));
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_telltale"))
            .env("TELLTALE_CONFIG", &config)
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&["template", "show", "http", "5173"]);
    assert!(out.status.success());
    let body = String::from_utf8(out.stdout).unwrap();
    assert!(body.contains("http://127.0.0.1:5173/"));
    assert!(body.contains("source = \"local-http-5173\""));
    for args in [
        vec!["template", "run", "actions", "a/b;echo"],
        vec!["template", "run", "git"],
        vec!["template", "run", "http", "70000"],
        vec!["template", "show", "unknown"],
        vec!["template", "run", "battery", "extra"],
    ] {
        assert_eq!(run(&args).status.code(), Some(2));
    }
    assert!(!config.exists());
}
