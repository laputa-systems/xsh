use std::process::ExitCode;
use std::ffi::{OsStr, OsString};
use xsh::execution::script::{
    RunOptions, ScriptOutput, on_preparation_stack, run_script_with_shared_stdio, run_startup,
};
use xsh::process::{clear_cancellation_request, install_cancellation_signal_handlers};

struct OptionSpec {
    names: &'static [&'static str],
    description: &'static str,
}

const HELP: OptionSpec = OptionSpec { names: &["-h", "--help"], description: "Print this reference and exit" };
const VERSION: OptionSpec = OptionSpec { names: &["-V", "--version"], description: "Print the version and source revision and exit" };
const BUILD_INFO: OptionSpec = OptionSpec { names: &["--build-info"], description: "Print the version, source revision and C library identity and exit" };
const STARTUP: OptionSpec = OptionSpec { names: &["--startup"], description: "Boot the interpreter and exit without running a program" };
const EXAMPLES: &[&[&str]] = &[&["hello.xsh"], &["hello.xsh", "--", "word"]];

fn help() -> String {
    let mut text = format!("{}\n\nUsage:\n  xsh SCRIPT [ARGS...]\n  xsh -- SCRIPT [ARGS...]\n  xsh SCRIPT -- [ARGS...]\n  xsh --startup\n  xsh -V | --version\n  xsh --build-info\n\nArguments:\n  SCRIPT    Required script path; no default\n  ARGS...   Optional, repeated script arguments\n\nOptions:\n", xsh::version::version_line("xsh", env!("CARGO_PKG_VERSION")));
    for option in [&HELP, &VERSION, &BUILD_INFO, &STARTUP] {
        text.push_str(&format!("  {:<16} {}\n", option.names.join(", "), option.description));
    }
    text.push_str("\nUse -- before a script path or first script argument that could be ambiguous.\nA script that the system starts by its first line gets every word, also --.\nRun xsht --help for checking, testing, tracing and other tooling.\n\nExamples:\n");
    for example in EXAMPLES {
        text.push_str(&format!("  xsh {}\n", example.join(" ")));
    }
    text.push('\n');
    text.push_str(include_str!("owned-help.txt"));
    text
}

/// Runs the process's program, which takes its arguments, under the signal handlers that every run has.
pub fn as_process(program: impl FnOnce(Vec<OsString>) -> ExitCode) -> ExitCode {
    clear_cancellation_request();
    let _signal_guard = match install_cancellation_signal_handlers() {
        // Restoring the old dispositions before process exit can let a late signal replace the exit status.
        Ok(guard) => std::mem::ManuallyDrop::new(guard),
        Err(error) => {
            eprintln!("xsh: failed to install signal handlers: {error}");
            return ExitCode::from(2);
        }
    };
    program(std::env::args_os().skip(1).collect())
}

pub fn main() -> ExitCode { as_process(run) }

fn run(args: Vec<OsString>) -> ExitCode {
    if let Some(option) = args.first().and_then(|word| word.to_str())
        && (VERSION.names.contains(&option)
            || BUILD_INFO.names.contains(&option)
            || option == STARTUP.names[0])
    {
        if let Err(message) = validate_text_arguments(&args) {
            eprintln!("xsh: {message}");
            return ExitCode::from(2);
        }
        if args.len() != 1 {
            eprintln!("xsh: {option} does not take arguments");
            return ExitCode::from(2);
        }
        if option == STARTUP.names[0] {
            return finish(run_startup());
        }
        if BUILD_INFO.names.contains(&option) {
            return write_launcher_stdout(&xsh::version::build_info_output("xsh", env!("CARGO_PKG_VERSION")));
        }
        return write_launcher_stdout(&xsh::version::version_output("xsh", env!("CARGO_PKG_VERSION"), &std::io::stdout()));
    }

    match parse_run(args, started_script().as_deref()) {
        Ok(None) => write_launcher_stdout(&help()),
        Ok(Some(options)) => {
            let output = on_preparation_stack(move || run_script_with_shared_stdio(options));
            finish(output)
        }
        Err(message) => {
            eprintln!("xsh: {message}");
            ExitCode::from(2)
        }
    }
}

