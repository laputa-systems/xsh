use crate::xsht::api::{ApiDetails, ApiFormat, ApiOptions};
use crate::xsht::cli::{
    AnnotationPolicy, AnnotationSelection, CheckFormat, CliOutput, StageTimings, TraceFormat, TraceOptions, ProfileMode, ProfileOptions, profile_script,
    api_command, query_syntax, check_paths_timed, compare_paths_timed, desugar_script, format_files, grep_scripts,
    highlight_script, lint_files_selected_timed, module_graph, refactor_scripts, surface_command, trace_script,
};
use crate::xsht::commands::{self, ParsedArgs};
use crate::xsht::guide;
use crate::xsht::help::{command_help as generated_command_help, root_help, topic_help};
use crate::xsht::test::{TestOptions, test_scripts};
#[cfg(feature = "native-tests")]
use crate::xsht::test::install_test_cancellation_signal_handlers;
use std::process::ExitCode;
use xsh::diagnostic::{DiagnosticCode, DiagnosticFamily};
use xsh::process::{clear_cancellation_request, install_cancellation_signal_handlers};

/// Binary entry for the hidden statistics commands, which require the
/// `xsht` binary's counting global allocator. Library callers should use
/// [`main`] for the ordinary command-line interface.
#[doc(hidden)]
pub fn main_with_stats() -> ExitCode {
    match crate::stats::run() {
        Some(status) => status,
        None => main(),
    }
}

pub fn main() -> ExitCode {
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .enumerate()
        .map(|(index, arg)| {
            arg.into_string()
                .map_err(|_| format!("argument {} is not valid UTF-8", index + 1))
        })
        .collect()
    {
        Ok(args) => args,
        Err(message) => {
            eprintln!("xsht: {message}");
            return ExitCode::from(2);
        }
    };
    clear_cancellation_request();
    let _signal_guard = match install_cancellation_signal_handlers() {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("xsht: failed to install signal handlers: {error}");
            return ExitCode::from(2);
        }
    };
    match parse_tool(args) {
        Ok(Command::Help(text) | Command::Text(text)) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Ok(Command::Compare { original_root, candidate_root, paths }) => finish_timed("check", |timings| {
            compare_paths_timed(&original_root, &candidate_root, &paths, timings)
        }),
        Ok(Command::Check {
            paths,
            annotation_selection,
            summary,
            format,
        }) => finish_timed("check", |timings| {
            check_paths_timed(&paths, annotation_selection, summary, format, timings)
        }),
        Ok(Command::Fmt { files, check }) => finish_command(|| format_files(&files, check)),
        Ok(Command::Lint {
            files,
            fix,
            runless,
            only,
            exact,
            deny_notes,
        }) => finish_timed("lint", |timings| {
            lint_files_selected_timed(&files, fix, runless, only, exact, deny_notes, timings)
        }),
        Ok(Command::Ast { script, at, kind, name, json }) => finish_command(|| query_syntax(&script, at, kind.as_deref(), name.as_deref(), json)),
        Ok(Command::ModuleGraph { root, entries }) => finish_command(|| module_graph(&root, &entries)),
        Ok(Command::Surface { root, files }) => finish_command(|| surface_command(root.as_deref(), &files)),
        Ok(Command::Highlight { script }) => finish_command(|| highlight_script(&script)),
        Ok(Command::Desugar { script }) => finish_command(|| desugar_script(&script)),
        Ok(Command::Trace { options }) => finish_command(|| trace_script(options)),
        Ok(Command::Profile { options }) => finish_command(|| profile_script(options)),
        Ok(Command::Api { options }) => finish_command(|| api_command(&options)),
        Ok(Command::Test { options }) => {
            // The isolation parent drains supervised workers even after a
            // repeated interruption. Its private test worker still uses the
            // normal native test cancellation behavior.
            #[cfg(feature = "native-tests")]
            if !options.isolate_files && let Err(error) = install_test_cancellation_signal_handlers() {
                eprintln!("xsht: failed to install signal handlers: {error}");
                return ExitCode::from(2);
            }
            finish_command(|| test_scripts(options))
        }
        #[cfg(feature = "native-tests")]
        Ok(Command::TestFileSupervisor { directory, parent, options }) => {
            match crate::xsht::test::supervise_test_file(&directory, parent, &options) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("xsht: {}", error.detail());
                    ExitCode::from(error.exit_code())
                }
            }
        }
        Ok(Command::Grep { pattern, files }) => finish_command(|| grep_scripts(&pattern, &files)),
        Ok(Command::Refactor {
            pattern,
            replacement,
            files,
            dry_run,
        }) => finish_command(|| refactor_scripts(&pattern, &replacement, &files, dry_run)),
        #[cfg(feature = "native-tests")]
        Ok(Command::TestFakeRun {
            options,
            linux,
            unix,
        }) => {
            let output = xsh::execution::script::run_script_with_test_fakes(options, linux, unix);
            use std::io::Write;
            let _ = std::io::stdout().lock().write_all(&output.stdout);
            let _ = std::io::stderr().lock().write_all(&output.stderr);
            ExitCode::from(output.status)
        }
        Err(message) => {
            eprintln!("xsht: {message}");
            ExitCode::from(2)
        }
    }
}

