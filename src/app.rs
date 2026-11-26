use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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
    let started = Instant::now();
    let mut reports = Vec::with_capacity(targets.len());

    for chunk in targets.chunks(cli.workers) {
        if cancellation.load(Ordering::Relaxed) {
            break;
        }
        let mut chunk_reports = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(chunk.len());
            for target in chunk {
                let target_name = target.clone();
                let credentials = credentials.clone();
                let cancellation = Arc::clone(&cancellation);
                let worker_target = target_name.clone();
                let handle = scope.spawn(move || {
                    scan_target(
                        worker_target,
                        cli,
                        &credentials,
                        network,
                        runner,
                        cancellation,
                    )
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
        reports.push(TargetReport::pending(target.clone()));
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
    cancellation: Arc<AtomicBool>,
) -> TargetReport {
    let started = Instant::now();
    let mut modules = Vec::new();
    let mut successful_credentials = 0usize;
    let mut cancelled = false;

    for credential in credentials {
        if cancellation.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let identity = if credential.kind() == "anonymous" {
            "anonymous".to_owned()
        } else {
            format!("{} ({})", credential.username(), credential.kind())
        };
        let mut attempt_failed = false;

        for &module in &cli.modules {
            if cancellation.load(Ordering::Relaxed) {
                cancelled = true;
                modules.push(ModuleReport::skipped(
                    module,
                    identity.clone(),
                    "cancelled before module started",
                ));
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

            let command = build_nxc_command(&cli.nxc, &target, credential, module, network);
            let module_started = Instant::now();
            let mut output = runner.run(
                &command,
                Duration::from_secs(cli.timeout),
                Arc::clone(&cancellation),
            );
            let authentication_failure = has_authentication_failure(&output.stdout, &output.stderr);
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

        if cancelled {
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

    let status = if cancelled || cancellation.load(Ordering::Relaxed) {
        TargetStatus::Cancelled
    } else if successful_credentials == 0 {
        TargetStatus::Failed
    } else if cli.continue_on_success && successful_credentials < credentials.len() {
        TargetStatus::Partial
    } else {
        TargetStatus::Success
    };
    let error = match status {
        TargetStatus::Failed => Some("no credential completed all selected modules".to_owned()),
        TargetStatus::Partial => {
            Some("one or more credentials did not complete all modules".to_owned())
        }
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
