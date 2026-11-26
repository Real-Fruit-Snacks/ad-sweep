use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::cli::Cli;
use crate::credential::{load_credentials, Credential, CredentialError};
use crate::netexec::{build_nxc_command, has_authentication_failure, NetworkOptions};
use crate::report::{ModuleReport, ModuleStatus, ScanReport, TargetReport, TargetStatus};
use crate::runner::CommandRunner;
use crate::target::{expand_targets, TargetError};

pub enum Execution {
    Modules,
    Scan(ScanReport),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StopReason {
    Cancelled,
    FailLimit,
}

struct AuthenticationBudget {
    limit: u64,
    failures: u64,
    in_flight: u64,
}

struct ScanControl {
    cancellation: Arc<AtomicBool>,
    budget: Option<Mutex<AuthenticationBudget>>,
    budget_wake: Condvar,
    fail_limit_reached: AtomicBool,
}

impl ScanControl {
    fn new(cancellation: Arc<AtomicBool>, fail_limit: Option<u64>) -> Self {
        Self {
            cancellation,
            budget: fail_limit.map(|limit| {
                Mutex::new(AuthenticationBudget {
                    limit,
                    failures: 0,
                    in_flight: 0,
                })
            }),
            budget_wake: Condvar::new(),
            fail_limit_reached: AtomicBool::new(false),
        }
    }

    fn cancellation_requested(&self) -> bool {
        self.cancellation.load(Ordering::Relaxed)
    }

    fn cancellation(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancellation)
    }

    fn stop_reason(&self) -> Option<StopReason> {
        if self.cancellation_requested() {
            Some(StopReason::Cancelled)
        } else if self.fail_limit_reached.load(Ordering::Acquire) {
            Some(StopReason::FailLimit)
        } else {
            None
        }
    }

    fn reserve_attempt(&self) -> Result<AttemptPermit<'_>, StopReason> {
        if let Some(reason) = self.stop_reason() {
            return Err(reason);
        }
        let Some(budget) = &self.budget else {
            return Ok(AttemptPermit {
                control: self,
                active: false,
                finished: false,
            });
        };
        let mut state = budget.lock().unwrap_or_else(|poison| poison.into_inner());
        loop {
            if self.cancellation_requested() {
                return Err(StopReason::Cancelled);
            }
            if state.failures >= state.limit {
                self.fail_limit_reached.store(true, Ordering::Release);
                return Err(StopReason::FailLimit);
            }
            if state.failures + state.in_flight < state.limit {
                state.in_flight += 1;
                return Ok(AttemptPermit {
                    control: self,
                    active: true,
                    finished: false,
                });
            }
            let (next, _) = self
                .budget_wake
                .wait_timeout(state, Duration::from_millis(25))
                .unwrap_or_else(|poison| poison.into_inner());
            state = next;
        }
    }

    fn complete_attempt(&self, authentication_failure: bool) {
        let Some(budget) = &self.budget else {
            return;
        };
        let mut state = budget.lock().unwrap_or_else(|poison| poison.into_inner());
        debug_assert!(state.in_flight > 0);
        state.in_flight = state.in_flight.saturating_sub(1);
        if authentication_failure {
            state.failures = state.failures.saturating_add(1);
            if state.failures >= state.limit {
                self.fail_limit_reached.store(true, Ordering::Release);
            }
        }
        drop(state);
        self.budget_wake.notify_all();
    }
}

struct AttemptPermit<'a> {
    control: &'a ScanControl,
    active: bool,
    finished: bool,
}

impl AttemptPermit<'_> {
    fn complete(mut self, authentication_failure: bool) {
        if self.active {
            self.control.complete_attempt(authentication_failure);
        }
        self.finished = true;
    }
}

impl Drop for AttemptPermit<'_> {
    fn drop(&mut self) {
        if self.active && !self.finished {
            self.control.complete_attempt(false);
        }
    }
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Targets(#[from] TargetError),
    #[error(transparent)]
    Credentials(#[from] CredentialError),
    #[error("a target is required unless --list-modules is used")]
    MissingTarget,
}

impl AppError {
    pub const fn is_usage(&self) -> bool {
        !matches!(
            self,
            Self::Targets(TargetError::Io { .. }) | Self::Credentials(CredentialError::Io { .. })
        )
    }
}

pub fn execute(
    cli: &Cli,
    runner: &dyn CommandRunner,
    cancellation: Arc<AtomicBool>,
) -> Result<Execution, AppError> {
    if cli.list_modules {
        return Ok(Execution::Modules);
    }
    let target_spec = cli.target.as_deref().ok_or(AppError::MissingTarget)?;
    let targets = expand_targets(target_spec, cli.max_targets)?;
    let credentials = load_credentials(&cli.auth)?;
    let network = NetworkOptions {
        port: cli.port,
        dns_server: cli.dns_server,
        dns_tcp: cli.dns_tcp,
    };
    let control = ScanControl::new(cancellation, cli.fail_limit);
    let started = Instant::now();
    let mut reports = Vec::with_capacity(targets.len());

    for chunk in targets.chunks(cli.workers) {
        if control.stop_reason().is_some() {
            break;
        }
        let mut chunk_reports = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(chunk.len());
            for target in chunk {
                let target_name = target.clone();
                let credentials = credentials.clone();
                let control = &control;
                let worker_target = target_name.clone();
                let handle = scope.spawn(move || {
                    scan_target(worker_target, cli, &credentials, network, runner, control)
                });
                handles.push((target_name, handle));
            }
            handles
                .into_iter()
                .map(|(target, handle)| {
                    handle
                        .join()
                        .unwrap_or_else(|_| TargetReport::worker_panic(target, 0))
                })
                .collect::<Vec<_>>()
        });
        reports.append(&mut chunk_reports);
    }

    for target in targets.iter().skip(reports.len()) {
        let mut report = TargetReport::pending(target.clone());
        if control.stop_reason() == Some(StopReason::FailLimit) {
            report.error = Some(
                "target not started because the scan-wide authentication failure limit was reached"
                    .to_owned(),
            );
        }
        reports.push(report);
    }
    Ok(Execution::Scan(ScanReport::new(
        reports,
        started.elapsed().as_millis(),
    )))
}