enum Command {
    Help(String),
    /// Static listing output, such as `xsht lint --list`.
    Text(String),
    Compare {
        original_root: String,
        candidate_root: String,
        paths: Vec<String>,
    },
    Check {
        paths: Vec<String>,
        annotation_selection: Option<AnnotationSelection>,
        summary: bool,
        format: CheckFormat,
    },
    Fmt {
        files: Vec<String>,
        check: bool,
    },
    Lint {
        files: Vec<String>,
        fix: bool,
        runless: bool,
        only: Option<Vec<DiagnosticCode>>,
        exact: bool,
        deny_notes: bool,
    },
    Ast {
        script: String,
        at: Option<usize>,
        kind: Option<String>,
        name: Option<String>,
        json: bool,
    },
    ModuleGraph {
        root: String,
        entries: Vec<String>,
    },
    Surface {
        root: Option<String>,
        files: Vec<String>,
    },
    Highlight {
        script: String,
    },
    Desugar {
        script: String,
    },
    Trace {
        options: TraceOptions,
    },
    Profile { options: ProfileOptions },
    Api {
        options: ApiOptions,
    },
    Test {
        options: TestOptions,
    },
    #[cfg(feature = "native-tests")]
    TestFileSupervisor { directory: std::path::PathBuf, parent: rustix::process::Pid, options: Vec<String> },
    Grep {
        pattern: String,
        files: Vec<String>,
    },
    Refactor {
        pattern: String,
        replacement: String,
        files: Vec<String>,
        dry_run: bool,
    },
    /// Harness-internal: runs a script under the `linux` and `unix` test
    /// fakes for `test.run_script`/`test.run_xsh` after the test called
    /// `test.linux_fake` or `test.unix_fake`. Not listed in help.
    #[cfg(feature = "native-tests")]
    TestFakeRun {
        options: xsh::execution::script::RunOptions,
        linux: Option<xsh::execution::evaluator::LinuxFake>,
        unix: Option<xsh::execution::evaluator::UnixFake>,
    },
}

fn parse_tool(args: Vec<String>) -> Result<Command, String> {
    let Some(command) = args.first().map(String::as_str) else {
        return Ok(Command::Help(root_help()));
    };

    match command {
        "--help" | "-h" => Ok(Command::Help(root_help())),
        "--version" | "-V" => Ok(Command::Text(xsh::version::version_output("xsht", env!("CARGO_PKG_VERSION"), &std::io::stdout()))),
        "--build-info" => Ok(Command::Text(xsh::version::build_info_output("xsht", env!("CARGO_PKG_VERSION")))),
        "--startup" => Ok(Command::Text(String::new())),
        "help" => parse_help(&args[1..]),
        "guide" => parse_guide(&args[1..]),
        "check" => parse_check(&args[1..]),
        "fmt" => parse_fmt(&args[1..]),
        "lint" => parse_lint(&args[1..]),
        "ast" => parse_ast(&args[1..]),
        "module-graph" => parse_module_graph(&args[1..]),
        "surface" => parse_surface(&args[1..]),
        "grammar" => parse_grammar(&args[1..]),
        "highlight" => parse_highlight(&args[1..]),
        "desugar" => parse_desugar(&args[1..]),
        "trace" => parse_trace(&args[1..]),
        "profile" => parse_profile(&args[1..]),
        "api" => parse_api(&args[1..]),
        "ir-tags" => parse_ir_tags(&args[1..]),
        "test" => parse_test(&args[1..]),
        #[cfg(feature = "native-tests")]
        "__test-file-worker" => {
            let Some(directory) = args.get(1) else { return Err("missing file worker directory".into()); };
            match parse_test(&args[2..])? {
                Command::Test { mut options } => {
                    if options.isolate_files { return Err("a file worker cannot itself isolate files".into()); }
                    options.worker_directory = Some(directory.into());
                    Ok(Command::Test { options })
                }
                _ => Err("invalid file worker request".into()),
            }
        }
        #[cfg(feature = "native-tests")]
        "__test-file-supervisor" => {
            let [_, directory, parent, options @ ..] = args.as_slice() else { return Err("invalid file supervisor request".into()); };
            let parent = parent.parse::<i32>().ok().and_then(rustix::process::Pid::from_raw).ok_or("invalid file supervisor parent")?;
            Ok(Command::TestFileSupervisor { directory: directory.into(), parent, options: options.to_vec() })
        }
        "grep" => parse_grep(&args[1..]),
        "refactor" => parse_refactor(&args[1..]),
        #[cfg(feature = "native-tests")]
        TEST_FAKE_RUN => parse_test_fake_run(&args[1..]),
        "run" => Err("xsht has no `run`; use xsh SCRIPT instead".to_string()),
        other => Err(format!("unknown command '{other}'")),
    }
}

#[cfg(feature = "native-tests")]
pub(crate) const TEST_FAKE_RUN: &str = "__test-fake-run";

