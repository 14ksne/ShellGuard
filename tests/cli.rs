//! CLI integration tests: the binary starts and exposes `scan`.

use std::process::Command;

fn shellguard() -> Command {
    Command::new(env!("CARGO_BIN_EXE_shellguard"))
}

#[test]
fn help_succeeds() {
    let status = shellguard()
        .arg("--help")
        .status()
        .expect("failed to launch binary");
    assert!(status.success());
}

#[test]
fn scan_current_directory_succeeds() {
    let status = shellguard()
        .args(["scan", "."])
        .status()
        .expect("failed to launch binary");
    assert!(status.success());
}

#[test]
fn unknown_subcommand_fails() {
    let status = shellguard()
        .arg("nope")
        .status()
        .expect("failed to launch binary");
    assert!(!status.success());
}
