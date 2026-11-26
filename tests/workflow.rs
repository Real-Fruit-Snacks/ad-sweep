use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ad_sweep::app::{execute, Execution};
use ad_sweep::cli::Cli;
use ad_sweep::netexec::CommandSpec;
use ad_sweep::report::{write_json_new, ModuleStatus, ScanReport, TargetReport, TargetStatus};
use ad_sweep::runner::{CommandRunner, ProcessOutput, ProcessStatus};
use clap::Parser;

struct MockRunner {
    outputs: Mutex<VecDeque<ProcessOutput>>,
    commands: Mutex<Vec<CommandSpec>>,
}

impl MockRunner {
    fn new(outputs: impl IntoIterator<Item = ProcessOutput>) -> Self {
        Self {
            outputs: Mutex::new(outputs.into_iter().collect()),
            commands: Mutex::new(Vec::new()),
        }
    }

    fn call_count(&self) -> usize {
        self.commands.lock().unwrap().len()
    }
}

impl CommandRunner for MockRunner {
    fn run(
        &self,
        command: &CommandSpec,
        _timeout: Duration,
        _cancellation: Arc<AtomicBool>,
    ) -> ProcessOutput {
        self.commands.lock().unwrap().push(command.clone());
        self.outputs
            .lock()
            .unwrap()
            .pop_front()
            .expect("one mocked output per command")
    }
}

fn output(code: i32, stdout: &str) -> ProcessOutput {
    ProcessOutput {
        status: ProcessStatus::Completed,
        exit_code: Some(code),
        stdout: stdout.to_owned(),
        stderr: String::new(),
    }
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(args: Vec<&str>, outputs: Vec<ProcessOutput>) -> (ScanReport, MockRunner) {
    run_cancelled(args, outputs, false)
}

fn run_cancelled(
    args: Vec<&str>,
    outputs: Vec<ProcessOutput>,
    cancelled: bool,
) -> (ScanReport, MockRunner) {
    let cli = Cli::try_parse_from(args).unwrap();
    let runner = MockRunner::new(outputs);
    let cancellation = Arc::new(AtomicBool::new(cancelled));
    match execute(&cli, &runner, cancellation).unwrap() {
        Execution::Scan(report) => (report, runner),
        Execution::Modules => panic!("expected scan"),
    }
}

#[test]
fn default_stops_after_first_successful_credential() {
    let path = fixture("credentials.txt");
    let (report, runner) = run(
        vec![
            "ad-sweep",
            "dc01",
            "-C",
            path.to_str().unwrap(),
            "--module",
            "target-info",
        ],
        vec![output(0, "first credential completed")],
    );
    assert_eq!(runner.call_count(), 1);
    assert_eq!(report.status, TargetStatus::Success);
    assert_eq!(report.targets[0].successful_credentials, 1);
}

#[test]
fn continue_on_success_is_explicit_and_tests_every_credential() {
    let path = fixture("credentials.txt");
    let (report, runner) = run(
        vec![
            "ad-sweep",
            "dc01",
            "-C",
            path.to_str().unwrap(),
            "--continue-on-success",
        ],
        vec![output(0, "one"), output(0, "two"), output(0, "three")],
    );
    assert_eq!(runner.call_count(), 3);
    assert_eq!(report.status, TargetStatus::Success);
    assert_eq!(report.targets[0].successful_credentials, 3);
}

#[test]
fn later_credential_can_succeed_without_mutating_the_first_result() {
    let path = fixture("credentials.txt");
    let (report, runner) = run(
        vec!["ad-sweep", "dc01", "-C", path.to_str().unwrap()],
        vec![output(1, "invalid"), output(0, "valid")],
    );
    assert_eq!(runner.call_count(), 2);
    assert_eq!(report.status, TargetStatus::Success);
    assert_eq!(report.targets[0].modules[0].status, ModuleStatus::Failed);
    assert_eq!(report.targets[0].modules[0].stdout, "invalid");
    assert_eq!(report.targets[0].modules[1].status, ModuleStatus::Success);
    assert_eq!(report.targets[0].modules[1].stdout, "valid");
}

#[test]
fn explicit_continue_reports_partial_when_a_later_credential_fails() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    write!(file, "alice:one\nbob:two\n").unwrap();
    let (report, _) = run(
        vec![
            "ad-sweep",
            "dc01",
            "-C",
            file.path().to_str().unwrap(),
            "--continue-on-success",
        ],
        vec![output(0, "valid"), output(1, "invalid")],
    );
    assert_eq!(report.status, TargetStatus::Partial);
    assert!(!report.succeeded());
}

#[test]
fn authentication_failure_does_not_fall_through_to_more_modules() {
    let (report, runner) = run(
        vec!["ad-sweep", "dc01", "--module", "target-info,shares"],
        vec![output(0, "SMB STATUS_LOGON_FAILURE")],
    );
    assert_eq!(runner.call_count(), 1);
    assert_eq!(report.status, TargetStatus::Failed);
    assert_eq!(report.targets[0].modules[0].status, ModuleStatus::Failed);
    assert_eq!(report.targets[0].modules[0].exit_code, Some(0));
    assert_eq!(report.targets[0].modules[1].status, ModuleStatus::Skipped);
}

#[test]
fn reports_remain_target_local_and_in_input_order() {
    let (report, _) = run(
        vec!["ad-sweep", "10.0.0.1-2", "--workers", "2"],
        vec![output(0, "first completed"), output(0, "second completed")],
    );
    assert_eq!(report.status, TargetStatus::Success);
    assert_eq!(report.targets[0].target, "10.0.0.1");
    assert_eq!(report.targets[1].target, "10.0.0.2");
    assert_ne!(report.targets[0].target, report.targets[1].target);
    assert_eq!(report.targets[0].modules.len(), 1);
    assert_eq!(report.targets[1].modules.len(), 1);
}