/// `__test-fake-run [--fake MODULE | --fake MODULE.KEY=VALUE]... SCRIPT -- [ARGS...]`
///
/// `--fake MODULE` installs that module's fake; a setting installs it too.
#[cfg(feature = "native-tests")]
fn parse_test_fake_run(args: &[String]) -> Result<Command, String> {
    let usage = || {
        format!("usage: xsht {TEST_FAKE_RUN} [--fake MODULE[.KEY=VALUE]]... SCRIPT -- [ARGS...]")
    };
    let mut linux: Option<xsh::execution::evaluator::LinuxFake> = None;
    let mut unix: Option<xsh::execution::evaluator::UnixFake> = None;
    let mut rest = args;
    while let [flag, setting, tail @ ..] = rest
        && flag == "--fake"
    {
        let (module, assignment) = match setting.split_once('.') {
            Some((module, assignment)) => (module, Some(assignment)),
            None => (setting.as_str(), None),
        };
        let pair = match assignment {
            Some(assignment) => Some(
                assignment
                    .split_once('=')
                    .ok_or_else(|| format!("fake setting '{setting}' is not MODULE.KEY=VALUE"))?,
            ),
            None => None,
        };
        match module {
            "linux" => {
                let fake = linux.get_or_insert_default();
                if let Some((key, value)) = pair {
                    fake.set(key, value)?;
                }
            }
            "unix" => {
                let fake = unix.get_or_insert_default();
                if let Some((key, value)) = pair {
                    fake.set(key, value)?;
                }
            }
            other => return Err(format!("unknown fake module '{other}'")),
        }
        rest = tail;
    }
    let [script, separator, script_args @ ..] = rest else {
        return Err(usage());
    };
    if separator != "--" {
        return Err(usage());
    }
    Ok(Command::TestFakeRun {
        options: xsh::execution::script::RunOptions {
            script: script.clone(),
            args: script_args.iter().map(Into::into).collect(),
            coverage_trace_dir: None,
        },
        linux,
        unix,
    })
}

fn parse_help(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Help(root_help())),
        [flag] if flag == "-h" || flag == "--help" => Ok(Command::Help(command_help_text("help"))),
        [name] => help_for_command(name)
            .or_else(|| topic_help(name))
            .map(Command::Help)
            .ok_or_else(|| format!("unknown command or help topic '{name}'")),
        _ => Err("`xsht help` accepts at most one command or topic".to_string()),
    }
}

fn help_for_command(command: &str) -> Option<String> {
    generated_command_help(command)
}

fn command_help_text(command: &str) -> String {
    help_for_command(command).expect("help metadata must cover every parsed command")
}

/// Sorts the command's arguments through its declared options; `build`
/// interprets them. `-h` and `--help` produce the command's help instead.
fn parse_command(
    name: &str,
    args: &[String],
    build: impl FnOnce(ParsedArgs) -> Result<Command, String>,
) -> Result<Command, String> {
    let spec = commands::find(name).expect("every parsed command is declared in the table");
    match commands::parse_command_args(spec, args)? {
        commands::Parsed::Help => Ok(Command::Help(command_help_text(name))),
        commands::Parsed::Args(parsed) => build(parsed),
    }
}

fn parse_check(args: &[String]) -> Result<Command, String> {
    parse_command("check", args, |parsed| {
        match (parsed.value("--compare-with"), parsed.value("--candidate-root")) {
            (Some(original_root), Some(candidate_root)) => {
                if parsed.flag("--summary") || !parsed.occurrences("--annotate").is_empty() || parsed.value("--format").is_some() {
                    return Err("`--compare-with` cannot be combined with `--annotate`, `--format` or `--summary`".into());
                }
                if parsed.positionals.is_empty() {
                    return Err("`--compare-with` requires candidate entry paths".into());
                }
                return Ok(Command::Compare {
                    original_root: original_root.into(),
                    candidate_root: candidate_root.into(),
                    paths: parsed.positionals,
                });
            }
            (None, None) => {}
            _ => return Err("`--compare-with` and `--candidate-root` must be supplied together".into()),
        }
        let annotation_selection = match parsed.occurrences("--annotate").last() {
            None => None,
            Some(None) => Some(AnnotationSelection::Configured),
            Some(Some(value)) => Some(AnnotationSelection::Policy(
                AnnotationPolicy::from_arg(value)
                    .map_err(|message| format!("invalid `xsht check --annotate`: {message}"))?,
            )),
        };
        if parsed.occurrences("--format").len() > 1 {
            return Err("`xsht check --format` may be given once".into());
        }
        let format = match parsed.value("--format") {
            None | Some("text") => CheckFormat::Text,
            Some("json") => CheckFormat::Json,
            Some(other) => return Err(format!("`xsht check --format` must be text or json, not `{other}`")),
        };
        Ok(Command::Check {
            summary: parsed.flag("--summary"),
            annotation_selection,
            format,
            paths: parsed.positionals,
        })
    })
}

/// Long enough for the slowest suite tests on a loaded machine, short enough
/// that a hung test fails the run instead of stalling it.
const DEFAULT_TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// `0` and `none` disable the limit; otherwise an XSH duration literal.
fn parse_test_timeout(value: &str) -> Result<Option<std::time::Duration>, String> {
    if value == "0" || value == "none" {
        return Ok(None);
    }
    match xsh::execution::value::DurationValue::from_literal(value) {
        Some(duration) if duration.millis == 0 => Ok(None),
        Some(duration) => Ok(Some(std::time::Duration::from_millis(duration.millis))),
        None => Err(format!(
            "`--timeout` expects a duration such as 30s or 5m, or 0 or none; got '{value}'"
        )),
    }
}

