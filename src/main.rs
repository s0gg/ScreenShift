//! Command line version.

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    use screenshift::cli::{self, Invocation, USAGE};
    use screenshift::planner::plan;
    use screenshift::win32::desktop::{self, RunError};

    fn execute(invocation: Invocation) -> Result<ExitCode, RunError> {
        match invocation {
            Invocation::Help => println!("{USAGE}"),
            Invocation::Version => println!("screenshift {}", screenshift::VERSION),
            Invocation::List => {
                let s = desktop::snapshot()?;
                for m in &s.monitors {
                    let primary = if m.primary { ", primary" } else { "" };
                    let (b, scale) = (m.bounds, m.dpi * 100 / 96);
                    println!(
                        "Monitor {}: {}×{} at ({}, {}), {scale}%{primary}",
                        m.number,
                        b.width(),
                        b.height(),
                        b.left,
                        b.top
                    );
                    for w in s.windows.iter().filter(|w| w.monitor == m.number) {
                        println!("  [{}] {}", w.state, w.title);
                    }
                }
            }
            Invocation::Run { command, dry_run: true } => {
                let s = desktop::snapshot()?;
                for p in plan(&s, command)? {
                    let Some(w) = s.windows.iter().find(|w| w.id == p.window) else { continue };
                    println!("Monitor {} → {}: [{}] {}", w.monitor, p.target, w.state, w.title);
                }
            }
            Invocation::Run { command, dry_run: false } => {
                let report = desktop::run(command)?;
                println!("Moved {} window(s)", report.moved);
                for f in &report.failures {
                    eprintln!("Could not move: {} ({})", f.title, f.message);
                }
                if !report.failures.is_empty() {
                    return Ok(ExitCode::FAILURE);
                }
            }
        }
        Ok(ExitCode::SUCCESS)
    }

    desktop::enable_dpi_awareness();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = cli::parse(&args).map_err(RunError::from).and_then(execute);
    result.unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        ExitCode::from(2)
    })
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("ScreenShift only runs on Windows");
    ExitCode::FAILURE
}