/// The path the kernel was asked to run, when it can be known. For a script
/// whose first line names this interpreter that is the script itself.
fn started_script() -> Option<OsString> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(OsStr::from_bytes(rustix::param::linux_execfn().to_bytes()).to_owned())
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Reads `xsh SCRIPT [--] [ARGS...]`. The `--` belongs to `xsh`, unless the
/// kernel started SCRIPT as a program of its own: then the caller never named
/// `xsh`, and every word after the script's name is for the script. Dropping
/// one there would turn the file name in `rm -- -r` into an option.
fn parse_run(args: Vec<OsString>, started: Option<&OsStr>) -> Result<Option<RunOptions>, String> {
    if args.is_empty() || args.first().and_then(|word| word.to_str()).is_some_and(|word| HELP.names.contains(&word)) {
        validate_text_arguments(&args)?;
        return Ok(None);
    }

    let mut index = 0;
    if let Some(arg) = args.get(index) {
        let text = arg.to_str().ok_or_else(|| format!("argument {} is not valid UTF-8", index + 1))?;
        match text {
            "--" => {}
            "-i" | "--interactive" => {
                return Err("interactive mode moved to `xshi`; run `xshi` instead".to_string());
            }
            "--pid1" => {
                return Err("PID 1 mode is not supported by `xsh`".to_string());
            }
            "--trace"
            | "--raw"
            | "--trace-format"
            | "--trace-file"
            | "--syscalls"
            | "--trace-top-syscalls"
            | "--trace-limit" => return Err(trace_moved_message()),
            "run" | "check" | "fmt" | "lint" | "ast" | "trace" => {
                return Err("xsh does not take subcommands; use xsht for tools".to_string());
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown xsh option '{other}'"));
            }
            _ => {}
        }
    }
    if matches!(args.get(index).and_then(|word| word.to_str()), Some("--")) {
        index += 1;
        let script = args
            .get(index)
            .ok_or_else(|| "SCRIPT is required after `--`".to_string())?
            .to_str().ok_or_else(|| format!("argument {} is not valid UTF-8", index + 1))?
            .to_owned();
        index += 1;
        return Ok(Some(RunOptions {
            script,
            args: args[index..].to_vec(),
            coverage_trace_dir: None,
        }));
    }

    let script = args
        .get(index)
        .ok_or_else(|| "SCRIPT is required".to_string())?
        .to_str().ok_or_else(|| format!("argument {} is not valid UTF-8", index + 1))?
        .to_owned();
    index += 1;
    let own_program = started.is_some_and(|path| path == OsStr::new(&script));
    let script_args = if !own_program && matches!(args.get(index).and_then(|word| word.to_str()), Some("--")) {
        args[index + 1..].to_vec()
    } else {
        args[index..].to_vec()
    };

    Ok(Some(RunOptions {
        script,
        args: script_args,
        coverage_trace_dir: None,
    }))
}

fn validate_text_arguments(arguments: &[OsString]) -> Result<(), String> {
    for (index, argument) in arguments.iter().enumerate() {
        if argument.to_str().is_none() {
            return Err(format!("argument {} is not valid UTF-8", index + 1));
        }
    }
    Ok(())
}

fn trace_moved_message() -> String {
    "trace options moved to `xsht trace`; run `xsht trace SCRIPT [ARGS...]`".to_string()
}

fn write_launcher_stdout(text: &str) -> ExitCode {
    use std::io::Write;

    let mut stdout = std::io::stdout().lock();
    if let Err(error) = stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        let _ = writeln!(std::io::stderr().lock(), "xsh: failed to write stdout: {error}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

pub fn finish(output: ScriptOutput) -> ExitCode {
    use std::io::Write;

    let _ = std::io::stdout().lock().write_all(&output.stdout);
    let _ = std::io::stderr().lock().write_all(&output.stderr);
    ExitCode::from(output.status)
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn examples_parse_without_running_scripts() {
        for example in EXAMPLES {
            assert!(matches!(parse_run(example.iter().map(OsString::from).collect(), None), Ok(Some(_))));
        }
    }

    #[test]
    fn a_script_started_as_a_program_gets_every_word() {
        let words = |started: Option<&str>| {
            let args = ["/bin/rm", "--", "-r"].iter().map(OsString::from).collect();
            parse_run(args, started.map(OsStr::new)).unwrap().unwrap().args
        };
        assert_eq!(words(Some("/bin/rm")), ["--", "-r"]);
        assert_eq!(words(Some("/bin/xsh")), ["-r"]);
        assert_eq!(words(None), ["-r"]);
    }
}