fn parse_test(args: &[String]) -> Result<Command, String> {
    let mut force_frames = false;
    let mut visible_args = Vec::with_capacity(args.len());
    for arg in args {
        if arg == "--force-frames" {
            if force_frames {
                return Err("`--force-frames` may only be used once".to_string());
            }
            force_frames = true;
        } else {
            visible_args.push(arg.clone());
        }
    }
    parse_command("test", &visible_args, |parsed| {
        let jobs = parsed
            .value("--jobs")
            .map(|value| match value.parse::<usize>() {
                Ok(n) if n > 0 => Ok(n),
                _ => Err("`--jobs` must be a positive integer".to_string()),
            })
            .transpose()?;
        let timeout = match parsed.value("--timeout") {
            Some(value) => parse_test_timeout(value)?,
            None => Some(DEFAULT_TEST_TIMEOUT),
        };
        let coverage = parsed.flag("--cov");
        let api = parsed.flag("--api");
        if api && !coverage {
            return Err("`--api` requires `--cov`".to_string());
        }
        let filters = parsed.positionals.clone();
        let list = parsed.flag("--list");
        let list_json = parsed.flag("--list-json");
        if list && list_json {
            return Err("`--list-json` cannot combine with `--list`".to_string());
        }
        let exact = parsed.flag("--exact");
        let exact_ids = parsed.values("--exact-id").into_iter().map(str::to_owned).collect::<Vec<_>>();
        if !exact_ids.is_empty() && (!filters.is_empty() || exact) {
            return Err("`--exact-id` cannot combine with FILTER or `--exact`".to_string());
        }
        let exact_ids_file = parsed.value("--exact-ids-file").map(std::path::PathBuf::from);
        if exact_ids_file.is_some() && (!filters.is_empty() || exact || !exact_ids.is_empty()) {
            return Err("`--exact-ids-file` cannot combine with FILTER, `--exact`, or `--exact-id`".to_string());
        }
        for flag in ["--record-impact", "--affected", "--affected-since", "--impact-json"] {
            if parsed.occurrences(flag).len() > 1 {
                return Err(format!("`{flag}` may only be used once"));
            }
        }
        let record_impact = parsed.value("--record-impact").map(std::path::PathBuf::from);
        let affected = parsed.value("--affected").map(std::path::PathBuf::from);
        let affected_since = parsed.value("--affected-since").map(str::to_owned);
        let shadow = parsed.flag("--shadow");
        let explain = parsed.flag("--explain");
        let impact_json = parsed.value("--impact-json").map(std::path::PathBuf::from);
        let events_jsonl = parsed.value("--events-jsonl").map(std::path::PathBuf::from);
        if list && events_jsonl.is_some() {
            return Err("`--events-jsonl` cannot combine with `--list`".to_string());
        }
        if list_json && events_jsonl.is_some() {
            return Err("`--events-jsonl` cannot combine with `--list-json`".to_string());
        }
        if exact && filters.is_empty() {
            return Err("`--exact` requires FILTER".to_string());
        }
        Ok(Command::Test {
            options: TestOptions {
                filters,
                list,
                list_json,
                exact,
                exact_ids,
                record_impact,
                affected,
                affected_since,
                shadow,
                explain,
                impact_json,
                isolate_files: parsed.flag("--isolate-files"),
                worker_directory: None,
                exact_ids_file,
                events_jsonl,
                progress: parsed.flag("--progress"),
                nocapture: parsed.flag("--nocapture"),
                fail_fast: parsed.flag("--fail-fast"),
                keep_temp: parsed.flag("--keep-temp"),
                jobs,
                timeout,
                coverage,
                api,
                coverage_json_out: parsed.value("--cov-json").map(str::to_string),
                force_frames,
            },
        })
    })
}

fn parse_ast(args: &[String]) -> Result<Command, String> {
    parse_command("ast", args, |parsed| {
        let [script] = parsed.positionals.as_slice() else {
            return Err("`xsht ast` requires exactly one SCRIPT".to_string());
        };
        let at = parsed.value("--at").map(str::parse::<usize>).transpose()
            .map_err(|_| "`xsht ast --at` requires a decimal byte offset".to_string())?;
        let json = match parsed.value("--format") {
            None | Some("text") => false,
            Some("json") => true,
            Some(_) => return Err("`xsht ast --format` accepts text or json".to_string()),
        };
        Ok(Command::Ast { script: script.clone(), at, kind: parsed.value("--kind").map(str::to_string), name: parsed.value("--name").map(str::to_string), json })
    })
}

fn parse_module_graph(args: &[String]) -> Result<Command, String> {
    parse_command("module-graph", args, |parsed| {
        if !parsed.positionals.is_empty() {
            return Err("`xsht module-graph` takes its modules from `--entry MODULE`".to_string());
        }
        if !matches!(parsed.value("--format"), None | Some("json")) {
            return Err("`xsht module-graph --format` accepts json".to_string());
        }
        let roots = parsed.occurrences("--root");
        let [Some(root)] = roots.as_slice() else {
            return Err("`xsht module-graph` requires one `--root DIR`".to_string());
        };
        let entries: Vec<String> = parsed.values("--entry").into_iter().map(str::to_string).collect();
        if entries.is_empty() {
            return Err("`xsht module-graph` requires at least one `--entry MODULE`".to_string());
        }
        if let Some(repeated) = entries.iter().enumerate().find_map(|(index, entry)| entries[..index].contains(entry).then_some(entry)) {
            return Err(format!("`xsht module-graph --entry {repeated}` is given twice"));
        }
        Ok(Command::ModuleGraph { root: root.to_string(), entries })
    })
}

fn parse_surface(args: &[String]) -> Result<Command, String> {
    parse_command("surface", args, |parsed| {
        if parsed.occurrences("--format").len() > 1 {
            return Err("`xsht surface --format` may be given once".to_string());
        }
        match parsed.value("--format") {
            None | Some("jsonl") => {}
            Some(other) => {
                return Err(format!(
                    "`xsht surface --format` accepts only jsonl, not `{other}`"
                ));
            }
        }
        if parsed.occurrences("--root").len() > 1 {
            return Err("`xsht surface --root` may be given once".to_string());
        }
        let root = parsed.value("--root").map(str::to_string);
        if root.is_some() && !parsed.positionals.is_empty() {
            return Err("`xsht surface` takes either `--root DIR` or FILE paths, not both".to_string());
        }
        if root.is_none() && parsed.positionals.is_empty() {
            return Err("`xsht surface` requires FILE paths or `--root DIR`".to_string());
        }
        Ok(Command::Surface {
            root,
            files: parsed.positionals,
        })
    })
}