fn scan_target(
    target: String,
    cli: &Cli,
    credentials: &[Credential],
    network: NetworkOptions,
    runner: &dyn CommandRunner,
    control: &ScanControl,
) -> TargetReport {
    let started = Instant::now();
    let mut modules = Vec::new();
    let mut successful_credentials = 0usize;
    let mut cancelled = false;
    let mut stopped_by_limit = false;

    for credential in credentials {
        match control.stop_reason() {
            Some(StopReason::Cancelled) => {
                cancelled = true;
                break;
            }
            Some(StopReason::FailLimit) => {
                stopped_by_limit = true;
                break;
            }
            None => {}
        }
        let identity = if credential.kind() == "anonymous" {
            "anonymous".to_owned()
        } else {
            format!("{} ({})", credential.username(), credential.kind())
        };
        let mut attempt_failed = false;

        for &module in &cli.modules {
            if let Some(reason) = control.stop_reason() {
                let message = match reason {
                    StopReason::Cancelled => {
                        cancelled = true;
                        "cancelled before module started"
                    }
                    StopReason::FailLimit => {
                        stopped_by_limit = true;
                        "skipped because the scan-wide authentication failure limit was reached"
                    }
                };
                attempt_failed = true;
                modules.push(ModuleReport::skipped(module, identity.clone(), message));
                continue;
            }
            if attempt_failed {
                modules.push(ModuleReport::skipped(
                    module,
                    identity.clone(),
                    "skipped after an earlier module failed for this credential",
                ));
                continue;
            }

            let permit = match control.reserve_attempt() {
                Ok(permit) => permit,
                Err(reason) => {
                    let message = match reason {
                        StopReason::Cancelled => {
                            cancelled = true;
                            "cancelled before authentication started"
                        }
                        StopReason::FailLimit => {
                            stopped_by_limit = true;
                            "skipped because the scan-wide authentication failure limit was reached"
                        }
                    };
                    attempt_failed = true;
                    modules.push(ModuleReport::skipped(module, identity.clone(), message));
                    continue;
                }
            };
            let command = build_nxc_command(&cli.nxc, &target, credential, module, network);
            let module_started = Instant::now();
            let mut output = runner.run(
                &command,
                Duration::from_secs(cli.timeout),
                control.cancellation(),
            );
            let authentication_failure = has_authentication_failure(&output.stdout, &output.stderr);
            permit.complete(authentication_failure);
            output.stdout = credential.redact_text(&output.stdout);
            output.stderr = credential.redact_text(&output.stderr);
            let mut report = ModuleReport::from_output(
                module,
                identity.clone(),
                output,
                module_started.elapsed().as_millis(),
            );
            if authentication_failure {
                report.status = ModuleStatus::Failed;
                if report.stderr.is_empty() {
                    report.stderr = "NetExec reported an authentication failure".to_owned();
                }
            }
            match report.status {
                ModuleStatus::Success => {}
                ModuleStatus::Cancelled => {
                    attempt_failed = true;
                    cancelled = true;
                }
                ModuleStatus::Failed | ModuleStatus::TimedOut | ModuleStatus::Skipped => {
                    attempt_failed = true;
                }
            }
            modules.push(report);
        }

        if cancelled || stopped_by_limit {
            break;
        }
        if attempt_failed {
            continue;
        }
        successful_credentials += 1;
        if !cli.continue_on_success {
            break;
        }
    }

    let had_successful_module = modules
        .iter()
        .any(|module| module.status == ModuleStatus::Success);
    let had_failed_module = modules
        .iter()
        .any(|module| matches!(module.status, ModuleStatus::Failed | ModuleStatus::TimedOut));
    let status = if cancelled || control.cancellation_requested() {
        TargetStatus::Cancelled
    } else if stopped_by_limit {
        if successful_credentials > 0 || had_successful_module {
            TargetStatus::Partial
        } else if had_failed_module {
            TargetStatus::Failed
        } else {
            TargetStatus::Cancelled
        }
    } else if successful_credentials == 0 {
        TargetStatus::Failed
    } else if cli.continue_on_success && successful_credentials < credentials.len() {
        TargetStatus::Partial
    } else {
        TargetStatus::Success
    };
    let error = match status {
        TargetStatus::Failed if control.fail_limit_reached.load(Ordering::Acquire) => Some(
            "no credential completed all selected modules; the scan-wide authentication failure limit was reached"
                .to_owned(),
        ),
        TargetStatus::Failed => Some("no credential completed all selected modules".to_owned()),
        TargetStatus::Partial if stopped_by_limit => Some(
            "target partially completed before the scan-wide authentication failure limit was reached"
                .to_owned(),
        ),
        TargetStatus::Partial => {
            Some("one or more credentials did not complete all modules".to_owned())
        }
        TargetStatus::Cancelled if stopped_by_limit => Some(
            "target stopped because the scan-wide authentication failure limit was reached"
                .to_owned(),
        ),
        TargetStatus::Cancelled => Some("target scan cancelled".to_owned()),
        TargetStatus::Success => None,
    };
    TargetReport {
        target,
        status,
        duration_ms: started.elapsed().as_millis(),
        successful_credentials,
        modules,
        error,
    }
}
