use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use thiserror::Error;

use crate::cli::Module;
use crate::runner::{ProcessOutput, ProcessStatus};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Success,
    Partial,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleStatus {
    Success,
    Failed,
    TimedOut,
    Cancelled,
    Skipped,
}

impl ModuleStatus {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ModuleReport {
    pub module: Module,
    pub credential: String,
    pub status: ModuleStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub stdout: String,
    pub stderr: String,
}

impl ModuleReport {
    pub fn from_output(
        module: Module,
        credential: String,
        output: ProcessOutput,
        duration_ms: u128,
    ) -> Self {
        let status = match output.status {
            ProcessStatus::Completed if output.exit_code == Some(0) => ModuleStatus::Success,
            ProcessStatus::Completed | ProcessStatus::LaunchError => ModuleStatus::Failed,
            ProcessStatus::TimedOut => ModuleStatus::TimedOut,
            ProcessStatus::Cancelled => ModuleStatus::Cancelled,
        };
        Self {
            module,
            credential,
            status,
            exit_code: output.exit_code,
            duration_ms,
            stdout: output.stdout,
            stderr: output.stderr,
        }
    }

    pub fn skipped(module: Module, credential: String, reason: &str) -> Self {
        Self {
            module,
            credential,
            status: ModuleStatus::Skipped,
            exit_code: None,
            duration_ms: 0,
            stdout: String::new(),
            stderr: reason.to_owned(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TargetReport {
    pub target: String,
    pub status: TargetStatus,
    pub duration_ms: u128,
    pub successful_credentials: usize,
    pub modules: Vec<ModuleReport>,
    pub error: Option<String>,
}

impl TargetReport {
    pub fn pending(target: String) -> Self {
        Self {
            target,
            status: TargetStatus::Cancelled,
            duration_ms: 0,
            successful_credentials: 0,
            modules: Vec::new(),
            error: Some("scan cancelled before target started".to_owned()),
        }
    }

    pub fn worker_panic(target: String, duration_ms: u128) -> Self {
        Self {
            target,
            status: TargetStatus::Failed,
            duration_ms,
            successful_credentials: 0,
            modules: Vec::new(),
            error: Some("target worker terminated unexpectedly".to_owned()),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ScanReport {
    pub schema_version: u32,
    pub tool: &'static str,
    pub version: &'static str,
    pub started_unix: u64,
    pub duration_ms: u128,
    pub status: TargetStatus,
    pub targets: Vec<TargetReport>,
}

impl ScanReport {
    pub fn new(targets: Vec<TargetReport>, duration_ms: u128) -> Self {
        let status = aggregate_status(&targets);
        Self {
            schema_version: 1,
            tool: "ad-sweep",
            version: env!("CARGO_PKG_VERSION"),
            started_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            duration_ms,
            status,
            targets,
        }
    }

    pub fn succeeded(&self) -> bool {
        self.status == TargetStatus::Success
    }
}

fn aggregate_status(targets: &[TargetReport]) -> TargetStatus {
    if targets.is_empty()
        || targets
            .iter()
            .any(|target| target.status == TargetStatus::Failed)
    {
        return TargetStatus::Failed;
    }
    if targets
        .iter()
        .any(|target| target.status == TargetStatus::Cancelled)
    {
        return TargetStatus::Cancelled;
    }
    if targets
        .iter()
        .any(|target| target.status == TargetStatus::Partial)
    {
        return TargetStatus::Partial;
    }
    TargetStatus::Success
}

pub fn unc_path(host: &str, share: &str) -> String {
    format!(r"\\{host}\{share}")
}

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("cannot create report {path}: {source}")]
    Create {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot serialize report: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("cannot write report {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

pub fn write_json_new(path: &Path, report: &ScanReport) -> Result<(), ReportError> {
    let display_path = path.display().to_string();
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file: File = options.open(path).map_err(|source| ReportError::Create {
        path: display_path.clone(),
        source,
    })?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, report)?;
    writer
        .write_all(b"\n")
        .and_then(|_| writer.flush())
        .map_err(|source| ReportError::Write {
            path: display_path,
            source,
        })
}
