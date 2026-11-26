use std::process::Command;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ad-sweep"))
}

#[test]
fn version_uses_rfs_format() {
    let output = binary().arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ad-sweep v0.1.0\n"
    );
}

#[test]
fn module_list_needs_no_target_or_netexec() {
    let output = binary().arg("--list-modules").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for module in ["target-info", "shares", "users", "groups"] {
        assert!(stdout.contains(module));
    }
}

#[test]
fn missing_netexec_returns_runtime_failure_and_structured_report() {
    let output = binary()
        .args([
            "dc01",
            "--json",
            "--nxc",
            "ad-sweep-no-such-netexec-executable",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "failed");
    assert_eq!(report["targets"][0]["target"], "dc01");
    assert_eq!(report["targets"][0]["modules"][0]["status"], "failed");
}

#[test]
fn invalid_usage_returns_two_before_launching_a_process() {
    let output = binary()
        .args(["dc01", "-u", "alice", "--workers", "0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn unreadable_credential_file_returns_runtime_failure_before_launching() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing-credentials.txt");
    let output = binary()
        .arg("dc01")
        .arg("-C")
        .arg(missing)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("cannot read credentials"));
}

#[test]
fn failed_human_scan_has_visible_failure_status() {
    let output = binary()
        .args([
            "dc01",
            "--no-color",
            "--nxc",
            "ad-sweep-no-such-netexec-executable",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("[x]"));
    assert!(stdout.contains("scan failed or was incomplete"));
    assert!(!stdout.contains("\u{1b}["));
}
