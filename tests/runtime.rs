// The PTY scripts inspect /proc to check that helper processes are gone.
#![cfg(target_os = "linux")]

fn run_pty_test(script: &str) {
    let output = std::process::Command::new("python3")
        .arg(script)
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
fn plugin_and_standalone_launch_with_fake_cli() {
    run_pty_test("tests/pty-smoke.py");
}

#[test]
fn popup_suggestions_with_fake_http_and_key_command() {
    run_pty_test("tests/suggest-pty.py");
}

#[test]
fn plugin_config_and_action_context() {
    run_pty_test("tests/plugin-context.py");
}