fn parse_desugar(args: &[String]) -> Result<Command, String> {
    parse_command("desugar", args, |parsed| {
        match parsed.positionals.as_slice() {
            [] => Err("`xsht desugar` requires SCRIPT".to_string()),
            [script] => Ok(Command::Desugar {
                script: script.clone(),
            }),
            _ => Err("`xsht desugar` accepts exactly one SCRIPT".to_string()),
        }
    })
}

fn parse_highlight(args: &[String]) -> Result<Command, String> {
    parse_command("highlight", args, |parsed| {
        match parsed.positionals.as_slice() {
            [] => Err("`xsht highlight` requires SCRIPT".to_string()),
            [script] => Ok(Command::Highlight {
                script: script.clone(),
            }),
            _ => Err("`xsht highlight` accepts exactly one SCRIPT".to_string()),
        }
    })
}

fn parse_guide(args: &[String]) -> Result<Command, String> {
    parse_command("guide", args, |parsed| {
        if !parsed.flag("--list") {
            return guide::guide(&parsed.positionals).map(Command::Text);
        }
        if !parsed.positionals.is_empty() {
            return Err("`xsht guide --list` takes no arguments".to_string());
        }
        Ok(Command::Text(guide::list()))
    })
}

/// `xsht grammar`: the productions of `xsh::frontend::syntax::grammar`.
fn parse_grammar(args: &[String]) -> Result<Command, String> {
    use xsh::frontend::syntax::grammar::{grammar, reference};
    parse_command("grammar", args, |parsed| {
        if !parsed.positionals.is_empty() {
            return Err("`xsht grammar` takes no arguments".to_string());
        }
        match parsed.value("--format").unwrap_or("ebnf") {
            "ebnf" => Ok(Command::Text(reference::ebnf(grammar()))),
            "json" => Ok(Command::Text(format!(
                "{}\n",
                reference::reference_json(grammar())
            ))),
            other => Err(format!(
                "`xsht grammar --format` must be ebnf or json, not '{other}'"
            )),
        }
    })
}

fn parse_api(args: &[String]) -> Result<Command, String> {
    parse_command("api", args, |parsed| {
        let mut queries = Vec::new();
        let mut summary = false;
        for positional in &parsed.positionals {
            if positional != "summary" {
                queries.push(positional.clone());
            } else if summary {
                return Err("`xsht api` accepts `summary` at most once".to_string());
            } else {
                summary = true;
            }
        }
        let format = match parsed.value("--format") {
            Some(value) => parse_api_format(value)?,
            None => ApiFormat::Text,
        };
        let details = parsed
            .value("--details")
            .map(parse_api_details)
            .transpose()?;
        let query_files: Vec<String> = parsed
            .values("--query-file")
            .into_iter()
            .map(str::to_string)
            .collect();
        if query_files.iter().any(String::is_empty) {
            return Err("`xsht api --query-file` requires PATH".to_string());
        }
        let read_stdin = parsed.flag("--stdin");

        if summary && (!queries.is_empty() || !query_files.is_empty() || read_stdin) {
            return Err(
                "`xsht api summary` cannot be combined with selectors or query inputs".to_string(),
            );
        }

        Ok(Command::Api {
            options: ApiOptions {
                summary,
                queries,
                query_files,
                read_stdin,
                format,
                strict: parsed.flag("--strict"),
                details,
            },
        })
    })
}

fn parse_ir_tags(args: &[String]) -> Result<Command, String> {
    parse_command("ir-tags", args, |parsed| {
        if !parsed.positionals.is_empty() {
            return Err("`xsht ir-tags` takes no arguments".to_string());
        }
        let tags = xsh::ir::full_instruction_tag_names();
        let output = if parsed.flag("--json") {
            let values = tags
                .iter()
                .map(|tag| deser_json::to_string(*tag).expect("host JSON scalar must be encodable"))
                .collect::<Vec<_>>()
                .join(",");
            format!("[{values}]\n")
        } else {
            format!("{}\n", tags.join("\n"))
        };
        Ok(Command::Text(output))
    })
}

fn parse_api_format(value: &str) -> Result<ApiFormat, String> {
    match value {
        "text" => Ok(ApiFormat::Text),
        "jsonl" => Ok(ApiFormat::Jsonl),
        _ => Err("`xsht api --format` must be text or jsonl".to_string()),
    }
}

fn parse_api_details(value: &str) -> Result<ApiDetails, String> {
    match value {
        "basic" => Ok(ApiDetails::Basic),
        "full" => Ok(ApiDetails::Full),
        _ => Err("`xsht api --details` must be basic or full".to_string()),
    }
}

