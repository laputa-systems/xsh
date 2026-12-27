//! `xsht frontend-stats` and `xsht runtime-stats`: profiling commands that are
//! not listed in help.
//!
//! They stay private to the library and are dispatched by the binary entry
//! because their allocation reports require the global allocator installed by
//! the `xsht` executable.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use xsh::execution::script::RunOptions;
use xsh::frontend_stats::{DEFAULT_ROOTS, measure_roots};
use xsh::mem_track;
use xsh::runtime_stats::run_script_with_phase_report;

const FRONTEND_STATS: &str = "frontend-stats";
const RUNTIME_STATS: &str = "runtime-stats";

const FRONTEND_HELP: &str = "\
xsht frontend-stats

Usage:
  xsht frontend-stats [--json|--text] [ROOT ...]

With no roots, measures the frontend fixture corpus.
";

const RUNTIME_HELP: &str = "\
xsht runtime-stats

Usage:
  xsht runtime-stats --json REPORT SCRIPT [-- ARGS...]

Runs one ordinary indexed script and writes thread-attributed allocation traffic
to REPORT. Script stdout and stderr are preserved; the report is never mixed
into stdout. process.script_path() returns SCRIPT as written, also a relative
path or a symlink alias. In phase records, live_bytes and peak_bytes track a
saturating thread-local balance and its peak. Neither is a phase delta, live
process heap bytes, or RSS. A cross-thread free may be missed or debited to
the freeing thread. alloc_count and alloc_bytes measure allocation requests,
not retained bytes. Worker peaks also reflect thread-local allocation pressure,
not exact concurrent live bytes. Worker attribution covers setup, result
buffering, item evaluation, and fused reduction.
The wall_time_ns object records diagnostic monotonic wall time
for actual preparation and execution boundaries. The cpu_time_ns object records
process CPU across all XSH threads at the same boundaries, excluding descendants
and blocking or scheduled-out time. Parallel CPU may exceed wall time; their
difference is not wait time. Combined check/solve/fact-build
and lower/verify/install phases are not split. Null means a phase was not reached.
The allocation_by_phase object charges the construction allocation requests to
the same preparation phases when they were made on the preparing thread;
preparation_other_exclusive is the remainder of construction that no preparation
phase covers. These instrumented durations are not performance samples or
first-output latency.
";

/// Runs the statistics command the process was started as and returns its exit
/// status, or `None` when the arguments name any other command.
pub(crate) fn run() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    let command = match args.next()?.to_str()? {
        FRONTEND_STATS => FRONTEND_STATS,
        RUNTIME_STATS => RUNTIME_STATS,
        _ => return None,
    };
    let mut rest = Vec::new();
    for (index, arg) in args.enumerate() {
        match arg.into_string() {
            Ok(arg) => rest.push(arg),
            Err(_) => {
                eprintln!("xsht {command}: argument {} is not valid UTF-8", index + 2);
                return Some(ExitCode::from(2));
            }
        }
    }
    mem_track::enable_tracking();
    Some(if command == FRONTEND_STATS {
        frontend_stats(rest)
    } else {
        runtime_stats(rest)
    })
}

fn frontend_stats(args: Vec<String>) -> ExitCode {
    let mut json = false;
    let mut roots = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--text" => json = false,
            "--help" | "-h" => {
                print!("{FRONTEND_HELP}");
                return ExitCode::SUCCESS;
            }
            _ if arg.starts_with('-') => {
                eprintln!("xsht {FRONTEND_STATS}: unknown option `{arg}`");
                return ExitCode::from(2);
            }
            _ => roots.push(PathBuf::from(arg)),
        }
    }
    if roots.is_empty() {
        roots.extend(DEFAULT_ROOTS.iter().map(PathBuf::from));
    }

    match measure_roots(&roots) {
        Ok(stats) => {
            if json {
                print!("{}", stats.to_json());
            } else {
                print!("{}", stats.to_text());
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xsht {FRONTEND_STATS}: {error}");
            ExitCode::from(1)
        }
    }
}

struct RuntimeStatsRun {
    report: PathBuf,
    options: RunOptions,
}

fn runtime_stats(args: Vec<String>) -> ExitCode {
    let run = match parse_runtime_stats(args) {
        Ok(Some(run)) => run,
        Ok(None) => {
            print!("{RUNTIME_HELP}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("xsht {RUNTIME_STATS}: {message}");
            return ExitCode::from(2);
        }
    };
    let (measured, report) = run_script_with_phase_report(run.options);
    let _ = std::io::stdout().lock().write_all(&measured.output.stdout);
    let _ = std::io::stderr().lock().write_all(&measured.output.stderr);
    if let Err(error) = std::fs::write(&run.report, report) {
        eprintln!(
            "xsht {RUNTIME_STATS}: failed to write '{}': {error}",
            run.report.display()
        );
        return ExitCode::from(2);
    }
    ExitCode::from(measured.output.status)
}

fn parse_runtime_stats(args: Vec<String>) -> Result<Option<RuntimeStatsRun>, String> {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Ok(None);
    }
    if args.is_empty() {
        return Err("--json REPORT and SCRIPT are required; use --help for usage".to_string());
    }
    if args.first().map(String::as_str) != Some("--json") {
        return Err("--json REPORT is required".to_string());
    }
    let report = args
        .get(1)
        .ok_or_else(|| "REPORT is required after --json".to_string())?;
    let script = args
        .get(2)
        .ok_or_else(|| "SCRIPT is required after REPORT".to_string())?;
    if script.starts_with('-') {
        return Err("SCRIPT must follow REPORT directly".to_string());
    }
    let script_args = if matches!(args.get(3).map(String::as_str), Some("--")) {
        args[4..].to_vec()
    } else {
        args[3..].to_vec()
    };
    Ok(Some(RuntimeStatsRun {
        report: PathBuf::from(report),
        options: RunOptions {
            script: script.clone(),
            args: script_args.into_iter().map(Into::into).collect(),
            coverage_trace_dir: None,
        },
    }))
}
