#[test]
fn popup_pty_and_detached_worker_with_fake_cli_including_prompt_failure() {
    let output = std::process::Command::new("python3")
        .arg("tests/pty-smoke.py")
        .arg(env!("CARGO_BIN_EXE_herdr-quick-launch"))
        .output()
        .expect("python3 is required for the PTY integration test");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn popup_suggestions_with_fake_http_and_key_command() {
    let output = std::process::Command::new("python3")
        .arg("tests/suggest-pty.py")
        .arg(env!("CARGO_BIN_EXE_herdr-quick-launch"))
        .output()
        .expect("python3 is required for the PTY integration test");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