fn parse_profile(args: &[String]) -> Result<Command, String> {
    let mut reordered = args.to_vec();
    let mut scan = args.iter();
    let mut comparing = false;
    while let Some(arg) = scan.next() {
        if arg == "--compare" { comparing = true; break; }
        if !arg.starts_with('-') { break; }
        if arg == "--json" || arg == "--folded" || arg == "--threshold" { scan.next(); }
    }
    if comparing {
        let mut options = Vec::new();
        let mut positional = Vec::new();
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if arg == "--threshold" || arg == "--json" {
                options.push(arg.clone());
                options.push(iter.next().ok_or_else(|| format!("`{arg}` requires a value"))?.clone());
            } else if arg.starts_with('-') { options.push(arg.clone()); } else { positional.push(arg.clone()); }
        }
        options.extend(positional);
        reordered = options;
    }
    parse_command("profile", &reordered, |parsed| {
        let json = parsed.value("--json").map(str::to_string);
        let mode = match (parsed.flag("--native"), parsed.flag("--hybrid")) {
            (true, true) => return Err("`--native` and `--hybrid` cannot be combined".into()),
            (true, false) => ProfileMode::Native,
            (false, true) => ProfileMode::Hybrid,
            (false, false) => ProfileMode::Interpreted,
        };
        if parsed.flag("--compare") {
            if parsed.flag("--quiet") { return Err("`--quiet` cannot be combined with `--compare`".into()); }
            if mode != ProfileMode::Interpreted { return Err("`xsht profile --compare` does not accept `--native` or `--hybrid`".into()); }
            if parsed.positionals.len() != 2 || parsed.value("--folded").is_some() { return Err("`xsht profile --compare` requires BASE.json NEW.json and does not accept --folded".into()); }
            let threshold = parsed.value("--threshold").unwrap_or("10").parse::<f64>().map_err(|_| "`--threshold` must be a nonnegative percentage".to_string())?;
            if !threshold.is_finite() || threshold < 0.0 { return Err("`--threshold` must be a nonnegative percentage".into()); }
            return Ok(Command::Profile { options: ProfileOptions { script: String::new(), args: Vec::new(), json, folded: None, quiet: false, compare: Some((parsed.positionals[0].clone(), parsed.positionals[1].clone(), threshold)), mode: ProfileMode::Interpreted } });
        }
        if parsed.value("--threshold").is_some() { return Err("`--threshold` requires `--compare`".into()); }
        let Some((script, args)) = parsed.positionals.split_first() else { return Err("`xsht profile` requires SCRIPT".to_string()); };
        let args = match args { [separator, rest @ ..] if separator == "--" => rest, all => all };
        Ok(Command::Profile { options: ProfileOptions { script: script.clone(), args: args.to_vec(), json, folded: parsed.value("--folded").map(str::to_string), quiet: parsed.flag("--quiet"), compare: None, mode } })
    })
}

fn parse_trace(args: &[String]) -> Result<Command, String> {
    parse_command("trace", args, |parsed| {
        let format = match parsed.value("--trace-format") {
            None | Some("text") => TraceFormat::Text,
            Some("jsonl") => TraceFormat::Jsonl,
            Some("flamegraph") => TraceFormat::Flamegraph,
            Some(_) => {
                return Err("`--trace-format` must be `text`, `jsonl`, or `flamegraph`".to_string());
            }
        };
        let top_syscalls = match parsed.value("--trace-top-syscalls") {
            None => 8,
            Some(value) => match value.parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => return Err("`--trace-top-syscalls` must be a positive integer".to_string()),
            },
        };
        let limit = match parsed.value("--trace-limit") {
            None => 1_000_000,
            Some(value) => match value.parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => return Err("`--trace-limit` must be a positive integer".to_string()),
            },
        };
        let Some((script, script_args)) = parsed.positionals.split_first() else {
            return Err("`xsht trace` requires SCRIPT".to_string());
        };
        let script_args = match script_args {
            [separator, rest @ ..] if separator == "--" => rest,
            all => all,
        };
        Ok(Command::Trace {
            options: TraceOptions {
                script: script.clone(),
                args: script_args.iter().map(Into::into).collect(),
                raw: parsed.flag("--raw"),
                format,
                file: parsed.value("--trace-file").map(str::to_string),
                syscalls: parsed.flag("--syscalls"),
                top_syscalls,
                limit,
            },
        })
    })
}

/// The `--only` name for repairs individually marked exact.
const EXACT_REPAIRS: &str = "exact";

fn parse_lint(args: &[String]) -> Result<Command, String> {
    parse_command("lint", args, |parsed| {
        let mut only: Option<Vec<DiagnosticCode>> = None;
        let mut exact = false;
        for selection in parsed.values("--only") {
            for name in selection.split(',') {
                if name == EXACT_REPAIRS {
                    exact = true;
                    only.get_or_insert_with(Vec::new);
                    continue;
                }
                let code = DiagnosticCode::from_name(name)
                    .filter(|code| code.lint_selectable())
                    .ok_or_else(|| {
                        let unknown = format!("unknown lint rule '{name}' for `xsht lint --only`");
                        match DiagnosticCode::nearest(name, lint_selectable_codes()) {
                            Some(nearby) => format!("{unknown}; did you mean '{nearby}'?"),
                            None => format!("{unknown}; '{EXACT_REPAIRS}' selects every repair with one meaning"),
                        }
                    })?;
                only.get_or_insert_with(Vec::new).push(code);
            }
        }
        let fix = parsed.flag("--fix");
        let runless = parsed.flag("--runless");
        let deny_notes = parsed.flag("--deny-notes");
        let format = parsed.value("--format");

        if parsed.flag("--list") {
            if fix || runless || deny_notes || only.is_some() || !parsed.positionals.is_empty() {
                return Err("`xsht lint --list` accepts only --format".to_string());
            }
            return Ok(Command::Text(lint_code_list(format.unwrap_or("text"))?));
        }
        if format.is_some() {
            return Err("`xsht lint --format` requires --list".to_string());
        }

        Ok(Command::Lint {
            files: parsed.positionals,
            fix,
            runless,
            only,
            exact,
            deny_notes,
        })
    })
}

