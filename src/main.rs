use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ad_sweep::app::{self, Execution};
use ad_sweep::cli::{Cli, Module};
use ad_sweep::console::{Console, Level};
use ad_sweep::report::write_json_new;
use ad_sweep::runner::ProcessRunner;
use clap::Parser;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let console = if cli.json {
        Console::plain()
    } else {
        Console::stdout(cli.no_color)
    };
    let cancellation = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancellation);
    if let Err(error) = ctrlc::set_handler(move || {
        signal.store(true, Ordering::Relaxed);
    }) {
        eprintln!(
            "{}",
            console.line(
                Level::Error,
                format!("cannot install Ctrl+C handler: {error}")
            )
        );
        return ExitCode::FAILURE;
    }

    match app::execute(&cli, &ProcessRunner, cancellation) {
        Ok(Execution::Modules) => {
            for module in Module::ALL {
                println!("{}\t{}", module.name(), module.description());
            }
            ExitCode::SUCCESS
        }
        Ok(Execution::Scan(report)) => {
            if let Some(path) = &cli.output {
                if let Err(error) = write_json_new(path, &report) {
                    eprintln!("{}", console.line(Level::Error, error.to_string()));
                    return ExitCode::FAILURE;
                }
            }
            if cli.json {
                match serde_json::to_string_pretty(&report) {
                    Ok(json) => println!("{json}"),
                    Err(error) => {
                        eprintln!(
                            "{}",
                            console.line(Level::Error, format!("cannot serialize report: {error}"))
                        );
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                print!("{}", console.report(&report));
                if let Some(path) = &cli.output {
                    print!(
                        "{}",
                        console.line(
                            Level::Success,
                            format!("report written to {}", path.display())
                        )
                    );
                }
            }
            if report.succeeded() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{}", console.line(Level::Error, error.to_string()));
            ExitCode::from(if error.is_usage() { 2 } else { 1 })
        }
    }
}
