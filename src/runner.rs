use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::netexec::CommandSpec;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessStatus {
    Completed,
    TimedOut,
    Cancelled,
    LaunchError,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProcessOutput {
    pub status: ProcessStatus,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl ProcessOutput {
    pub fn succeeded(&self) -> bool {
        self.status == ProcessStatus::Completed && self.exit_code == Some(0)
    }
}

pub trait CommandRunner: Sync {
    fn run(
        &self,
        command: &CommandSpec,
        timeout: Duration,
        cancellation: Arc<AtomicBool>,
    ) -> ProcessOutput;
}

#[derive(Clone, Copy, Default)]
pub struct ProcessRunner;

impl CommandRunner for ProcessRunner {
    fn run(
        &self,
        command: &CommandSpec,
        timeout: Duration,
        cancellation: Arc<AtomicBool>,
    ) -> ProcessOutput {
        let mut child = match Command::new(&command.program)
            .args(&command.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                return ProcessOutput {
                    status: ProcessStatus::LaunchError,
                    exit_code: None,
                    stdout: String::new(),
                    stderr: format!("cannot start {}: {error}", command.program.display()),
                }
            }
        };

        let mut stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        let stdout_reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout.read_to_end(&mut bytes).map(|_| ());
            (bytes, result.err())
        });
        let stderr_reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stderr.read_to_end(&mut bytes).map(|_| ());
            (bytes, result.err())
        });

        let started = Instant::now();
        let mut status = ProcessStatus::Completed;
        let mut exit_code = None;
        let mut wait_error = None;
        loop {
            if cancellation.load(Ordering::Relaxed) {
                status = ProcessStatus::Cancelled;
                terminate_child(&mut child);
                break;
            }
            if started.elapsed() >= timeout {
                status = ProcessStatus::TimedOut;
                terminate_child(&mut child);
                break;
            }
            match child.try_wait() {
                Ok(Some(exit)) => {
                    exit_code = exit.code();
                    break;
                }
                Ok(None) => thread::sleep(Duration::from_millis(25)),
                Err(error) => {
                    status = ProcessStatus::LaunchError;
                    wait_error = Some(error.to_string());
                    terminate_child(&mut child);
                    break;
                }
            }
        }
        if status != ProcessStatus::Completed {
            if let Ok(Some(exit)) = child.try_wait() {
                exit_code = exit.code();
            }
        }

        let (stdout_bytes, stdout_error) = stdout_reader.join().unwrap_or_default();
        let (stderr_bytes, stderr_error) = stderr_reader.join().unwrap_or_default();
        let mut stderr_text = String::from_utf8_lossy(&stderr_bytes).into_owned();
        for error in [
            wait_error,
            stdout_error.map(|e| e.to_string()),
            stderr_error.map(|e| e.to_string()),
        ]
        .into_iter()
        .flatten()
        {
            if !stderr_text.is_empty() {
                stderr_text.push('\n');
            }
            stderr_text.push_str(&error);
        }

        ProcessOutput {
            status,
            exit_code,
            stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
            stderr: stderr_text,
        }
    }
}

fn terminate_child(child: &mut std::process::Child) {
    if child.kill().is_ok() {
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "subprocess helper for cancellation tests"]
    fn process_sleep_helper() {
        thread::sleep(Duration::from_secs(60));
    }

    fn helper_command() -> CommandSpec {
        CommandSpec {
            program: std::env::current_exe().expect("current test executable"),
            args: vec![
                "--exact".into(),
                "runner::tests::process_sleep_helper".into(),
                "--ignored".into(),
                "--nocapture".into(),
            ],
        }
    }

    #[test]
    fn timeout_terminates_direct_child() {
        let started = Instant::now();
        let output = ProcessRunner.run(
            &helper_command(),
            Duration::from_millis(75),
            Arc::new(AtomicBool::new(false)),
        );
        assert_eq!(output.status, ProcessStatus::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn cancellation_terminates_direct_child() {
        let cancellation = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancellation);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(75));
            signal.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let output = ProcessRunner.run(&helper_command(), Duration::from_secs(30), cancellation);
        assert_eq!(output.status, ProcessStatus::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn missing_executable_is_runtime_failure() {
        let output = ProcessRunner.run(
            &CommandSpec {
                program: "ad-sweep-definitely-not-a-real-program".into(),
                args: vec![],
            },
            Duration::from_secs(1),
            Arc::new(AtomicBool::new(false)),
        );
        assert_eq!(output.status, ProcessStatus::LaunchError);
        assert!(!output.succeeded());
    }
}