/// Every code `xsht lint --only` accepts: lint codes first, then the fixable
/// codes of other stages, each in declaration order.
fn lint_selectable_codes() -> impl Iterator<Item = DiagnosticCode> {
    let lints = crate::xsht::lint::lint_rule_codes();
    let fixable = DiagnosticCode::ALL
        .iter()
        .copied()
        .filter(|code| code.family() != DiagnosticFamily::Lint && code.fixable());
    lints.chain(fixable)
}

/// `xsht lint --list`: one selectable code and its summary per line.
fn lint_code_list(format: &str) -> Result<String, String> {
    let lines = match format {
        "text" => {
            let width = lint_selectable_codes()
                .map(|code| code.name().len())
                .max()
                .unwrap_or(0);
            lint_selectable_codes()
                .map(|code| format!("{:width$}  {}\n", code.name(), code.summary()))
                .collect()
        }
        "jsonl" => lint_selectable_codes()
            .map(|code| {
                format!(
                    "{{\"code\":{},\"summary\":{}}}\n",
                    deser_json::to_string(code.name()).expect("host JSON scalar must be encodable"),
                    deser_json::to_string(code.summary()).expect("host JSON scalar must be encodable")
                )
            })
            .collect(),
        other => {
            return Err(format!(
                "unsupported `xsht lint --format` '{other}'; use text or jsonl"
            ));
        }
    };
    Ok(lines)
}

fn parse_fmt(args: &[String]) -> Result<Command, String> {
    parse_command("fmt", args, |parsed| {
        Ok(Command::Fmt {
            check: parsed.flag("--check"),
            files: parsed.positionals,
        })
    })
}

fn parse_grep(args: &[String]) -> Result<Command, String> {
    parse_command("grep", args, |parsed| {
        let mut positionals = parsed.positionals.into_iter();
        let pattern = positionals
            .next()
            .ok_or_else(|| "`xsht grep` requires PATTERN".to_string())?;
        Ok(Command::Grep {
            pattern,
            files: positionals.collect(),
        })
    })
}

fn parse_refactor(args: &[String]) -> Result<Command, String> {
    parse_command("refactor", args, |parsed| {
        let dry_run = parsed.flag("--dry-run");
        let mut positionals = parsed.positionals.into_iter();
        let pattern = positionals
            .next()
            .ok_or_else(|| "`xsht refactor` requires PATTERN".to_string())?;
        let replacement = positionals
            .next()
            .ok_or_else(|| "`xsht refactor` requires REPLACEMENT".to_string())?;
        Ok(Command::Refactor {
            pattern,
            replacement,
            files: positionals.collect(),
            dry_run,
        })
    })
}

fn finish_command(run: impl FnOnce() -> CliOutput) -> ExitCode {
    finish(run())
}

/// Run `xsht check` or `xsht lint` and close its stderr with the stage timing
/// report.
fn finish_timed(command: &str, run: impl FnOnce(&StageTimings) -> CliOutput) -> ExitCode {
    let timings = StageTimings::start();
    let mut output = run(&timings);
    if let Some(report) = timings.report(command) {
        output.stderr.extend_from_slice(report.as_bytes());
    }
    finish(output)
}