#[test]
fn every_mocked_module_receives_the_same_network_options() {
    let (report, runner) = run(
        vec![
            "ad-sweep",
            "dc01",
            "--module",
            "shares,users",
            "--port",
            "1445",
            "--dns-server",
            "10.0.0.53",
            "--dns-tcp",
        ],
        vec![output(0, "shares"), output(0, "users")],
    );
    assert_eq!(report.status, TargetStatus::Success);
    for command in runner.commands.lock().unwrap().iter() {
        for expected in ["--port", "1445", "--dns-server", "10.0.0.53", "--dns-tcp"] {
            assert!(command.args.iter().any(|argument| argument == expected));
        }
    }
}

#[test]
fn pre_cancelled_scan_launches_no_work_and_marks_every_target() {
    let (report, runner) = run_cancelled(
        vec!["ad-sweep", "10.0.0.1-3", "--workers", "2"],
        vec![],
        true,
    );
    assert_eq!(runner.call_count(), 0);
    assert_eq!(report.status, TargetStatus::Cancelled);
    assert_eq!(report.targets.len(), 3);
    assert!(report
        .targets
        .iter()
        .all(|target| target.status == TargetStatus::Cancelled));
}

#[test]
fn report_serialization_contains_no_credentials() {
    let (report, _) = run(
        vec![
            "ad-sweep",
            "dc01",
            "-u",
            "alice",
            "-p",
            "never-serialize-me",
        ],
        vec![output(
            0,
            "safe output; NetExec echoed -p never-serialize-me",
        )],
    );
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("never-serialize-me"));
    assert!(json.contains("safe output"));
    assert!(json.contains("[REDACTED]"));
}

#[test]
fn json_export_never_overwrites_an_existing_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("report.json");
    let report = ScanReport::new(vec![TargetReport::pending("dc01".to_owned())], 0);
    write_json_new(&path, &report).unwrap();
    let original = std::fs::read(&path).unwrap();
    assert!(write_json_new(&path, &report).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[test]
fn failed_scan_is_not_reported_as_success() {
    let (report, _) = run(vec!["ad-sweep", "dc01"], vec![output(1, "failed")]);
    assert_eq!(report.status, TargetStatus::Failed);
    assert!(!report.succeeded());
}

#[test]
fn already_signalled_cancellation_short_circuits_before_mock_calls() {
    let cancellation = Arc::new(AtomicBool::new(true));
    assert!(cancellation.load(Ordering::Relaxed));
    let (report, runner) = run_cancelled(vec!["ad-sweep", "dc01"], vec![], true);
    assert_eq!(runner.call_count(), 0);
    assert_eq!(report.status, TargetStatus::Cancelled);
}

#[test]
fn fail_limit_stops_new_authentication_across_parallel_targets() {
    let (report, runner) = run(
        vec![
            "ad-sweep",
            "10.0.0.1-4",
            "--workers",
            "4",
            "--fail-limit",
            "1",
            "--module",
            "target-info,shares",
        ],
        vec![output(0, "SMB STATUS_LOGON_FAILURE")],
    );
    assert_eq!(runner.call_count(), 1);
    assert_eq!(report.targets.len(), 4);
    assert_eq!(report.status, TargetStatus::Failed);
    assert!(report
        .targets
        .iter()
        .any(|target| target.status == TargetStatus::Failed));
    assert!(report.targets.iter().all(|target| {
        target.status != TargetStatus::Success
            && target
                .error
                .as_deref()
                .is_some_and(|error| error.contains("failure limit"))
    }));
}

#[test]
fn fail_limit_one_never_overlaps_authentication_attempts() {
    struct ProbeRunner {
        active: std::sync::atomic::AtomicUsize,
        peak: std::sync::atomic::AtomicUsize,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl CommandRunner for ProbeRunner {
        fn run(
            &self,
            _command: &CommandSpec,
            _timeout: Duration,
            _cancellation: Arc<AtomicBool>,
        ) -> ProcessOutput {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(active, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
            self.active.fetch_sub(1, Ordering::SeqCst);
            output(0, "completed")
        }
    }

    let cli = Cli::try_parse_from([
        "ad-sweep",
        "10.0.0.1-4",
        "--workers",
        "4",
        "--fail-limit",
        "1",
    ])
    .unwrap();
    let runner = ProbeRunner {
        active: std::sync::atomic::AtomicUsize::new(0),
        peak: std::sync::atomic::AtomicUsize::new(0),
        calls: std::sync::atomic::AtomicUsize::new(0),
    };
    let report = match execute(&cli, &runner, Arc::new(AtomicBool::new(false))).unwrap() {
        Execution::Scan(report) => report,
        Execution::Modules => panic!("expected scan"),
    };
    assert_eq!(report.status, TargetStatus::Success);
    assert_eq!(runner.calls.load(Ordering::Relaxed), 4);
    assert_eq!(runner.peak.load(Ordering::SeqCst), 1);
}

#[test]
fn non_authentication_failures_do_not_consume_the_fail_limit() {
    let path = fixture("credentials.txt");
    let (report, runner) = run(
        vec![
            "ad-sweep",
            "dc01",
            "-C",
            path.to_str().unwrap(),
            "--fail-limit",
            "1",
        ],
        vec![output(1, "connection failed"), output(0, "valid")],
    );
    assert_eq!(runner.call_count(), 2);
    assert_eq!(report.status, TargetStatus::Success);
}

#[cfg(unix)]
#[test]
fn json_export_uses_owner_only_permissions_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("report.json");
    let report = ScanReport::new(vec![TargetReport::pending("dc01".to_owned())], 0);
    write_json_new(&path, &report).unwrap();
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
