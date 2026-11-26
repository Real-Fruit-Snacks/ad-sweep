use std::io::IsTerminal;

use anstyle::{Color, RgbColor, Style};

use crate::report::{ModuleStatus, ScanReport, TargetStatus};

#[derive(Clone, Copy)]
pub enum Level {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Copy)]
pub struct Console {
    color: bool,
}

impl Console {
    pub fn stdout(no_color_flag: bool) -> Self {
        let no_color_env = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        let dumb_terminal = std::env::var("TERM").is_ok_and(|term| term == "dumb");
        Self {
            color: !(no_color_flag
                || no_color_env
                || dumb_terminal
                || !std::io::stdout().is_terminal()),
        }
    }

    pub const fn plain() -> Self {
        Self { color: false }
    }

    #[cfg(test)]
    const fn colored() -> Self {
        Self { color: true }
    }

    pub fn line(self, level: Level, message: impl AsRef<str>) -> String {
        let (prefix, rgb) = match level {
            Level::Info => ("[i]", RgbColor(116, 184, 232)),
            Level::Success => ("[ok]", RgbColor(61, 220, 151)),
            Level::Warning => ("[!]", RgbColor(255, 194, 71)),
            Level::Error => ("[x]", RgbColor(255, 92, 108)),
        };
        if self.color {
            let style = Style::new().fg_color(Some(Color::Rgb(rgb)));
            format!(
                "{}{}{} {}",
                style.render(),
                prefix,
                style.render_reset(),
                message.as_ref()
            )
        } else {
            format!("{} {}", prefix, message.as_ref())
        }
    }

    pub fn report(self, report: &ScanReport) -> String {
        let mut lines = vec![self.line(
            Level::Info,
            format!(
                "ad-sweep v{} · {} target(s)",
                env!("CARGO_PKG_VERSION"),
                report.targets.len()
            ),
        )];
        for target in &report.targets {
            let target_level = match target.status {
                TargetStatus::Success => Level::Success,
                TargetStatus::Partial | TargetStatus::Cancelled => Level::Warning,
                TargetStatus::Failed => Level::Error,
            };
            lines.push(self.line(
                target_level,
                format!("{} · {} ms", target.target, target.duration_ms),
            ));
            if let Some(error) = &target.error {
                lines.push(self.line(Level::Error, error));
            }
            for module in &target.modules {
                let level = match module.status {
                    ModuleStatus::Success => Level::Success,
                    ModuleStatus::Skipped | ModuleStatus::Cancelled => Level::Warning,
                    ModuleStatus::Failed | ModuleStatus::TimedOut => Level::Error,
                };
                lines.push(self.line(
                    level,
                    format!(
                        "{} · {} · {} · {} · {} ms",
                        target.target,
                        module.module.name(),
                        module.credential,
                        module.status.name(),
                        module.duration_ms
                    ),
                ));
                for text in [&module.stdout, &module.stderr] {
                    if !text.trim().is_empty() {
                        for line in text.lines() {
                            lines.push(self.line(Level::Info, line));
                        }
                    }
                }
            }
        }
        let (level, message) = match report.status {
            TargetStatus::Success => (Level::Success, "scan completed".to_owned()),
            TargetStatus::Partial => (
                Level::Warning,
                "scan completed with partial results".to_owned(),
            ),
            TargetStatus::Failed => (Level::Error, "scan failed or was incomplete".to_owned()),
            TargetStatus::Cancelled => (Level::Warning, "scan cancelled".to_owned()),
        };
        lines.push(self.line(level, message));
        lines.push(String::new());
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Module;
    use crate::report::{ModuleReport, TargetReport};
    use crate::runner::{ProcessOutput, ProcessStatus};

    #[test]
    fn plain_status_needs_no_color() {
        assert_eq!(Console::plain().line(Level::Success, "done"), "[ok] done");
        assert_eq!(Console::plain().line(Level::Error, "failed"), "[x] failed");
    }

    #[test]
    fn colored_status_uses_rfs_truecolor() {
        let line = Console::colored().line(Level::Success, "done");
        assert!(line.contains("38;2;61;220;151m[ok]"));
        assert!(line.ends_with("\u{1b}[0m done"));
    }

    #[test]
    fn human_report_includes_module_output_without_shell_prompts() {
        let module = ModuleReport::from_output(
            Module::Shares,
            "anonymous".to_owned(),
            ProcessOutput {
                status: ProcessStatus::Completed,
                exit_code: Some(0),
                stdout: "SYSVOL READ".to_owned(),
                stderr: String::new(),
            },
            12,
        );
        let target = TargetReport {
            target: "dc01".to_owned(),
            status: TargetStatus::Success,
            duration_ms: 12,
            successful_credentials: 1,
            modules: vec![module],
            error: None,
        };
        let report = ScanReport::new(vec![target], 12);
        let rendered = Console::plain().report(&report);
        assert!(rendered.contains("[i] SYSVOL READ"));
        assert!(rendered.contains("[ok] scan completed"));
        assert!(!rendered.contains("$ "));
    }
}