fn finish(output: CliOutput) -> ExitCode {
    use std::io::Write;

    let _ = std::io::stdout().lock().write_all(&output.stdout);
    let _ = std::io::stderr().lock().write_all(&output.stderr);
    if !output.trace_text.is_empty() {
        eprint!("{}", output.trace_text);
    }
    ExitCode::from(output.status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "native-tests"))]
    #[test]
    fn test_command_reports_the_disabled_native_runner() {
        let Command::Test { options } = parse_tool(vec!["test".to_string()]).expect("parse test command") else {
            panic!("test parser returned the wrong command");
        };
        let output = test_scripts(options);
        assert_eq!(output.status, 2);
        assert_eq!(output.stderr, b"xsht test requires a build with the native-tests feature\n");
        assert!(parse_tool(vec!["__test-fake-run".to_string()]).is_err());
    }

    #[test]
    fn reference_examples_parse_and_cover_the_command_schema() {
        let help = root_help();
        let mut last = 0;
        for command in commands::COMMANDS {
            let heading = format!("{} — {}", command.name, command.summary);
            let offset = help[last..].find(&heading).expect("command in reference") + last;
            last = offset + heading.len();
            for usage in command.usage_lines() {
                assert!(help[offset..].contains(&usage), "missing {usage}");
            }
            for option in command.options {
                assert!(help[offset..].contains(&option.syntax()), "missing {}", option.syntax());
            }
            assert!(!command.examples.is_empty(), "{} has no example", command.name);
            for example in command.examples {
                assert!(help.contains(example));
                let mut words = Vec::new();
                let mut word = String::new();
                let mut quoted = false;
                for c in example.chars() {
                    match c {
                        '\'' => quoted = !quoted,
                        ' ' if !quoted => {
                            if !word.is_empty() { words.push(std::mem::take(&mut word)); }
                        }
                        _ => word.push(c),
                    }
                }
                assert!(!quoted, "unclosed quote: {example}");
                if !word.is_empty() { words.push(word); }
                assert_eq!(words.remove(0), "xsht");
                assert!(parse_tool(words).is_ok(), "example does not parse: {example}");
            }
        }
    }

    #[test]
    fn version_and_startup_exit_without_a_command() {
        let Ok(Command::Text(version)) = parse_tool(vec!["--version".to_string()]) else {
            panic!("xsht --version did not print text");
        };
        assert!(version.starts_with("xsht "), "{version}");
        assert!(matches!(parse_tool(vec!["-V".to_string()]), Ok(Command::Text(text)) if text == version));
        assert!(matches!(parse_tool(vec!["--startup".to_string()]), Ok(Command::Text(text)) if text.is_empty()));
        let Ok(Command::Text(build_info)) = parse_tool(vec!["--build-info".to_string()]) else {
            panic!("xsht --build-info did not print text");
        };
        assert!(build_info.starts_with("xsht "), "{build_info}");
        assert!(build_info.ends_with('\n'));
        assert!(build_info.contains(" libc ") || build_info.contains(" crabc "));
    }

    #[test]
    fn every_declared_command_is_dispatched_to_its_own_parser() {
        for command in commands::COMMANDS {
            let parsed = parse_tool(vec![command.name.to_string(), "--help".to_string()])
                .unwrap_or_else(|error| panic!("`xsht {} --help`: {error}", command.name));
            let Command::Help(text) = parsed else {
                panic!("`xsht {} --help` did not print help", command.name);
            };
            assert_eq!(Some(text), generated_command_help(command.name));
        }
        for topic in commands::TOPICS {
            let parsed = parse_tool(vec!["help".to_string(), topic.name.to_string()])
                .unwrap_or_else(|error| panic!("`xsht help {}`: {error}", topic.name));
            let Command::Help(text) = parsed else {
                panic!("`xsht help {}` did not print help", topic.name);
            };
            assert_eq!(Some(text), topic_help(topic.name));
        }
        assert!(parse_tool(vec!["help".to_string(), "nope".to_string()]).is_err());
        assert!(parse_tool(vec!["config".to_string()]).is_err());
    }

    #[test]
    fn force_frames_test_switch_stays_hidden_from_the_command_surface() {
        let args = ["--force-frames", "--exact", "selected-test"]
            .map(str::to_string);
        let Command::Test { options } = parse_test(&args).expect("parse hidden test switch") else {
            panic!("test parser returned the wrong command");
        };
        assert!(options.force_frames);
        assert!(options.exact);
        assert_eq!(options.filters, ["selected-test"]);
        assert!(
            !generated_command_help("test")
                .expect("test command help")
                .contains("--force-frames")
        );
        assert!(parse_test(&["--force-frames", "--force-frames"].map(str::to_string)).is_err());
    }

    #[test]
    fn test_impact_options_preserve_paths_and_values() {
        let args = [
            "--record-impact", "impact.json", "--affected", "impact.json",
            "--affected-since", "base-revision", "--shadow", "--explain",
            "--impact-json", "result.json",
        ].map(str::to_string);
        let Command::Test { options } = parse_test(&args).expect("parse impact options") else {
            panic!("test parser returned the wrong command");
        };
        assert_eq!(options.record_impact, Some("impact.json".into()));
        assert_eq!(options.affected, Some("impact.json".into()));
        assert_eq!(options.affected_since.as_deref(), Some("base-revision"));
        assert!(options.shadow);
        assert!(options.explain);
        assert_eq!(options.impact_json, Some("result.json".into()));
        assert!(parse_test(&["--affected"].map(str::to_string)).is_err());
        assert!(parse_test(&["--affected", "a", "--affected", "b"].map(str::to_string)).is_err());
    }

    #[test]
    fn lint_only_exact_selects_no_repair_that_chooses_for_the_author() {
        let selected = |only: &str| {
            let args = ["--fix", "--only", only].map(str::to_string);
            let Ok(Command::Lint { only: Some(codes), exact, .. }) = parse_lint(&args) else {
                panic!("--only {only} is a valid selection");
            };
            (exact, codes.iter().map(|code| code.name()).collect::<Vec<_>>())
        };
        assert_eq!(selected("exact"), (true, vec![]));
        assert_eq!(selected("exact,lint.prefer-in"), (true, vec!["lint.prefer-in"]));
        assert_eq!(selected("check.ignored-result"), (false, vec!["check.ignored-result"]));
    }

    #[test]
    fn lint_list_preserves_the_rule_catalog_and_fixable_alias_order() {
        let lint_codes = crate::xsht::lint::lint_rule_codes().collect::<Vec<_>>();
        let aliases = DiagnosticCode::ALL
            .iter()
            .copied()
            .filter(|code| code.family() != DiagnosticFamily::Lint && code.fixable())
            .collect::<Vec<_>>();
        assert_eq!(lint_codes.len(), 150);
        assert_eq!(aliases.len(), 16);
        assert!(aliases.iter().all(|code| code.lint_selectable()));

        let expected = lint_codes
            .into_iter()
            .chain(aliases)
            .map(|code| code.name())
            .collect::<Vec<_>>();
        let rendered = lint_code_list("jsonl").expect("lint JSONL listing");
        let listed = rendered
            .lines()
            .map(|line| {
                line.strip_prefix("{\"code\":\"")
                    .and_then(|line| line.split_once("\",\"summary\":"))
                    .map(|(code, _)| code)
                    .expect("JSONL row starts with code")
            })
            .collect::<Vec<_>>();
        assert_eq!(listed, expected);
    }
}
