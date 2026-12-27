#[path = "test_command.rs"]
mod test_command;

use super::alias::{self, AliasMap};
use super::builtin;
use super::config::{load_config, load_config_path, load_profile};
use super::denv::{self, DenvCommand};
use super::history::History;
use super::input::InputReader;
use super::repl::{self, ReadResult, Ui};
use super::session::{
    InteractiveJob, InteractiveJobProcess, Session, set_env_bytes, stdio_is_tty,
};
use super::shell::{
    Chain, ChainOp, PipeOp, Pipeline, RedirectionKind as ShellRedirectionKind, ShellLine,
    ShellParser, ShellToken, ShellWord, ShellWordPart, SimpleCommand, expand_glob, has_glob_meta,
    lex_shell, shell_line_source,
};
use super::signal;
use rustix::termios::{self as rtermios, OptionalActions, Termios};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use xsh::diagnostic::DiagnosticRenderer;
use xsh::execution::evaluator::Evaluator;
use xsh::execution::value::RunError;
use xsh::frontend::check::Checker;
use xsh::frontend::load::{entry_source_from_text, parse_load_entry_source_arena_only};
use xsh::frontend::source::{SourceId, SourceMap, Span};
use xsh::frontend::syntax::arena::ArenaProgram;
use xsh::frontend::syntax::node::RunKind;
use xsh::process::{
    CancellationDecision, CancellationPolicy, ChildWaitOutcome, FileRedirectionMode,
    ManagedStdio, PipelineJob, ProcessGroup, ProcessGroupConfig,
    ProcessInvocation, ProcessRedirection, ProcessSegmentStatus, ProcessSegmentStatusKind,
    ProcessStatus, ProcessStatusKind, RedirectionStream, SpawnManagedOptions, WaitMode,
    initialize_interactive_process_group, poll_managed, run_capture_with_policy,
    open_redirection, run_pipeline_inherit_with_policy, spawn_managed_with_policy, wait_managed,
};

fn text_bytes(text: impl Into<String>) -> Vec<u8> {
    text.into().into_bytes()
}

fn new_root_process_group_id(pid: u32) -> libc::pid_t {
    // ProcessGroupConfig::NewRoot makes the child its process-group leader.
    pid as libc::pid_t
}

#[derive(Clone, Debug)]
pub struct CliOutput {
    pub status: u8,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub load_config: bool,
    /// An explicit config file, which replaces the default one.
    pub config_path: Option<std::path::PathBuf>,
    pub load_profile: bool,
    pub require_tty: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            load_config: true,
            config_path: None,
            load_profile: false,
            require_tty: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OneCommandOptions {
    pub load_config: bool,
    pub config_path: Option<std::path::PathBuf>,
    pub load_profile: bool,
}

impl Default for OneCommandOptions {
    fn default() -> Self {
        Self {
            load_config: true,
            config_path: None,
            load_profile: false,
        }
    }
}

pub(super) struct CommandOutput {
    status: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    process_status: Option<ProcessStatus>,
    history_source: Option<String>,
    policy_refused: bool,
}

impl CommandOutput {
    pub(super) fn output_len(&self) -> usize {
        self.status.unsigned_abs() as usize + self.stdout.len() + self.stderr.len()
    }
}

struct InteractiveNoCancellation;

impl CancellationPolicy for InteractiveNoCancellation {
    fn check_process_group(&mut self, _group: ProcessGroup) -> CancellationDecision {
        CancellationDecision::Continue
    }
}

#[derive(Clone, Debug)]
pub(super) struct ExpansionError {
    policy_refused: bool,
    status: i32,
    message: String,
}

impl ExpansionError {
    pub(super) fn message(&self) -> &str {
        &self.message
    }

    pub(super) fn usage(message: impl Into<String>) -> Self {
        Self {
            status: 2,
            message: message.into(),
            policy_refused: false,
        }
    }

    fn policy(message: impl Into<String>) -> Self {
        Self { status: 2, message: message.into(), policy_refused: true }
    }

    pub(super) fn status(status: i32, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            policy_refused: false,
        }
    }
}

pub fn run() -> i32 {
    run_with_options(RunOptions::default())
}

pub fn run_with_options(options: RunOptions) -> i32 {
    if options.require_tty && !stdio_is_tty() {
        eprintln!("xshi: interactive startup requires stdin and stdout to be terminals");
        return 2;
    }

    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let mut session = Session::new();
    if options.load_profile {
        load_profile(&mut session, &mut stderr);
    }
    if let Some(path) = &options.config_path {
        load_config_path(&mut session, path, true, &mut stderr);
    } else if options.load_config {
        load_config(&mut session, &mut stderr);
    }
    session.sync_prompt_identity();
    denv::startup(&mut session, &mut stderr);
    let _process_group_guard = if options.require_tty {
        match initialize_interactive_process_group() {
            Ok(guard) => guard,
            Err(err) => {
                eprintln!("xshi: failed to initialize job control: {err}");
                return 2;
            }
        }
    } else {
        None
    };
    let signal_fd = if options.require_tty {
        signal::init()
    } else {
        -1
    };
    let mut ui = Ui::new(signal_fd);
    let mut reader = InputReader::new(signal_fd);
    let mut line = String::new();

    loop {
        session.history.sync();
        let command = if options.require_tty {
            match repl::read_line(&mut session, &mut ui, &mut reader) {
                ReadResult::Line(command) => command,
                ReadResult::Empty => continue,
                ReadResult::Exit => {
                    session.history.compact();
                    return 0;
                }
            }
        } else {
            let stdin = io::stdin();
            let mut input = stdin.lock();
            let mut prompt_text = String::new();
            let pwd = session
                .env
                .get(b"PWD".as_slice())
                .map(|value| String::from_utf8_lossy(value).into_owned())
                .unwrap_or_default();
            session.prompt.render_into(
                &mut prompt_text,
                session.last_status,
                &pwd,
                session.denv_dirty(),
            );
            if write!(stdout, "{prompt_text}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                return 1;
            }

            line.clear();
            let read = match input.read_line(&mut line) {
                Ok(read) => read,
                Err(err) => {
                    let _ = writeln!(stderr, "xshi: failed to read line: {err}");
                    return 1;
                }
            };

            if read == 0 {
                let _ = writeln!(stdout);
                session.history.compact();
                return 0;
            }
            line.trim_end_matches(['\n', '\r']).to_string()
        };

        if command.trim().is_empty() {
            continue;
        }
        match handle_submitted_line(&mut session, &mut ui, &command, &mut stdout, &mut stderr) {
            LineOutcome::Continue => {}
            LineOutcome::Exit(code) => {
                super::term::write_osc133_d(code);
                return code;
            }
        }
    }
}

enum LineOutcome {
    Continue,
    Exit(i32),
}

fn is_exit_command(line: &str) -> bool {
    !is_xsh_source(line) && is_simple_word_line(line) && line.split_whitespace().next() == Some("exit")
}

fn is_simple_word_line(line: &str) -> bool {
    lex_shell(line)
        .map(|tokens| {
            tokens
                .iter()
                .all(|token| matches!(token, ShellToken::Word(_)))
        })
        .unwrap_or(false)
}

/// Builtins that read or change shell state or need the shell process, so the
/// reference shell only runs them as the whole input line.
fn is_whole_line_builtin(name: &str) -> bool {
    matches!(
        name,
        "alias"
            | "fdu"
            | "copy-scrollback"
            | "denv"
            | "exit"
            | "fg"
            | "pk"
            | "rmrf"
            | "xshi-dump"
            | "z"
            | "w"
            | "which"
            | "type"
    )
}

/// The text of one shell word, or `None` when it contains an expansion.
pub(super) fn static_word(source: &str) -> Option<String> {
    match lex_shell(source).ok()?.as_slice() {
        [ShellToken::Word(word)] => static_word_text(word),
        _ => None,
    }
}

fn static_word_text(word: &ShellWord) -> Option<String> {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            ShellWordPart::Text {
                text: part_text,
                expand,
                ..
            } if !expand || !part_text.contains('$') => text.push_str(part_text),
            _ => return None,
        }
    }
    Some(text)
}

const BACKGROUND_JOBS_REFUSED: &str = "background jobs (`&`) are not supported";
const PARAMETER_OPERATORS_REFUSED: &str =
    "`${...}` parameter operators are not supported; use `$NAME`";
const MAX_REFUSAL_DEPTH: usize = 16;
const PARENT_PROCESS_COMMANDS: &[&str] = &["cp", "mv", "rsync", "l", "ll", "c", "history"];
const PARENT_PROCESS_REFUSAL: &str =
    "requires the original shell process and cannot run in a forked context";

fn parent_process_command(name: &str) -> bool {
    PARENT_PROCESS_COMMANDS.contains(&name)
}

fn unquoted_word_text(word: &ShellWord) -> Option<&str> {
    match word.parts.as_slice() {
        [ShellWordPart::Text {
            text,
            expand: true,
            glob: true,
        }] => Some(text),
        _ => None,
    }
}

fn compound_kind(name: &str) -> Option<&'static str> {
    Some(match name {
        "if" => "if",
        "while" => "while",
        "until" => "until",
        "for" => "for",
        "case" => "case",
        "{" => "brace group",
        _ => return None,
    })
}

fn valid_function_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn is_function_definition(words: &[ShellWord]) -> bool {
    let Some(first) = words.first().and_then(unquoted_word_text) else {
        return false;
    };
    if let Some(name) = first.strip_suffix("()") {
        return valid_function_name(name);
    }
    valid_function_name(first) && words.get(1).and_then(unquoted_word_text) == Some("()")
}

fn matching_brace(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 1_usize;
    let mut index = 0_usize;
    while index < bytes.len() {
        match bytes[index] {
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
                index += 1;
            }
            b'$' if bytes.get(index + 1) == Some(&b'{') => {
                depth += 1;
                index += 2;
            }
            _ => index += 1,
        }
    }
    None
}

fn refused_parameter_operator(text: &str) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        let body_start = &rest[start + 2..];
        let Some(end) = matching_brace(body_start) else {
            return false;
        };
        let body = &body_start[..end];
        if body.starts_with('#') || body.starts_with(|ch: char| ch.is_ascii_digit()) {
            return true;
        }
        let name_end = body
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
            .unwrap_or(body.len());
        if let Some(operator) = body[name_end..].chars().next() {
            match operator {
                '-' | '=' | '?' | '+' | '%' | '#' => return true,
                ':'
                    if body[name_end..]
                        .chars()
                        .nth(1)
                        .is_some_and(|next| matches!(next, '-' | '=' | '?' | '+')) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        rest = &body_start[end + 1..];
    }
    false
}

fn expandable_word_text(word: &ShellWord) -> String {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            ShellWordPart::Text {
                text: part_text,
                expand: true,
                ..
            } => text.push_str(part_text),
            ShellWordPart::Text { .. }
            | ShellWordPart::CommandSubstitution { .. }
            | ShellWordPart::ArithmeticExpansion { .. } => text.push('X'),
        }
    }
    text
}

fn word_refusal(word: &ShellWord, depth: usize) -> Option<String> {
    if refused_parameter_operator(&expandable_word_text(word)) {
        return Some(PARAMETER_OPERATORS_REFUSED.to_string());
    }
    for part in &word.parts {
        match part {
            ShellWordPart::CommandSubstitution { source, .. } => {
                let (_, source) = strip_negation(source);
                if depth < MAX_REFUSAL_DEPTH
                    && let Some(rejection) = source_rejection(source, false, depth + 1)
                {
                    return Some(rejection);
                }
            }
            ShellWordPart::ArithmeticExpansion { source, .. }
                if refused_parameter_operator(source) =>
            {
                return Some(PARAMETER_OPERATORS_REFUSED.to_string());
            }
            _ => {}
        }
    }
    None
}

fn nested_command_refusal(words: &[ShellWord]) -> Option<String> {
    let mut arguments = words;
    loop {
        let static_arguments: Vec<String> =
            arguments.iter().map_while(static_word_text).collect();
        let mut index = 0_usize;
        while static_arguments
            .get(index)
            .is_some_and(|argument| matches!(argument.as_str(), "-p" | "--"))
        {
            index += 1;
        }
        let name = static_arguments.get(index)?;
        if matches!(name.as_str(), "-v" | "-V") {
            return None;
        }
        if builtin::is_refused_builtin(name) {
            return Some(format!("`{name}` is not supported"));
        }
        if is_whole_line_builtin(name) {
            return Some(format!(
                "{name} changes shell state or needs the ish process, so it must be the only command on its line"
            ));
        }
        if name != "command" {
            return None;
        }
        arguments = arguments.get(index + 1..)?;
    }
}

fn command_rejection(command: &SimpleCommand, whole_line: bool, depth: usize) -> Option<String> {
    let leading = command
        .words
        .iter()
        .take_while(|word| parse_env_assignment(&word.text()).is_some())
        .count();
    if let Some(kind) = command
        .words
        .get(leading)
        .and_then(unquoted_word_text)
        .and_then(compound_kind)
    {
        return Some(format!("{kind} commands are not supported"));
    }
    if is_function_definition(&command.words) {
        return Some("function definitions are not supported".to_string());
    }
    if let Some(name) = command.words.get(leading).and_then(static_word_text) {
        if builtin::is_refused_builtin(&name) {
            return Some(format!("`{name}` is not supported"));
        }
        if name == "set" {
            let static_arguments: Vec<String> = command.words[leading + 1..]
                .iter()
                .map_while(static_word_text)
                .collect();
            if let Some(argument) = static_arguments.first()
                && !valid_env_name(argument)
            {
                return Some("set: expected a variable name".to_string());
            }
        }
        let command_is_whole_line = whole_line && command.redirections.is_empty() && leading == 0;
        if !command_is_whole_line && is_whole_line_builtin(&name) {
            return Some(format!(
                "{name} changes shell state or needs the ish process, so it must be the only command on its line"
            ));
        }
        if name == "command"
            && let Some(rejection) = nested_command_refusal(&command.words[leading + 1..])
        {
            return Some(rejection);
        }
    }
    for word in &command.words {
        if let Some(rejection) = word_refusal(word, depth) {
            return Some(rejection);
        }
    }
    for redirection in &command.redirections {
        if let Some(rejection) = word_refusal(&redirection.target, depth) {
            return Some(rejection);
        }
    }
    None
}

fn token_compound_rejection(tokens: &[ShellToken]) -> Option<String> {
    let mut at_command_start = true;
    for token in tokens {
        match token {
            ShellToken::Word(word) => {
                if at_command_start
                    && let Some(kind) = unquoted_word_text(word).and_then(compound_kind)
                {
                    return Some(format!("{kind} commands are not supported"));
                }
                at_command_start = false;
            }
            ShellToken::Pipe
            | ShellToken::PipeErr
            | ShellToken::And
            | ShellToken::Or
            | ShellToken::Semi => at_command_start = true,
            ShellToken::Background | ShellToken::Redir(_) => {}
        }
    }
    None
}

fn source_rejection(source: &str, top_level: bool, depth: usize) -> Option<String> {
    let tokens = lex_shell(source).ok()?;
    if tokens
        .iter()
        .any(|token| matches!(token, ShellToken::Background))
    {
        return Some(BACKGROUND_JOBS_REFUSED.to_string());
    }
    if let Some(rejection) = token_compound_rejection(&tokens) {
        return Some(rejection);
    }
    let parsed = ShellParser::new(source).parse_line().ok()?;
    let whole_line = top_level
        && parsed.chains.len() == 1
        && parsed.chains[0].op == ChainOp::Start
        && parsed.chains[0].pipeline.commands.len() == 1;
    for chain in &parsed.chains {
        for command in &chain.pipeline.commands {
            if let Some(rejection) = command_rejection(command, whole_line, depth) {
                return Some(rejection);
            }
        }
    }
    None
}

fn plan_rejection(line: &str) -> Option<String> {
    source_rejection(line, true, 0)
}

/// Runs one submitted line: interactive rewrites, the session-level commands
/// that need terminal state, then the normal execution path, and records the
/// line in history.
fn handle_submitted_line(
    session: &mut Session,
    ui: &mut Ui,
    line: &str,
    stdout: &mut io::Stdout,
    stderr: &mut io::Stderr,
) -> LineOutcome {
    // Only another `exit` keeps the warning armed; the reference shell clears
    // it before looking at the line, so typing `exit` twice never forces.
    let is_exit = is_exit_command(line);
    ui.exit_warned &= is_exit;

    let xsh_source = is_xsh_source(line);
    let home = session
        .env
        .get(b"HOME".as_slice())
        .map(|value| String::from_utf8_lossy(value).into_owned())
        .unwrap_or_default();
    let line = if xsh_source {
        line.to_string()
    } else {
        maybe_rewrite_cd(line, &session.aliases, &home, session.env.get(b"PATH".as_slice()).map_or(&[][..], Vec::as_slice))
    };

    // Aliases are expanded before recording so `g status` is stored as the
    // `git status` that actually ran, and relative cd targets are made
    // absolute so `z` can use them.
    let history_line = if xsh_source {
        line.clone()
    } else {
        resolve_cd_for_history(&session.aliases.expand_line(&line))
    };
    let history_cwd = session.cwd.clone();

    ui.session_log.push_str(&line);
    ui.session_log.push('\n');

    if !xsh_source && !matches!(history_line.trim(), "l" | "ll") {
        session
            .history
            .add_in_dir(&history_line, Some(&history_cwd));
    }

    let plan_line = expand_line_aliases(session, &line);
    if let Some(rejection) = plan_rejection(&plan_line) {
        let _ = stderr.write_all(format!("xshi: {rejection}\n").as_bytes());
        let _ = stderr.flush();
        session.last_status = 2;
        session.dollar_status = 2;
        session.last_process_status = Some(ProcessStatus::exited(2));
        return LineOutcome::Continue;
    }

    let first_word = line.split_whitespace().next().unwrap_or("");
    if !xsh_source {
        match first_word {
            "exit" => {
                if let Some(code) = handle_exit_command(session, ui, &line, stderr) {
                    return LineOutcome::Exit(code);
                }
                return LineOutcome::Continue;
            }
            "alias" if is_simple_word_line(&line) => {
                let words = alias::lex_words(line.trim_start().strip_prefix("alias").unwrap_or(""));
                let mut out = Vec::new();
                let mut err = Vec::new();
                let status = run_alias(session, &words, &mut out, &mut err);
                let _ = stdout.write_all(&out);
                let _ = stdout.flush();
                let _ = stderr.write_all(&err);
                let _ = stderr.flush();
                session.last_status = status;
                session.dollar_status = status;
                session.last_process_status = Some(ProcessStatus::exited(status));
                return LineOutcome::Continue;
            }
            "copy-scrollback" => {
                let encoded = base64_encode(ui.session_log.as_bytes());
                let _ = stdout.write_all(format!("\x1b]52;c;{encoded}\x07").as_bytes());
                let _ = stdout.flush();
                session.last_status = 0;
                session.dollar_status = 0;
                session.last_process_status = Some(ProcessStatus::exited(0));
                return LineOutcome::Continue;
            }
            "xshi-dump" => {
                let (status, out, err) = repl::write_layout_dump(session, ui);
                let _ = stdout.write_all(out.as_bytes());
                let _ = stdout.flush();
                let _ = stderr.write_all(err.as_bytes());
                let _ = stderr.flush();
                session.last_status = status;
                session.dollar_status = status;
                session.last_process_status = Some(ProcessStatus::exited(status));
                return LineOutcome::Continue;
            }
            _ => {}
        }
    }

    // Commands the shell answers itself never leave the terminal mid-line;
    // everything else may have written arbitrary output. The alias-expanded
    // line decides, as it does in the reference shell.
    let intercepted = !xsh_source && is_intercepted_line(&plan_line);

    let dollar_before = session.dollar_status;
    session.live = true;
    let output = execute_line(session, &line);
    // A command stopped by Ctrl-Z never finished, so it leaves `$?` alone.
    let stopped = output.status == 148 && session.job.is_some();
    if stopped {
        session.dollar_status = dollar_before;
    } else {
        session.dollar_status = output.status;
    }
    let _ = stdout.write_all(&output.stdout);
    let _ = stdout.flush();
    let _ = stderr.write_all(&output.stderr);
    let _ = stderr.flush();
    session.last_status = output.status;
    session.last_process_status = match output.process_status {
        Some(status) => Some(status),
        None => Some(ProcessStatus::exited(output.status)),
    };
    session.prompt.invalidate_git();

    if xsh_source {
        let recorded = output.history_source.as_deref().unwrap_or(&history_line);
        session
            .history
            .add_in_dir(recorded, Some(&history_cwd));
    }
    if !intercepted {
        ui.prompt_needs_line_start = true;
    }
    LineOutcome::Continue
}

/// Whether the line's first command is answered by the shell without running
/// a program, in which case it cannot leave the terminal mid-line.
fn is_intercepted_line(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    match first {
        "alias" | "history" | "denv" | "fg" | "z" | "w" | "which" | "type" | "cd" | "rmrf" | "fdu" | "pk" => {
            is_simple_word_line(line)
        }
        _ => false,
    }
}

/// `cd [DIR]`, `cd -`: reports failures as `xshi: cd: ...` with status 1.
fn builtin_cd(session: &mut Session, args: &[String], stderr: &mut Vec<u8>) -> i32 {
    if args.len() > 1 {
        writeln!(stderr, "xshi: cd: too many arguments").ok();
        return 1;
    }
    if args.first().map(String::as_str) == Some("-") {
        let previous = session
            .var(b"OLDPWD")
            .filter(|value| !value.is_empty())
            .map(|value| PathBuf::from(OsString::from_vec(value.to_vec())));
        return match previous {
            Some(previous) => {
                writeln!(stderr, "{}", previous.display()).ok();
                change_directory_path(session, &previous, stderr)
            }
            None => {
                writeln!(stderr, "xshi: cd: no previous directory").ok();
                1
            }
        };
    }
    let target = match args.first() {
        Some(target) => target.clone(),
        None => session
            .var(b"HOME")
            .map(|home| String::from_utf8_lossy(home).into_owned())
            .unwrap_or_default(),
    };
    let resolved = resolve_tilde(session, &target);
    change_directory_path(session, Path::new(&resolved), stderr)
}

/// `~` and `~/rest` resolve against `$HOME`; other words pass through.
fn resolve_tilde(session: &Session, target: &str) -> String {
    let home = || {
        session
            .var(b"HOME")
            .map(|home| String::from_utf8_lossy(home).into_owned())
            .unwrap_or_default()
    };
    if target == "~" || target.is_empty() {
        home()
    } else if let Some(rest) = target.strip_prefix("~/") {
        format!("{}/{rest}", home())
    } else {
        target.to_string()
    }
}

fn change_directory_path(session: &mut Session, target: &Path, stderr: &mut Vec<u8>) -> i32 {
    match session.set_cwd(target.to_path_buf()) {
        Ok(()) => {
            denv::after_cwd_change(session, stderr);
            0
        }
        Err(err) => {
            writeln!(stderr, "xshi: cd: {}: {err}", target.display()).ok();
            1
        }
    }
}

/// `set`: with no arguments lists the exported environment; `set NAME value...`
/// sets and exports `NAME` (extra words join with spaces). Any other first
/// word, including an option form, is refused as a variable name.
fn set_builtin(session: &mut Session, args: &[String], stdout: &mut Vec<u8>, stderr: &mut Vec<u8>) -> i32 {
    let Some(first) = args.first() else {
        for (name, value) in &session.env {
            writeln!(
                stdout,
                "{}={}",
                String::from_utf8_lossy(name),
                String::from_utf8_lossy(value)
            )
            .ok();
        }
        return 0;
    };
    if !valid_env_name(first) {
        writeln!(stderr, "xshi: set: expected a variable name").ok();
        return 2;
    }
    let value = args[1..].join(" ");
    session.export_var(first.as_bytes(), value.as_bytes());
    0
}

/// `alias`: defines, shows, or lists aliases from raw shell words.
fn run_alias(
    session: &mut Session,
    words: &[String],
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> i32 {
    if words.len() >= 2 {
        session.aliases.set(words[0].clone(), words[1..].to_vec());
        0
    } else if let [name] = words {
        if let Some(expansion) = session.aliases.get(name) {
            writeln!(stdout, "alias {name} {}", expansion.join(" ")).ok();
            0
        } else {
            writeln!(stderr, "xshi: alias: not found: {name}").ok();
            1
        }
    } else {
        let mut entries: Vec<_> = session.aliases.iter().collect();
        entries.sort_by(|left, right| left.0.cmp(right.0));
        for (name, expansion) in entries {
            writeln!(stdout, "alias {name} {}", expansion.join(" ")).ok();
        }
        0
    }
}

/// `exit`: returns `Some(code)` when the shell should exit. With a live job
/// the first attempt warns and the second force-quits.
fn handle_exit_command(
    session: &mut Session,
    ui: &mut Ui,
    line: &str,
    stderr: &mut io::Stderr,
) -> Option<i32> {
    let refuse = |session: &mut Session, stderr: &mut io::Stderr, message: String, status: i32| {
        let _ = writeln!(stderr, "xshi: exit: {message}");
        session.last_status = status;
        session.dollar_status = status;
        session.last_process_status = Some(ProcessStatus::exited(status));
        None
    };
    let words = lex_shell(line).unwrap_or_default();
    let mut operands = Vec::new();
    for token in words.iter().skip(1) {
        if let ShellToken::Word(word) = token {
            match expand_word(session, word) {
                Ok(fields) => operands.extend(fields),
                Err(error) => {
                    return refuse(session, stderr, format!("expansion error: {}", error.message), 1);
                }
            }
        }
    }
    let code = match operands.as_slice() {
        [] => 0,
        [status] => match status.parse::<i32>() {
            Ok(code) => code,
            Err(_) => return refuse(session, stderr, format!("{status}: numeric argument required"), 2),
        },
        _ => return refuse(session, stderr, "too many arguments".to_owned(), 2),
    };
    if session.job.is_some() {
        if ui.exit_warned {
            terminate_job(session);
            session.history.compact();
            return Some(code);
        }
        let _ = writeln!(
            stderr,
            "xshi: there is a suspended job. Exit again to force quit."
        );
        ui.exit_warned = true;
        session.last_status = 1;
        session.dollar_status = 1;
        session.last_process_status = Some(ProcessStatus::exited(1));
        return None;
    }
    session.history.compact();
    Some(code)
}

/// Sends SIGTERM to the managed job's process group and forgets it. A pipeline
/// job's drop then kills and reaps every stage that outlives the signal.
pub(super) fn terminate_job(session: &mut Session) {
    if let Some(job) = session.job.take() {
        let group = job.process_group();
        group.signal(libc::SIGTERM);
        // A stopped process acts on SIGTERM only once it is continued.
        group.signal(libc::SIGCONT);
    }
}

/// Changes directory (with `~` resolution) and runs the shared post-cd hooks.
/// Returns 0 on success, 1 on failure.
pub(super) fn change_directory(session: &mut Session, target: &str) -> i32 {
    let resolved = resolve_tilde(session, target);
    let mut stderr = Vec::new();
    let status = change_directory_path(session, Path::new(&resolved), &mut stderr);
    let _ = io::stderr().write_all(&stderr);
    status
}

/// Rewrites shorthand cd forms: `..` stays, `...` becomes `cd ../..`, and so
/// on; a single word naming a directory (and not an alias, builtin, or
/// executable) becomes `cd <word>`.
fn maybe_rewrite_cd(line: &str, aliases: &AliasMap, home: &str, path_env: &[u8]) -> String {
    let trimmed = line.trim();
    let Ok(tokens) = lex_shell(trimmed) else {
        return line.to_string();
    };
    let mut words = Vec::new();
    for token in &tokens {
        match token {
            ShellToken::Word(word) => words.push(word),
            _ => return line.to_string(),
        }
    }
    let Some(first) = words.first() else {
        return line.to_string();
    };
    let first_text = first.text();
    let first_quoted = first
        .parts
        .iter()
        .any(|part| matches!(part, ShellWordPart::Text { expand: false, .. }));

    // Plain cd commands pass through.
    if !first_quoted && first_text == "cd" {
        return line.to_string();
    }

    // Dot-dot shorthand: ".." is already valid, "..." is "../..", and so on.
    if words.len() == 1
        && !first_quoted
        && first_text.len() >= 2
        && first_text.bytes().all(|byte| byte == b'.')
    {
        let levels = first_text.len() - 1;
        let path = (0..levels).map(|_| "..").collect::<Vec<_>>().join("/");
        return format!("cd {path}");
    }

    // Implicit cd: a single word that is a directory and not a builtin,
    // alias, or executable.
    if words.len() != 1 || builtin::is_builtin(&first_text) || builtin::is_refused_builtin(&first_text) || aliases.get(&first_text).is_some() {
        return line.to_string();
    }
    let expanded = if let Some(rest) = first_text.strip_prefix('~') {
        format!("{home}{rest}")
    } else {
        first_text
    };
    let path = Path::new(&expanded);
    if path.is_dir() && !is_executable_file(path)
        && (expanded.contains('/') || super::path::scan_path(&expanded, path_env).is_none()) {
        return format!("cd {trimmed}");
    }
    line.to_string()
}

/// Resolves relative `cd`/`z` paths to absolute ones for history so `z` can
/// match them: `cd src` becomes `cd /abs/src`, while `cd ~/d` stays as is.
fn resolve_cd_for_history(line: &str) -> String {
    let Ok(tokens) = lex_shell(line.trim()) else { return line.to_string(); };
    let mut tokens = tokens.iter();
    let Some(ShellToken::Word(command)) = tokens.next() else { return line.to_string(); };
    let Some(name) = static_word_text(command) else { return line.to_string(); };
    if !matches!(name.as_str(), "cd" | "z") { return line.to_string(); }
    let Some(ShellToken::Word(argument)) = tokens.next() else { return line.to_string(); };
    let Some(target) = static_word_text(argument) else { return line.to_string(); };
    if target.is_empty() || target.starts_with(['/', '~']) || target == "-" || target.contains(['*', '?', '[']) {
        return line.to_string();
    }
    let Ok(cwd) = std::env::current_dir() else { return line.to_string(); };
    let resolved = cwd.join(target);
    let resolved = resolved.canonicalize().unwrap_or(resolved);
    let Some(path) = resolved.to_str() else { return line.to_string(); };
    let suffix = &line.trim()[argument.source_end..];
    format!("{name} {}{suffix}", shell_quote(path))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map_or(0, |byte| u32::from(*byte));
        let b2 = chunk.get(2).map_or(0, |byte| u32::from(*byte));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(super) fn execute_line(session: &mut Session, source: &str) -> CommandOutput {
    super::foreground::begin_line();
    if is_xsh_source(source) {
        return run_xsh_source(session, "<interactive>", source);
    }

    // Aliases expand textually on the first word of the whole line, as the
    // reference shell does before dispatch.
    let expanded = expand_line_aliases(session, source);
    let source = expanded.as_ref();
    let whole = source;
    let (mut negated, mut source) = strip_negation(source);
    if let Some(rejection) = plan_rejection(source) {
        return negate(
            CommandOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: {rejection}\n")),
                process_status: Some(ProcessStatus::exited(2)),
                history_source: Some(source.to_string()),
                policy_refused: false,
            },
            negated,
            source,
        );
    }

    let mut parsed = ShellParser::new(source).parse_line();
    // In a list, `!` belongs to the first pipeline alone.
    if negated && parsed.as_ref().is_ok_and(|line| line.chains.len() > 1) {
        (negated, source) = (false, whole);
        parsed = ShellParser::new(source).parse_line();
    }
    match parsed {
        Ok(line) => {
            let output = execute_shell_line(session, line, source);
            negate(output, negated, source)
        }
        Err(message) => CommandOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xshi: {message}\n")),
            process_status: Some(ProcessStatus::exited(2)),
            history_source: Some(source.to_string()),
            policy_refused: false,
        },
    }
}

fn expand_line_aliases<'a>(session: &Session, line: &'a str) -> std::borrow::Cow<'a, str> {
    session.aliases.expand_command_line(line)
}

/// Strips a leading `!` pipeline negation.
pub(super) fn strip_negation(source: &str) -> (bool, &str) {
    let trimmed = source.trim_start();
    let Some(rest) = trimmed.strip_prefix('!') else {
        return (false, source);
    };
    match rest.as_bytes().first() {
        None => (true, ""),
        Some(byte) if byte.is_ascii_whitespace() => (true, rest.trim_start()),
        _ => (false, source),
    }
}

/// Applies `!` to a command's status: success and failure invert, and a line
/// a native command's cancellation ended keeps status 130.
fn negate(mut output: CommandOutput, negated: bool, source: &str) -> CommandOutput {
    if !negated || super::foreground::line_cancelled() {
        return output;
    }
    output.status = if output.status == 0 { 1 } else { 0 };
    output.process_status = Some(ProcessStatus::exited(output.status));
    output.history_source.get_or_insert_with(|| source.to_string());
    output
}

fn run_xsh_source(session: &Session, source_name: &str, text: &str) -> CommandOutput {
    // Prepare through the loader so each submitted input carries the embedded
    // standard-library implementations it can reach. The preparation boundary
    // is this call: preparation happens before the input executes and never
    // during it.
    let entry_source = entry_source_from_text(source_name, text.to_string());
    let source_id = entry_source.source_id;
    let (sources, parsed) =
        parse_load_entry_source_arena_only(source_name, entry_source, Vec::new());

    if !parsed.diagnostics.is_empty() {
        return CommandOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(DiagnosticRenderer::new().render(&parsed.diagnostics, &sources)),
            process_status: Some(ProcessStatus::exited(2)),
            history_source: Some(text.to_string()),
            policy_refused: false,
        };
    }

    let checked = Checker::check_arena_interactive(&parsed.arena, text);
    if !checked.diagnostics.is_empty() {
        return CommandOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(DiagnosticRenderer::new().render(&checked.diagnostics, &sources)),
            process_status: Some(ProcessStatus::exited(2)),
            history_source: Some(text.to_string()),
            policy_refused: false,
        };
    }

    let output = Evaluator::new_interactive_session_with_sources(
        Vec::new(),
        sources,
        session.cwd.clone(),
        session.env.clone(),
        session.last_process_status.clone(),
    )
    .eval(&parsed.arena, source_id);
    let mut stderr = output.stderr;
    if !output.diagnostics.is_empty() {
        stderr.extend_from_slice(
            DiagnosticRenderer::new()
                .render(&output.diagnostics, &output.sources)
                .as_bytes(),
        );
    }
    CommandOutput {
        status: output.status as i32,
        stdout: output.stdout,
        stderr,
        process_status: output.last_status,
        history_source: Some(text.to_string()),
        policy_refused: false,
    }
}

fn run_interactive_program(
    session: &Session,
    source_name: &str,
    text: &str,
    arena: ArenaProgram,
) -> CommandOutput {
    let mut sources = SourceMap::new();
    let source_id = sources.add_file(source_name, text.to_string());
    let checked = Checker::check_arena_interactive(&arena, text);
    if !checked.diagnostics.is_empty() {
        return CommandOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(DiagnosticRenderer::new().render(&checked.diagnostics, &sources)),
            process_status: Some(ProcessStatus::exited(2)),
            history_source: Some(text.to_string()),
            policy_refused: false,
        };
    }

    let output = Evaluator::new_interactive_session_with_sources(
        Vec::new(),
        sources,
        session.cwd.clone(),
        session.env.clone(),
        session.last_process_status.clone(),
    )
    .eval(&arena, source_id);
    let mut stderr = output.stderr;
    if !output.diagnostics.is_empty() {
        stderr.extend_from_slice(
            DiagnosticRenderer::new()
                .render(&output.diagnostics, &output.sources)
                .as_bytes(),
        );
    }
    CommandOutput {
        status: output.status as i32,
        stdout: output.stdout,
        stderr,
        process_status: output.last_status,
        history_source: Some(text.to_string()),
        policy_refused: false,
    }
}

pub fn run_one_command(source: &str, with_config: bool) -> i32 {
    run_one_command_with_options(
        source,
        OneCommandOptions {
            load_config: with_config,
            config_path: None,
            load_profile: false,
        },
    )
}

pub fn run_one_command_with_options(source: &str, options: OneCommandOptions) -> i32 {
    let mut stderr = io::stderr();
    let mut session = Session::new();
    if options.load_profile {
        load_profile(&mut session, &mut stderr);
    }
    if let Some(path) = &options.config_path {
        load_config_path(&mut session, path, true, &mut stderr);
    } else if options.load_config {
        load_config(&mut session, &mut stderr);
    }
    denv::startup(&mut session, &mut stderr);
    if is_exit_command(source) {
        let mut ui = Ui::new(-1);
        return match handle_exit_command(&mut session, &mut ui, source, &mut stderr) {
            Some(code) => code,
            None => session.last_status,
        };
    }
    session.live = true;
    let output = execute_line(&mut session, source);
    let _ = io::stdout().write_all(&output.stdout);
    let _ = io::stderr().write_all(&output.stderr);
    output.status.clamp(0, 255)
}

pub fn check_source(source_name: &str, text: &str) -> CliOutput {
    let session = Session::new();
    let output = run_xsh_source(&session, source_name, text);
    CliOutput {
        status: output.status.clamp(0, 255) as u8,
        stdout: output.stdout,
        stderr: output.stderr,
    }
}

fn execute_shell_line(session: &mut Session, line: ShellLine, source: &str) -> CommandOutput {
    if line.background {
        return refusal_output(BACKGROUND_JOBS_REFUSED);
    }

    let last_status = session.last_status;
    let last_process_status = session.last_process_status.clone();
    run_chains(session, line.chains, last_status, last_process_status, source)
}

fn run_chains(
    session: &mut Session,
    chains: Vec<Chain>,
    mut last_status: i32,
    mut last_process_status: Option<ProcessStatus>,
    source: &str,
) -> CommandOutput {
    let mut chains = chains;
    let negated = strip_chain_negation(&mut chains);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut policy_refused = false;

    for chain in chains {
        let should_run = match chain.op {
            ChainOp::Start | ChainOp::Sequence => true,
            ChainOp::And => last_status == 0,
            ChainOp::Or => last_status != 0,
        };
        if !should_run {
            continue;
        }
        let job_before = session.job.as_ref().map(|job| job.process_group().id());
        let output = execute_pipeline(session, chain.pipeline, source);
        policy_refused |= output.policy_refused;
        stdout.extend(output.stdout);
        stderr.extend(output.stderr);
        if session.live {
            // A program writes to the terminal itself, so what stood before it
            // in the list has to be there first.
            let _ = io::stdout().write_all(&stdout);
            let _ = io::stdout().flush();
            let _ = io::stderr().write_all(&stderr);
            stdout.clear();
            stderr.clear();
        }
        last_status = output.status;
        last_process_status = output.process_status;
        session.last_status = last_status;
        session.dollar_status = last_status;
        if last_process_status.is_some() {
            session.last_process_status = last_process_status.clone();
        }
        if new_stopped_job(session, job_before) || super::foreground::line_cancelled() {
            break;
        }
    }

    let output = CommandOutput {
        status: last_status,
        stdout,
        stderr,
        process_status: last_process_status,
        history_source: None,
        policy_refused,
    };
    negate(output, negated, source)
}

/// Removes a leading `!` chain the parser kept separate from the command it
/// negates.
fn strip_chain_negation(chains: &mut Vec<Chain>) -> bool {
    let [first] = chains.as_slice() else {
        return false;
    };
    if first.op != ChainOp::Start || first.pipeline.commands.len() != 1 {
        return false;
    }
    let command = &first.pipeline.commands[0];
    if command.words.first().map(ShellWord::text).as_deref() != Some("!") {
        return false;
    }
    let remainder = command.words[1..].to_vec();
    if remainder.is_empty() {
        chains.remove(0);
    } else {
        let first = chains.first_mut().expect("the leading chain exists");
        first.pipeline.commands[0].words = remainder;
    }
    true
}

fn new_stopped_job(session: &Session, job_before: Option<libc::pid_t>) -> bool {
    session
        .job
        .as_ref()
        .is_some_and(|job| Some(job.process_group().id()) != job_before)
}

/// The refusal for a command that must run in the shell process itself, met
/// in a pipeline stage or command substitution before its redirections.
fn parent_process_refusal(name: &str) -> CommandOutput {
    CommandOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: text_bytes(format!("{name} {PARENT_PROCESS_REFUSAL}\n")),
        process_status: Some(ProcessStatus::exited(2)),
        history_source: None,
        policy_refused: false,
    }
}

fn refusal_output(message: &str) -> CommandOutput {
    CommandOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: text_bytes(format!("xshi: {message}\n")),
        process_status: Some(ProcessStatus::exited(2)),
        history_source: None,
        policy_refused: true,
    }
}

fn execute_pipeline(session: &mut Session, mut pipeline: Pipeline, source: &str) -> CommandOutput {
    let negated = strip_pipeline_negation(&mut pipeline);
    let output = execute_pipeline_commands(session, pipeline, source);
    if negated {
        negate(output, true, source)
    } else {
        output
    }
}

/// Removes a leading `!` command word, the pipeline-negation spelling the
/// reference shell accepts. It may arrive as its own parsed chain when a
/// variable expansion follows it.
fn strip_pipeline_negation(pipeline: &mut Pipeline) -> bool {
    let Some(first) = pipeline.commands.first_mut() else {
        return false;
    };
    let leading = first
        .words
        .iter()
        .take_while(|word| parse_env_assignment(&word.text()).is_some())
        .count();
    let Some(word) = first.words.get(leading) else {
        return false;
    };
    if word.text() != "!" {
        return false;
    }
    first.words.remove(leading);
    pipeline.commands.retain(|command| !command.words.is_empty());
    true
}

fn execute_pipeline_commands(
    session: &mut Session,
    pipeline: Pipeline,
    source: &str,
) -> CommandOutput {
    for command in &pipeline.commands {
        if let Some(index) = stage_command_index(session, command)
            && let Some(word) = command.words.get(index)
            && static_word_text(word).is_none()
            && let Ok(name) = expand_word_to_string(session, word)
            && (builtin::is_refused_builtin(&name) || is_whole_line_builtin(&name))
        {
            let head = command.words.iter().find(|word| parse_env_assignment(&word.text()).is_none()).unwrap_or(word);
            let prefix = &source[..head.source_end];
            let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
            let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
            let reason = if builtin::is_refused_builtin(&name) || name == "exit" {
                format!("{name}: builtin is not available")
            } else {
                format!("{name} changes shell state or needs the ish process, so it requires a statically named whole-line command")
            };
            return refusal_output(&format!("{line}:{column}: {reason}"));
        }
    }
    if pipeline.commands.len() == 1 {
        return execute_simple_command(session, pipeline.commands.into_iter().next().unwrap());
    }

    if pipeline
        .commands
        .iter()
        .any(|command| is_builtin_stage(session, command))
    {
        return execute_mixed_pipeline(session, pipeline, source);
    }

    for command in &pipeline.commands {
        if let Err(message) = validate_assignment_prefix(command) {
            return CommandOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: {message}\n")),
                process_status: Some(ProcessStatus::exited(2)),
                history_source: None,
                policy_refused: false,
            };
        }
    }

    run_external_pipeline(session, &pipeline.commands, &pipeline.pipes, source)
}

/// Runs a pipeline of programs. `|&` also sends the left program's standard
/// error into the pipe. A foreground pipeline is one job: its stages share a
/// process group, and a stop suspends and resumes every stage together.
fn run_external_pipeline(
    session: &mut Session,
    commands: &[SimpleCommand],
    pipes: &[PipeOp],
    source: &str,
) -> CommandOutput {
    let mut invocations = Vec::with_capacity(commands.len());
    for (index, command) in commands.iter().enumerate() {
        let mut invocation = match external_invocation(session, command) {
            Ok(invocation) => invocation,
            Err(error) => return expansion_error_output(error),
        };
        if pipes.get(index) == Some(&PipeOp::StdoutStderr) {
            invocation.redirections.insert(
                0,
                ProcessRedirection::ChildDup {
                    stream: RedirectionStream::Stderr,
                    fd: 1,
                },
            );
        }
        invocations.push(invocation);
    }

    if session.capturing {
        return run_captured_pipeline(session, invocations);
    }
    run_foreground_pipeline(session, invocations, source)
}

fn run_captured_pipeline(
    session: &Session,
    mut invocations: Vec<ProcessInvocation>,
) -> CommandOutput {
    // Inside a command substitution the last program writes to a pipe the
    // shell reads, through /dev/fd so the process layer needs no new option.
    let capture = match StdoutCapture::new() {
        Ok(sink) => {
            if let Some(last) = invocations.last_mut() {
                // The sink is the program's standard output before any
                // redirection of its own: `2>&1` reaches it, `> file` wins.
                last.redirections.insert(
                    0,
                    ProcessRedirection::File {
                        stream: RedirectionStream::Stdout,
                        mode: FileRedirectionMode::Write,
                        path: PathBuf::from(&sink.path),
                    },
                );
            }
            sink
        }
        Err(error) => {
            return CommandOutput {
                status: 1,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: pipe: {error}\n")),
                process_status: Some(ProcessStatus::exited(1)),
                history_source: None,
                policy_refused: false,
            };
        }
    };

    let mut policy = super::foreground::LaunchPolicy::install();
    let end = run_pipeline_inherit_with_policy(&invocations, &mut policy);
    let stdout = capture.finish();
    match end {
        Ok(end) => {
            let status = end.status.unwrap_or_else(|| ProcessStatus::exited(0));
            let stderr = pipeline_exec_diagnostics(session, &status.segments);
            status_from_process_output(CommandOutput {
                status: 0,
                stdout,
                stderr,
                process_status: Some(status),
                history_source: None,
                policy_refused: false,
            })
        }
        Err(error) if error.kind == "canceled" => interrupted_output(),
        Err(error) => CommandOutput {
            status: 1,
            stdout,
            stderr: text_bytes(format!("xshi: {}\n", error.message)),
            process_status: Some(ProcessStatus::exited(1)),
            history_source: None,
            policy_refused: false,
        },
    }
}

fn run_foreground_pipeline(
    session: &mut Session,
    invocations: Vec<ProcessInvocation>,
    source: &str,
) -> CommandOutput {
    let target = invocations
        .last()
        .map_or(&[][..], |invocation| invocation.target.as_slice());
    let started = {
        let mut policy = super::foreground::LaunchPolicy::install();
        ProcessGroup::spawn_pipeline_job_with_policy(&invocations, &mut policy)
    };
    let mut job = match started {
        Ok(job) => job,
        Err(mut error) => return pipeline_start_error(session, &mut error),
    };
    let _ = io::stderr().write_all(&pipeline_exec_diagnostics(session, job.refusals()));
    let group = job.process_group();
    let foreground = signal::ForegroundJob::take(group);
    let outcomes = match job.wait() {
        Ok(outcomes) => outcomes,
        Err(error) => {
            drop(foreground);
            return CommandOutput {
                status: 1,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: {}\n", error.message)),
                process_status: Some(process_error_status(target, error)),
                history_source: None,
                policy_refused: false,
            };
        }
    };
    if !pipeline_stopped(&outcomes) {
        let status = job.status();
        drop(foreground);
        return status_from_process_output(CommandOutput {
            status: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            process_status: Some(status),
            history_source: None,
            policy_refused: false,
        });
    }

    if session.job.is_some() {
        let _ = io::stderr().write_all(
            b"xshi: a job is already suspended; resume it with fg before suspending another\n",
        );
        let status = loop {
            job.resume();
            match job.wait() {
                Ok(outcomes) if !pipeline_stopped(&outcomes) => {
                    break job.status();
                }
                Ok(_) => {}
                Err(error) => break process_error_status(target, error),
            }
        };
        drop(foreground);
        return status_from_process_output(CommandOutput {
            status: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            process_status: Some(status),
            history_source: None,
            policy_refused: false,
        });
    }

    let attrs = terminal_attrs();
    drop(foreground);
    let pgid = group.id();
    // A pipeline runs on the shell's own terminal, so the terminal driver's
    // `^Z` echo stays in front of the notice, as it does in the reference
    // shell; unlike a single command, there is no converged session to hide it.
    let stderr = text_bytes(format!("xshi: stopped: {source} (pgid={pgid})\n"));
    session.job = Some(InteractiveJob {
        process: InteractiveJobProcess::Pipeline(job),
        command: source.to_string(),
        terminal_attrs: attrs,
    });
    CommandOutput {
        status: 148,
        stdout: Vec::new(),
        stderr,
        process_status: Some(ProcessStatus::exited(148)),
        history_source: None,
        policy_refused: false,
    }
}

fn pipeline_stopped(outcomes: &[ChildWaitOutcome]) -> bool {
    outcomes
        .iter()
        .any(|outcome| matches!(outcome, ChildWaitOutcome::Stopped { .. }))
}

fn pipeline_start_error(session: &Session, error: &mut RunError) -> CommandOutput {
    let Some(status) = error.status.take() else {
        if error.kind == "canceled" {
            return interrupted_output();
        }
        return CommandOutput {
            status: 1,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xshi: {}\n", error.message)),
            process_status: Some(ProcessStatus::exited(1)),
            history_source: None,
            policy_refused: false,
        };
    };
    status_from_process_output(CommandOutput {
        status: 0,
        stdout: Vec::new(),
        stderr: pipeline_exec_diagnostics(session, &status.segments),
        process_status: Some(*status),
        history_source: None,
        policy_refused: false,
    })
}

fn pipeline_exec_diagnostics<'a>(
    session: &Session,
    segments: impl IntoIterator<Item = &'a ProcessSegmentStatus>,
) -> Vec<u8> {
    let mut stderr = Vec::new();
    for segment in segments {
        if segment.kind == ProcessSegmentStatusKind::Exec {
            let kind = segment.error_kind.clone().unwrap_or_default();
            let mut error = RunError::new(kind, segment.error_message.clone().unwrap_or_default());
            if let Some(message) = exec_failure_message(session, &segment.target, &mut error) {
                stderr.extend_from_slice(message.as_bytes());
            }
        }
    }
    stderr
}

/// A pipe that collects a pipeline's standard output for a command substitution.
struct StdoutCapture {
    path: String,
    _write: rustix::fd::OwnedFd,
    reader: std::thread::JoinHandle<Vec<u8>>,
}

impl StdoutCapture {
    fn new() -> io::Result<Self> {
        use std::os::fd::AsRawFd;
        let (read, write) = cloexec_pipe()?;
        let path = format!("/dev/fd/{}", write.as_raw_fd());
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = io::Read::read_to_end(&mut fs::File::from(read), &mut bytes);
            bytes
        });
        Ok(Self {
            path,
            _write: write,
            reader,
        })
    }

    /// Closes the write end (ending the reader) and returns what was captured.
    fn finish(self) -> Vec<u8> {
        let Self { _write, reader, .. } = self;
        drop(_write);
        reader.join().unwrap_or_default()
    }
}

/// The leading assignment count and kind of a session builtin named by the
/// command's expanded program word.
fn session_builtin_for(
    session: &Session,
    command: &SimpleCommand,
) -> Option<(usize, SessionBuiltin)> {
    let index = stage_command_index(session, command)?;
    let name = expand_word_to_string(session, command.words.get(index)?).ok()?;
    session_builtin_name(&name).map(|kind| (index, kind))
}

fn is_builtin_stage(session: &Session, command: &SimpleCommand) -> bool {
    let Some(index) = stage_command_index(session, command) else {
        return false;
    };
    let Some(word) = command.words.get(index) else {
        return false;
    };
    let Ok(name) = expand_word_to_string(session, word) else {
        return false;
    };
    session_builtin_name(&name).is_some() || internal_command_name(&name).is_some()
}

/// The index of the program a stage runs, skipping assignment prefixes and
/// `command` dispatch wrappers.
fn stage_command_index(session: &Session, command: &SimpleCommand) -> Option<usize> {
    let mut index = command.words.iter().take_while(|word| parse_env_assignment(&word.text()).is_some()).count();
    loop {
        let word = command.words.get(index)?;
        if expand_word_to_string(session, word).ok()? != "command" { return Some(index); }
        let wrapper = index;
        index += 1;
        let mut describes = false;
        while let Some(word) = command.words.get(index) {
            match expand_word_to_string(session, word).ok()?.as_str() {
                "-v" | "-V" => { describes = true; index += 1; }
                "-p" => index += 1,
                "--" => { index += 1; break; }
                _ => break,
            }
        }
        if describes || index == command.words.len() { return Some(wrapper); }
    }
}

fn parent_process_stage(session: &Session, command: &SimpleCommand) -> Option<String> {
    let index = stage_command_index(session, command)?;
    let name = expand_word_to_string(session, command.words.get(index)?).ok()?;
    parent_process_command(&name).then_some(name)
}

/// Runs one builtin as a pipeline stage. Builtins that change shell state run
/// in a detached copy, as in a subshell; display builtins read the live session.
fn run_builtin_stage(session: &mut Session, command: &SimpleCommand) -> CommandOutput {
    if let Some(name) = parent_process_stage(session, command) {
        return parent_process_refusal(&name);
    }
    let leading = stage_command_index(session, command).unwrap_or(command.words.len());
    let words = &command.words[leading..];
    let name = words
        .first()
        .and_then(|word| expand_word_to_string(session, word).ok())
        .unwrap_or_default();
    let args = match expand_command_words(session, &words[1..]) {
        Ok(args) => args,
        Err(error) => return expansion_error_output(error),
    };
    let run = if let Some(kind) = internal_command_name(&name) {
        run_internal(session, kind, &args)
    } else {
        let kind = session_builtin_name(&name).expect("stage was classified as a builtin");
        let mutating = matches!(
            kind,
            SessionBuiltin::Cd
                | SessionBuiltin::Unset
                | SessionBuiltin::History
                | SessionBuiltin::Z
                | SessionBuiltin::Denv
                | SessionBuiltin::Fg
        ) || (matches!(
            kind,
            SessionBuiltin::Alias | SessionBuiltin::Export | SessionBuiltin::Set
        ) && !args.is_empty());
        let output = if mutating {
            let mut detached = session.fork_for_substitution();
            detached.capturing = kind == SessionBuiltin::History;
            execute_session_builtin(&mut detached, kind, &args)
        } else {
            execute_session_builtin(session, kind, &args)
        };
        BuiltinRun {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
        }
    };
    apply_builtin_redirections(session, &command.redirections, run)
}

/// A pipe neither end of which leaks into spawned programs: a stray inherited
/// write end would keep a reader from ever seeing end of file.
fn cloexec_pipe() -> io::Result<(rustix::fd::OwnedFd, rustix::fd::OwnedFd)> {
    let (read, write) = rustix::pipe::pipe()?;
    rustix::io::fcntl_setfd(&read, rustix::io::FdFlags::CLOEXEC)?;
    rustix::io::fcntl_setfd(&write, rustix::io::FdFlags::CLOEXEC)?;
    Ok((read, write))
}

/// Bytes handed to a program's standard input through `/dev/fd/N`.
struct StdinFeed {
    path: String,
    _read: rustix::fd::OwnedFd,
    writer: Option<std::thread::JoinHandle<()>>,
}

impl StdinFeed {
    fn new(bytes: Vec<u8>) -> io::Result<Self> {
        use std::os::fd::AsRawFd;
        let (read, write) = cloexec_pipe()?;
        let path = format!("/dev/fd/{}", read.as_raw_fd());
        let writer = std::thread::spawn(move || {
            let mut file = fs::File::from(write);
            let _ = file.write_all(&bytes);
        });
        Ok(Self {
            path,
            _read: read,
            writer: Some(writer),
        })
    }
}

impl Drop for StdinFeed {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn literal_word(text: &str) -> ShellWord {
    ShellWord {
        source_end: 0,
        parts: vec![ShellWordPart::Text {
            text: text.to_string(),
            expand: false,
            glob: false,
        }],
    }
}

fn with_redirection(
    mut command: SimpleCommand,
    kind: ShellRedirectionKind,
    path: &str,
) -> SimpleCommand {
    command.redirections.insert(
        0,
        super::shell::Redirection {
            kind,
            target: literal_word(path),
        },
    );
    command
}

/// A pipeline containing builtins. Stages up to the last builtin run in order,
/// each seeing the previous stage's output as its input; the programs after it
/// run as an ordinary pipeline fed by that builtin's output.
fn execute_mixed_pipeline(
    session: &mut Session,
    pipeline: Pipeline,
    source: &str,
) -> CommandOutput {
    let Pipeline { commands, pipes } = pipeline;
    let last_builtin = commands
        .iter()
        .rposition(|command| is_builtin_stage(session, command))
        .expect("caller found a builtin stage");
    let mut stderr = Vec::new();
    let mut statuses = Vec::new();
    let mut carry: Option<Vec<u8>> = None;

    for (index, command) in commands.iter().enumerate().take(last_builtin + 1) {
        let job_before = session.job.as_ref().map(|job| job.process_group().id());
        let merge_stderr = pipes
            .get(index)
            .is_some_and(|pipe| *pipe == PipeOp::StdoutStderr);
        if is_builtin_stage(session, command) {
            let output = run_builtin_stage(session, command);
            statuses.push(output.status);
            let mut stdout = output.stdout;
            if merge_stderr {
                stdout.extend_from_slice(&output.stderr);
            } else {
                stderr.extend_from_slice(&output.stderr);
            }
            carry = Some(stdout);
        } else {
            let mut stage = command.clone();
            let feed = if index == 0 {
                None
            } else {
                match StdinFeed::new(carry.take().unwrap_or_default()) {
                    Ok(feed) => {
                        stage = with_redirection(stage, ShellRedirectionKind::Stdin, &feed.path);
                        Some(feed)
                    }
                    Err(error) => {
                        return CommandOutput {
                            status: 1,
                            stdout: Vec::new(),
                            stderr: text_bytes(format!("xshi: pipe: {error}\n")),
                            process_status: Some(ProcessStatus::exited(1)),
                            history_source: None,
                            policy_refused: false,
                        };
                    }
                }
            };
            // Nothing after this stage reads its output.
            stage = with_redirection(stage, ShellRedirectionKind::StdoutWrite, "/dev/null");
            let output = execute_simple_command(session, stage);
            drop(feed);
            statuses.push(output.status);
            stderr.extend_from_slice(&output.stderr);
            carry = None;
            if new_stopped_job(session, job_before) {
                return CommandOutput {
                    status: 148,
                    stdout: Vec::new(),
                    stderr,
                    process_status: Some(ProcessStatus::exited(148)),
                    history_source: None,
                    policy_refused: false,
                };
            }
        }
    }

    let final_stdout = if last_builtin + 1 == commands.len() {
        carry.take().unwrap_or_default()
    } else {
        let mut suffix: Vec<SimpleCommand> = commands[last_builtin + 1..].to_vec();
        let feed = match StdinFeed::new(carry.take().unwrap_or_default()) {
            Ok(feed) => feed,
            Err(error) => {
                return CommandOutput {
                    status: 1,
                    stdout: Vec::new(),
                    stderr: text_bytes(format!("xshi: pipe: {error}\n")),
                    process_status: Some(ProcessStatus::exited(1)),
                    history_source: None,
                    policy_refused: false,
                };
            }
        };
        let first = suffix.remove(0);
        suffix.insert(
            0,
            with_redirection(first, ShellRedirectionKind::Stdin, &feed.path),
        );
        let output = execute_pipeline(
            session,
            Pipeline {
                commands: suffix,
                pipes: pipes[last_builtin + 1..].to_vec(),
            },
            source,
        );
        drop(feed);
        statuses.push(output.status);
        stderr.extend_from_slice(&output.stderr);
        output.stdout
    };

    // Like a pipeline of programs, the last stage decides.
    let status = statuses.last().copied().unwrap_or(0);
    CommandOutput {
        status,
        stdout: final_stdout,
        stderr,
        process_status: Some(ProcessStatus::exited(status)),
        history_source: None,
        policy_refused: false,
    }
}

/// Implements the `command` builtin after wrapper stripping: `-v`/`-V`
/// describe a command, and anything else was already dispatched.
fn run_command_builtin(
    session: &Session,
    args: &[String],
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> i32 {
    let mut index = 0;
    let mut verbose = None;
    while let Some(option) = args.get(index) {
        match option.as_str() {
            "-v" => { verbose = Some(false); index += 1; }
            "-V" => { verbose = Some(true); index += 1; }
            "-p" => index += 1,
            "--" => { index += 1; break; }
            _ => break,
        }
    }
    let Some(verbose) = verbose else { return 0; };
    let mut status = 0;
    for name in &args[index..] {
        if command_description(session, name, verbose, stdout, stderr) != 0 {
            status = 1;
        }
    }
    status
}

fn execute_simple_command(session: &mut Session, command: SimpleCommand) -> CommandOutput {
    if command.words.is_empty() {
        return CommandOutput {
            status: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            process_status: Some(ProcessStatus::exited(0)),
            history_source: None,
            policy_refused: false,
        };
    }

    if let Err(message) = validate_assignment_prefix(&command) {
        return CommandOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xshi: {message}\n")),
            process_status: Some(ProcessStatus::exited(2)),
            history_source: None,
            policy_refused: false,
        };
    }

    if let Some((leading, kind)) = session_builtin_for(session, &command) {
        if session.capturing
            && let Some(name) = parent_process_stage(session, &command)
        {
            return parent_process_refusal(&name);
        }
        let args = if matches!(kind, SessionBuiltin::Alias) {
            command.words[leading + 1..]
                .iter()
                .map(ShellWord::text)
                .collect::<Vec<_>>()
        } else {
            match expand_command_words(session, &command.words[leading + 1..]) {
                Ok(args) => args,
                Err(error) => return expansion_error_output(error),
            }
        };
        let plan = if command.redirections.is_empty() {
            None
        } else {
            match open_builtin_redirections(session, &command.redirections) {
                Ok(plan) => Some(plan),
                Err(output) => return output,
            }
        };
        if let Some(native) = NativeFileCommand::of(kind) {
            let name = expand_word_to_string(session, &command.words[leading]).unwrap_or_default();
            return run_native_file_command(session, &command, native, &name, &args, plan);
        }
        let output = execute_session_builtin(session, kind, &args);
        let run = BuiltinRun {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
        };
        return match plan {
            Some(plan) => plan.apply(run),
            None => run.into_output(),
        };
    }

    if command
        .words
        .iter()
        .all(|word| parse_env_assignment(&word.text()).is_some())
    {
        for word in command.words {
            let text = word.text();
            if let Some((name, _value)) = parse_env_assignment(&text) {
                let expanded = match expand_word_to_string(session, &word) {
                    Ok(expanded) => expanded,
                    Err(error) => return expansion_error_output(error),
                };
                let Some((_, value)) = parse_env_assignment(&expanded) else {
                    return expansion_error_output(ExpansionError::usage(format!(
                        "invalid environment assignment '{expanded}'"
                    )));
                };
                session.assign_var(name.as_bytes(), value.as_bytes());
            }
        }
        return CommandOutput {
            status: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            process_status: Some(ProcessStatus::exited(0)),
            history_source: None,
            policy_refused: false,
        };
    }

    if is_builtin_stage(session, &command) {
        let output = run_builtin_stage(session, &command);
        return output;
    }

    let source = shell_line_source(std::slice::from_ref(&command));
    let invocation = match external_invocation(session, &command) {
        Ok(invocation) => invocation,
        Err(error) => return expansion_error_output(error),
    };
    run_external_foreground(session, source, invocation)
}

fn execute_session_builtin(
    session: &mut Session,
    kind: SessionBuiltin,
    args: &[String],
) -> CommandOutput {
    if kind == SessionBuiltin::Fg {
        return execute_fg_builtin(session, args);
    }

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let status = match kind {
        SessionBuiltin::Fg => unreachable!("fg returned above"),
        SessionBuiltin::Noop => 0,
        SessionBuiltin::Cd => builtin_cd(session, args, &mut stderr),
        SessionBuiltin::Export => {
            if args.is_empty() {
                for (name, value) in &session.env {
                    writeln!(
                        stdout,
                        "export {}=\"{}\"",
                        String::from_utf8_lossy(name),
                        String::from_utf8_lossy(value)
                    )
                    .ok();
                }
                0
            } else {
                let status = 0;
                for arg in args {
                    if let Some((name, value)) = arg.split_once('=') {
                        if valid_env_name(name) {
                            session.export_var(name.as_bytes(), value.as_bytes());
                        }
                    } else if valid_env_name(arg) {
                        session.export_existing(arg.as_bytes());
                    }
                }
                status
            }
        }
        SessionBuiltin::Set => set_builtin(session, args, &mut stdout, &mut stderr),
        SessionBuiltin::Unset => {
            for name in args {
                session.unset_var(name.as_bytes());
            }
            0
        }
        SessionBuiltin::Command => run_command_builtin(session, args, &mut stdout, &mut stderr),
        SessionBuiltin::File(_) | SessionBuiltin::RemoveTree | SessionBuiltin::Sync => {
            unreachable!("native file commands are dispatched before session builtins")
        }
        SessionBuiltin::Alias => run_alias(session, args, &mut stdout, &mut stderr),
        SessionBuiltin::Which => {
            let path_env = session
                .env
                .get(b"PATH".as_slice())
                .map_or(&[][..], Vec::as_slice)
                .to_vec();
            builtin::locate_command(args, &session.aliases, &path_env, &mut stdout, &mut stderr)
        }
        SessionBuiltin::History => {
            if session.capturing {
                stderr.extend_from_slice(
                    b"history requires the original shell process and cannot run in a forked context\n",
                );
                1
            } else {
                match args.first().map(String::as_str) {
                    None => {
                        let mut indices = Vec::new();
                        session.history.command_indices_into(&mut indices);
                        for index in indices {
                            writeln!(stdout, "{}", session.history.display(index)).ok();
                        }
                        0
                    }
                    Some("-h" | "--help") => {
                        stdout.extend_from_slice(
                            b"Usage: history [reset]\nShow saved history, or clear it with `reset`.",
                        );
                        0
                    }
                    Some("reset") => match session.history.reset() {
                        Ok(()) => 0,
                        Err(error) => {
                            writeln!(stderr, "xshi: history reset: {error}").ok();
                            1
                        }
                    },
                    Some(other) => {
                        writeln!(stderr, "xshi: history: unknown subcommand: {other}").ok();
                        1
                    }
                }
            }
        }
        SessionBuiltin::Clear => {
            stdout.extend_from_slice(b"\x1b[H\x1b[2J");
            0
        }
        SessionBuiltin::Fdu => builtin::run_fdu(args, &mut stdout, &mut stderr),
        SessionBuiltin::List => builtin::list_directory(args, false, &mut stdout, &mut stderr),
        SessionBuiltin::ListHidden => builtin::list_directory(args, true, &mut stdout, &mut stderr),
        SessionBuiltin::Z => {
            let home = session
                .var(b"HOME")
                .map(|home| String::from_utf8_lossy(home).into_owned())
                .unwrap_or_default();
            let mut announced = Vec::new();
            match super::z::jump(args, &session.history, &home, &mut stderr, &mut announced) {
                Ok(target) => {
                    stderr.extend_from_slice(&announced);
                    match session.set_cwd(target.clone()) {
                        Ok(()) => {
                            denv::after_cwd_change(session, &mut stderr);
                            0
                        }
                        Err(err) => {
                            writeln!(stderr, "xshi: z: {}: {err}", target.display()).ok();
                            1
                        }
                    }
                }
                Err(status) => status,
            }
        }
        SessionBuiltin::Denv => match args.first().map(String::as_str) {
            Some("allow") => denv::run_command(session, &DenvCommand::Allow, &mut stderr),
            Some("deny") => denv::run_command(session, &DenvCommand::Deny, &mut stderr),
            Some("reload") => denv::run_command(session, &DenvCommand::Reload, &mut stderr),
            _ => {
                stderr.extend_from_slice(b"denv: usage: denv <allow|deny|reload>\n");
                1
            }
        },
    };
    CommandOutput {
        status,
        stdout,
        stderr,
        process_status: Some(ProcessStatus::exited(status)),
        history_source: None,
        policy_refused: false,
    }
}

fn execute_fg_builtin(session: &mut Session, _args: &[String]) -> CommandOutput {
    let Some(mut job) = session.job.take() else {
        return CommandOutput {
            status: 1,
            stdout: Vec::new(),
            stderr: text_bytes("xshi: fg: no suspended job\n"),
            process_status: Some(ProcessStatus::exited(1)),
            history_source: None,
            policy_refused: false,
        };
    };
    match completed_job_status(&mut job) {
        Ok(Some(status)) => return status_command_output(status, Vec::new()),
        Ok(None) => {}
        Err(error) => {
            session.job = Some(job);
            return CommandOutput {
                status: 1,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: fg: cannot inspect job: {}\n", error.message)),
                process_status: Some(ProcessStatus::exited(1)),
                history_source: None,
                policy_refused: false,
            };
        }
    }

    let _ = writeln!(io::stderr(), "xshi: resuming: {}", job.command);
    let group = job.process_group();
    let foreground = signal::ForegroundJob::take(group);
    if let Some(attrs) = job.terminal_attrs.as_ref() {
        restore_terminal_attrs(attrs);
    }
    resume_job(&mut job);
    match wait_job_foreground(&mut job) {
        Ok(JobForegroundOutcome::Finished(status)) => {
            drop(foreground);
            status_command_output(status, Vec::new())
        }
        Ok(JobForegroundOutcome::Stopped) => {
            // Stopped again: the job stays suspended in the slot, silently.
            job.terminal_attrs = terminal_attrs();
            drop(foreground);
            let stderr = erase_stopped_key_echo(job.terminal_attrs.as_ref());
            session.job = Some(job);
            CommandOutput {
                status: 148,
                stdout: Vec::new(),
                stderr,
                process_status: Some(ProcessStatus::exited(148)),
                history_source: None,
                policy_refused: false,
            }
        }
        Ok(JobForegroundOutcome::Running) => {
            drop(foreground);
            session.job = Some(job);
            CommandOutput {
                status: 1,
                stdout: Vec::new(),
                stderr: text_bytes("xshi: fg: wait ended before job completed\n"),
                process_status: Some(ProcessStatus::exited(1)),
                history_source: None,
                policy_refused: false,
            }
        }
        Err(error) => {
            drop(foreground);
            CommandOutput {
                status: 1,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xshi: fg: {}\n", error.message)),
                process_status: Some(ProcessStatus::exited(1)),
                history_source: None,
                policy_refused: false,
            }
        }
    }
}

enum JobForegroundOutcome {
    Finished(ProcessStatus),
    Stopped,
    Running,
}

fn resume_job(job: &mut InteractiveJob) {
    let group = job.process_group();
    match &mut job.process {
        InteractiveJobProcess::Single(_) => group.signal(libc::SIGCONT),
        InteractiveJobProcess::Pipeline(pipeline) => pipeline.resume(),
    }
}

/// The status of a suspended job that has already ended, without waiting.
fn completed_job_status(job: &mut InteractiveJob) -> Result<Option<ProcessStatus>, RunError> {
    match &mut job.process {
        InteractiveJobProcess::Single(child) => Ok(match poll_managed(child)? {
            ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => Some(status),
            ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning => None,
        }),
        InteractiveJobProcess::Pipeline(pipeline) => {
            Ok(pipeline.poll_terminated()?.then(|| pipeline.status()))
        }
    }
}

fn wait_job_foreground(job: &mut InteractiveJob) -> Result<JobForegroundOutcome, RunError> {
    match &mut job.process {
        InteractiveJobProcess::Single(child) => {
            let mut policy = InteractiveNoCancellation;
            let (outcome, _) = wait_managed(child, WaitMode::InteractiveForeground, &mut policy)?;
            Ok(match outcome {
                ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => {
                    JobForegroundOutcome::Finished(status)
                }
                ChildWaitOutcome::Stopped { .. } => JobForegroundOutcome::Stopped,
                ChildWaitOutcome::StillRunning => JobForegroundOutcome::Running,
            })
        }
        InteractiveJobProcess::Pipeline(pipeline) => {
            let outcomes = pipeline.wait()?;
            Ok(if pipeline_stopped(&outcomes) {
                JobForegroundOutcome::Stopped
            } else {
                JobForegroundOutcome::Finished(pipeline.status())
            })
        }
    }
}

fn status_command_output(status: ProcessStatus, stderr: Vec<u8>) -> CommandOutput {
    let code = shell_status(&status);
    CommandOutput {
        status: code,
        stdout: Vec::new(),
        stderr,
        process_status: Some(status),
        history_source: None,
        policy_refused: false,
    }
}

fn restore_terminal_attrs(attrs: &Termios) {
    let _ = rtermios::tcsetattr(rustix::stdio::stdin(), OptionalActions::Now, attrs);
}

/// A stopped child leaves the terminal's control-key echo (`^Z`) on the row
/// before the notice. The reference shell intercepts the suspend key before
/// its line discipline can echo it; erase the two columns here instead.
fn erase_stopped_key_echo(attrs: Option<&Termios>) -> Vec<u8> {
    match attrs {
        Some(attrs) if attrs.local_modes.contains(rtermios::LocalModes::ECHOCTL) => {
            b"\x08\x08  \x08\x08".to_vec()
        }
        _ => Vec::new(),
    }
}

fn stopped_notice(attrs: Option<&Termios>, name: &str, pgid: libc::pid_t) -> Vec<u8> {
    let mut stderr = erase_stopped_key_echo(attrs);
    stderr.extend_from_slice(format!("xshi: stopped: {name} (pgid={pgid})\n").as_bytes());
    stderr
}

fn status_from_process_output(mut output: CommandOutput) -> CommandOutput {
    if let Some(status) = &output.process_status {
        output.status = shell_status(status);
    }
    output
}

/// The outcome of a command that Ctrl+C ended before it ran.
fn interrupted_output() -> CommandOutput {
    let status = 128 + libc::SIGINT;
    CommandOutput {
        status,
        stdout: Vec::new(),
        stderr: Vec::new(),
        process_status: Some(ProcessStatus::exited(status)),
        history_source: None,
        policy_refused: false,
    }
}

fn expansion_error_output(error: ExpansionError) -> CommandOutput {
    CommandOutput {
        status: error.status,
        stdout: Vec::new(),
        stderr: text_bytes(format!("xshi: {}\n", error.message)),
        process_status: Some(ProcessStatus::exited(error.status)),
        history_source: None,
        policy_refused: error.policy_refused,
    }
}

fn run_external_foreground(
    session: &mut Session,
    source: String,
    invocation: ProcessInvocation,
) -> CommandOutput {
    let options = SpawnManagedOptions {
        stdin: ManagedStdio::Inherit,
        stdout: ManagedStdio::Inherit,
        stderr: ManagedStdio::Inherit,
        group: ProcessGroupConfig::NewRoot,
        reset_signals: true,
        spawn: Default::default(),
    };
    if session.capturing {
        return run_external_captured(session, source, invocation);
    }
    let mut spawn_error_message: Option<String> = None;
    let started = {
        let mut policy = super::foreground::LaunchPolicy::install();
        spawn_managed_with_policy(&invocation, options, &mut policy)
    };
    let status = match started {
        Ok(mut child) => {
            let foreground = signal::ForegroundJob::take(child.process_group());
            let mut policy = InteractiveNoCancellation;
            match wait_managed(&mut child, WaitMode::InteractiveForeground, &mut policy) {
                Ok((ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status), _)) => {
                    status
                }
                Ok((ChildWaitOutcome::Stopped { signal: _ }, _)) => {
                    if session.job.is_some() {
                        let attrs = terminal_attrs();
                        let mut message = erase_stopped_key_echo(attrs.as_ref());
                        message.extend_from_slice(
                            b"xshi: a job is already suspended; resume it with fg before suspending another\n",
                        );
                        let _ = io::stderr().write_all(&message);
                        let group = ProcessGroup::from_pgid(new_root_process_group_id(child.pid));
                        group.signal(libc::SIGCONT);
                        let mut policy = InteractiveNoCancellation;
                        let status = loop {
                            match wait_managed(
                                &mut child,
                                WaitMode::InteractiveForeground,
                                &mut policy,
                            ) {
                                Ok((
                                    ChildWaitOutcome::Exited(status)
                                    | ChildWaitOutcome::Signaled(status),
                                    _,
                                )) => break status,
                                Ok((ChildWaitOutcome::Stopped { .. }, _)) => {
                                    group.signal(libc::SIGCONT);
                                }
                                Ok((ChildWaitOutcome::StillRunning, _)) => {
                                    break ProcessStatus::signaled(libc::SIGTERM);
                                }
                                Err(error) => {
                                    break process_error_status(&invocation.target, error);
                                }
                            }
                        };
                        drop(foreground);
                        return status_from_process_output(CommandOutput {
                            status: 0,
                            stdout: Vec::new(),
                            stderr: Vec::new(),
                            process_status: Some(status),
                            history_source: Some(source),
                            policy_refused: false,
                        });
                    }
                    let attrs = terminal_attrs();
                    drop(foreground);
                    let name = String::from_utf8_lossy(&invocation.target).into_owned();
                    let pgid = new_root_process_group_id(child.pid);
                    let stderr = stopped_notice(attrs.as_ref(), &name, pgid);
                    session.job = Some(InteractiveJob {
                        process: InteractiveJobProcess::Single(Box::new(child)),
                        command: name.clone(),
                        terminal_attrs: attrs,
                    });
                    return CommandOutput {
                        status: 148,
                        stdout: Vec::new(),
                        stderr,
                        process_status: Some(ProcessStatus::exited(148)),
                        history_source: Some(source),
                        policy_refused: false,
                    };
                }
                Ok((ChildWaitOutcome::StillRunning, _)) => ProcessStatus::signaled(libc::SIGTERM),
                Err(error) => process_error_status(&invocation.target, error),
            }
        }
        Err(mut error) => {
            spawn_error_message = exec_failure_message(session, &invocation.target, &mut error);
            process_error_status(&invocation.target, error)
        }
    };
    status_from_process_output(CommandOutput {
        status: 0,
        stdout: Vec::new(),
        stderr: spawn_error_message.map(text_bytes).unwrap_or_default(),
        process_status: Some(status),
        history_source: Some(source),
        policy_refused: false,
    })
}

/// Runs an external program whose standard output belongs to a command
/// substitution: stdout is captured, stderr and stdin stay with the terminal.
fn run_external_captured(
    session: &Session,
    source: String,
    invocation: ProcessInvocation,
) -> CommandOutput {
    let mut policy = super::foreground::LaunchPolicy::install();
    match run_capture_with_policy(&invocation, &mut policy) {
        Ok(output) => {
            let status = output
                .end
                .status
                .unwrap_or_else(|| ProcessStatus::exited(0));
            status_from_process_output(CommandOutput {
                status: 0,
                stdout: output.stdout,
                stderr: Vec::new(),
                process_status: Some(status),
                history_source: Some(source),
                policy_refused: false,
            })
        }
        Err(mut error) => {
            let message = exec_failure_message(session, &invocation.target, &mut error);
            status_from_process_output(CommandOutput {
                status: 0,
                stdout: Vec::new(),
                stderr: message.map(text_bytes).unwrap_or_default(),
                process_status: Some(process_error_status(&invocation.target, error)),
                history_source: Some(source),
                policy_refused: false,
            })
        }
    }
}

/// The diagnostic printed when a program cannot be started: `name: not found`
/// (127), `name: permission denied` (126), or, when the file exists and is
/// executable but its `#!` interpreter cannot be started,
/// `name: interp: bad interpreter: <reason>`.
fn exec_failure_message(session: &Session, target: &[u8], error: &mut RunError) -> Option<String> {
    let name = String::from_utf8_lossy(target);
    let (code_text, fallback) = match error.kind.as_str() {
        "not-found" => ("No such file or directory", format!("{name}: not found\n")),
        "canceled" => return None,
        "permission-denied" | "not-executable" | "exec-format" => {
            ("Permission denied", format!("{name}: permission denied\n"))
        }
        _ => return Some(format!("xshi: {name}: {}\n", error.message)),
    };
    if let Some(path) = resolve_exec_path(session, &name)
        && is_executable_file(&path)
        && let Some(interpreter) = read_shebang_interpreter(&path)
    {
        // A broken interpreter is "found but not executable": status 126.
        error.kind = "bad-interpreter".to_string();
        return Some(format!(
            "{name}: {interpreter}: bad interpreter: {code_text}\n"
        ));
    }
    Some(fallback)
}

fn resolve_exec_path(session: &Session, name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let path = PathBuf::from(name);
        return Some(if path.is_absolute() {
            path
        } else {
            session.cwd.join(path)
        });
    }
    let path_env = session.env.get(b"PATH".as_slice())?;
    std::env::split_paths(&OsString::from_vec(path_env.clone()))
        .map(|dir| {
            if dir.as_os_str().is_empty() {
                session.cwd.clone()
            } else {
                dir
            }
        })
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable_file(candidate))
}

/// The interpreter named by a `#!` first line, if the file has one.
fn read_shebang_interpreter(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut head = [0_u8; 256];
    let read = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
    let head = &head[..read];
    let line = head.strip_prefix(b"#!")?;
    let line = line.split(|byte| *byte == b'\n').next()?;
    let text = String::from_utf8_lossy(line);
    let interpreter = text.split_whitespace().next()?;
    Some(interpreter.to_string())
}

fn terminal_attrs() -> Option<Termios> {
    rtermios::tcgetattr(rustix::stdio::stdin()).ok()
}

fn invocation_display(invocation: &ProcessInvocation) -> String {
    std::iter::once(invocation.target.as_slice())
        .chain(invocation.argv.iter().map(Vec::as_slice))
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn process_error_status(target: &[u8], error: RunError) -> ProcessStatus {
    ProcessStatus::from_segments(vec![ProcessSegmentStatus {
        index: 0,
        target: target.to_vec(),
        pid: None,
        success: false,
        kind: ProcessSegmentStatusKind::Exec,
        code: None,
        error_kind: Some(error.kind),
        error_message: Some(error.message),
        errno: error.errno,
        usage: None,
    }])
}

/// The shell status of a finished command or pipeline: the last program's.
fn shell_status(status: &ProcessStatus) -> i32 {
    if let Some(segment) = status.segments.last() {
        return match segment.kind {
            ProcessSegmentStatusKind::Exit => segment.code.unwrap_or(1),
            ProcessSegmentStatusKind::Signal => 128 + segment.code.unwrap_or(0),
            ProcessSegmentStatusKind::Exec => match segment.error_kind.as_deref() {
                Some("not-found") => 127,
                Some("canceled") => 128 + libc::SIGINT,
                _ => 126,
            },
        };
    }
    match status.kind {
        ProcessStatusKind::Exit => status.code.unwrap_or(if status.success { 0 } else { 1 }),
        ProcessStatusKind::Signal => 128 + status.code.unwrap_or(0),
        ProcessStatusKind::Exec => 126,
    }
}

fn external_invocation(
    session: &Session,
    command: &SimpleCommand,
) -> Result<ProcessInvocation, ExpansionError> {
    let mut words = command.words.iter();
    let mut env_overlay = BTreeMap::new();
    while let Some(word) = words.clone().next() {
        let text = word.text();
        let Some((name, _value)) = parse_env_assignment(&text) else {
            break;
        };
        let expanded = expand_word_to_string(session, word)?;
        let Some((_, value)) = parse_env_assignment(&expanded) else {
            return Err(ExpansionError::usage(format!(
                "invalid environment assignment '{expanded}'"
            )));
        };
        env_overlay.insert(name.as_bytes().to_vec(), value.as_bytes().to_vec());
        words.next();
    }

    let leading = command.words.len() - words.len();
    let target_index = stage_command_index(session, command).unwrap_or(leading);
    words = command.words[target_index..].iter();
    let mut argv = Vec::new();
    for word in words {
        argv.extend(expand_word(session, word)?);
    }
    let Some(target) = argv.first() else {
        return Err(ExpansionError::usage("expected command"));
    };
    let mut env = session.env.clone();
    env.extend(env_overlay.clone());
    let worker = super::worker::flag(target.as_bytes());
    let (executable, argv0) = match worker {
        Some(_) => (
            std::env::current_exe()
                .map_err(|error| ExpansionError::usage(format!("cannot find the xshi executable: {error}")))?
                .into_os_string()
                .into_vec(),
            b"xshi".to_vec(),
        ),
        None => (target.as_bytes().to_vec(), target.as_bytes().to_vec()),
    };
    Ok(ProcessInvocation {
        target: executable,
        argv0,
        argv: worker
            .into_iter()
            .chain(argv.iter().skip(1).map(String::as_str))
            .map(|arg| arg.as_bytes().to_vec())
            .collect(),
        cwd: session.cwd.clone(),
        env,
        env_overlay,
        redirections: command
            .redirections
            .iter()
            .map(|redirection| external_redirections(session, redirection))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect(),
        timeout: None,
        cpu_max: None,
        child_umask: None,
        address_space: None,
        accepted_exit_codes: None,
        namespaces: None,
        confinement: None,
        rooted_executable: None,
        cgroup: None, credentials: None,
    })
}

fn external_redirections(
    session: &Session,
    redirection: &super::shell::Redirection,
) -> Result<Vec<ProcessRedirection>, ExpansionError> {
    let path_target = |word: &ShellWord| -> Result<PathBuf, ExpansionError> {
        let target = expand_word_to_string(session, word)?;
        let path = PathBuf::from(target);
        Ok(if path.is_absolute() {
            path
        } else {
            session.cwd.join(path)
        })
    };
    let file = |stream, mode, redirection: &super::shell::Redirection| {
        path_target(&redirection.target).map(|path| ProcessRedirection::File { stream, mode, path })
    };
    Ok(match redirection.kind {
        ShellRedirectionKind::StdinClose => vec![ProcessRedirection::ChildClose { stream: RedirectionStream::Stdin }],
        ShellRedirectionKind::Stdin => {
            vec![file(
                RedirectionStream::Stdin,
                FileRedirectionMode::Read,
                redirection,
            )?]
        }
        ShellRedirectionKind::StdoutWrite => {
            vec![file(
                RedirectionStream::Stdout,
                FileRedirectionMode::Write,
                redirection,
            )?]
        }
        ShellRedirectionKind::StdoutAppend => {
            vec![file(
                RedirectionStream::Stdout,
                FileRedirectionMode::Append,
                redirection,
            )?]
        }
        ShellRedirectionKind::StderrWrite => {
            vec![file(
                RedirectionStream::Stderr,
                FileRedirectionMode::Write,
                redirection,
            )?]
        }
        ShellRedirectionKind::StderrAppend => {
            vec![file(
                RedirectionStream::Stderr,
                FileRedirectionMode::Append,
                redirection,
            )?]
        }
        ShellRedirectionKind::StdoutToStderr => vec![ProcessRedirection::ChildDup {
            stream: RedirectionStream::Stdout,
            fd: 2,
        }],
        ShellRedirectionKind::StderrToStdout => vec![ProcessRedirection::ChildDup {
            stream: RedirectionStream::Stderr,
            fd: 1,
        }],
        ShellRedirectionKind::BothWrite => vec![
            file(
                RedirectionStream::Stdout,
                FileRedirectionMode::Write,
                redirection,
            )?,
            ProcessRedirection::ChildDup {
                stream: RedirectionStream::Stderr,
                fd: 1,
            },
        ],
        ShellRedirectionKind::BothAppend => vec![
            file(
                RedirectionStream::Stdout,
                FileRedirectionMode::Append,
                redirection,
            )?,
            ProcessRedirection::ChildDup {
                stream: RedirectionStream::Stderr,
                fd: 1,
            },
        ],
    })
}

fn validate_assignment_prefix(command: &SimpleCommand) -> Result<(), String> {
    for word in &command.words {
        let text = word.text();
        let Some((name, _)) = text.split_once('=') else {
            break;
        };
        if valid_env_name(name) {
            continue;
        }
        if !name.contains('/') {
            return Err(format!("invalid environment assignment '{text}'"));
        }
        break;
    }
    Ok(())
}

fn shell_compound_header(source: &str, first: &str) -> bool {
    let Ok(tokens) = lex_shell(source) else {
        return false;
    };
    let has = |keyword: &str| {
        tokens.iter().any(
            |token| matches!(token, ShellToken::Word(word) if unquoted_word_text(word) == Some(keyword)),
        )
    };
    match first {
        "if" => has("then") && has("fi"),
        "for" | "while" => has("do") && has("done"),
        _ => false,
    }
}

fn is_xsh_source(source: &str) -> bool {
    let trimmed = source.trim_start();
    let first = trimmed
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ';' | '(' | '{' | '['))
        .next()
        .unwrap_or("");
    if first == "type" {
        return looks_like_type_definition(trimmed);
    }
    if matches!(first, "true" | "false") {
        return looks_like_bool_expression(trimmed, first);
    }
    if first == "export" {
        return looks_like_xsh_export(trimmed);
    }
    if matches!(first, "if" | "for" | "while") && shell_compound_header(trimmed, first) {
        return false;
    }
    matches!(
        first,
        "let"
            | "var"
            | "proc"
            | "pure"
            | "use"
            | "if"
            | "for"
            | "while"
            | "match"
            | "return"
            | "defer"
            | "guard"
            | "run"
            | "print"
            | "eprint"
    ) || trimmed.starts_with('{')
        || (trimmed.starts_with('[') && !matches!(trimmed.as_bytes().get(1), None | Some(b' ')))
        || trimmed.starts_with('(')
        || trimmed.starts_with('"')
        || trimmed.starts_with("p\"")
        || trimmed.starts_with("f\"")
        || trimmed.starts_with("fp\"")
        || trimmed.starts_with("null")
        || trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit())
        || looks_like_module_qualified_start(first)
}

/// `export` is a shell builtin (`export NAME=value`) unless it begins an XSH
/// export: a declaration keyword, or the short form `export name: Type`.
fn looks_like_xsh_export(trimmed: &str) -> bool {
    let rest = trimmed
        .strip_prefix("export")
        .unwrap_or_default()
        .trim_start();
    let word_end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let (word, after) = rest.split_at(word_end);
    if word.is_empty() {
        return false;
    }
    matches!(word, "let" | "var" | "proc" | "pure" | "stream" | "type")
        && after.starts_with(|ch: char| ch.is_whitespace())
        || after.trim_start().starts_with(':')
}

fn looks_like_type_definition(trimmed: &str) -> bool {
    let rest = trimmed
        .strip_prefix("type")
        .unwrap_or_default()
        .trim_start();
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    let mut after_name = chars.as_str();
    while let Some(ch) = after_name.chars().next() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            after_name = &after_name[ch.len_utf8()..];
        } else {
            break;
        }
    }
    after_name.trim_start().starts_with('=')
}

fn looks_like_bool_expression(trimmed: &str, first: &str) -> bool {
    let rest = trimmed[first.len()..].trim_start();
    !rest.is_empty() && !matches!(rest.as_bytes().first().copied(), Some(b';' | b'|' | b'&'))
}

fn looks_like_module_qualified_start(first: &str) -> bool {
    let Some((module, member)) = first.split_once('.') else {
        return false;
    };
    valid_xsh_ident(module) && valid_xsh_ident(member)
}

fn valid_xsh_ident(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// One word after expansion and field splitting.
struct Field {
    /// The characters the word produced.
    text: String,
    /// The same characters as a glob pattern: quoted metacharacters escaped.
    pattern: String,
    /// Whether an unquoted metacharacter makes this a pattern.
    glob: bool,
}

fn is_glob_meta(ch: char) -> bool {
    matches!(ch, '*' | '?' | '[' | '\\')
}

/// Accumulates the fields of one shell word. Literal text and quoted
/// expansions extend the current field; unquoted expansions split on the
/// characters of `IFS`, so an empty one can vanish entirely.
struct FieldBuilder {
    separators: String,
    fields: Vec<Field>,
    text: String,
    pattern: String,
    started: bool,
}

impl FieldBuilder {
    fn new(session: &Session) -> Self {
        let separators = session
            .var(b"IFS")
            .map_or_else(|| " \t\n".to_owned(), |value| String::from_utf8_lossy(value).into_owned());
        Self {
            separators,
            fields: Vec::new(),
            text: String::new(),
            pattern: String::new(),
            started: false,
        }
    }

    fn literal(&mut self, text: &str, quoted: bool) {
        if text.is_empty() {
            self.started |= quoted;
            return;
        }
        self.started = true;
        self.text.push_str(text);
        for ch in text.chars() {
            if quoted && is_glob_meta(ch) {
                self.pattern.push('\\');
            }
            self.pattern.push(ch);
        }
    }

    fn expansion(&mut self, value: &str, quoted: bool) {
        if quoted {
            self.literal(value, true);
            self.started = true;
            return;
        }
        let mut buffer = [0_u8; 4];
        let mut chars = value.chars().peekable();
        while let Some(ch) = chars.next() {
            if !self.separators.contains(ch) {
                self.literal(ch.encode_utf8(&mut buffer), false);
                continue;
            }
            if ch.is_whitespace() {
                self.end_field();
                self.skip_blank_separators(&mut chars);
                if chars.next_if(|next| self.separators.contains(*next)).is_none() {
                    continue;
                }
            } else {
                self.started = true;
                self.end_field();
            }
            self.skip_blank_separators(&mut chars);
        }
    }

    fn skip_blank_separators(&self, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        while chars.next_if(|ch| ch.is_whitespace() && self.separators.contains(*ch)).is_some() {}
    }

    fn end_field(&mut self) {
        if !self.started {
            return;
        }
        let pattern = std::mem::take(&mut self.pattern);
        let glob = pattern_has_meta(&pattern);
        self.fields.push(Field {
            text: std::mem::take(&mut self.text),
            pattern,
            glob,
        });
        self.started = false;
    }

    fn finish(mut self) -> Vec<Field> {
        self.end_field();
        self.fields
    }
}

/// Whether a pattern holds an unescaped `*`, `?`, or closed `[`.
fn pattern_has_meta(pattern: &str) -> bool {
    let bytes = pattern.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 1,
            b'*' | b'?' => return true,
            b'[' if bytes[index + 1..].contains(&b']') => return true,
            _ => {}
        }
        index += 1;
    }
    false
}

fn expand_fields(
    session: &Session,
    word: &ShellWord,
    split: bool,
) -> Result<Vec<Field>, ExpansionError> {
    let mut builder = FieldBuilder::new(session);
    let mut first = true;
    for part in &word.parts {
        match part {
            ShellWordPart::Text {
                text,
                expand,
                glob: unquoted,
            } => {
                if *expand {
                    let text = if first && *unquoted {
                        expand_tilde(session, text)
                    } else {
                        text.clone()
                    };
                    expand_text(&mut builder, session, &text, !*unquoted || !split);
                } else {
                    builder.literal(text, true);
                }
            }
            ShellWordPart::CommandSubstitution {
                source,
                glob: unquoted,
            } => {
                let value = expand_command_substitution(session, source)?;
                builder.expansion(&value, !*unquoted || !split);
            }
            ShellWordPart::ArithmeticExpansion {
                source,
                glob: unquoted,
            } => {
                let value = expand_arithmetic(session, source)?;
                builder.expansion(&value, !*unquoted || !split);
            }
        }
        first = false;
    }
    Ok(builder.finish())
}

/// Expands `$NAME`, `${NAME}`, `$?`, and `$$` in `text`, feeding literal runs
/// and variable values to `builder`.
fn expand_text(builder: &mut FieldBuilder, session: &Session, text: &str, quoted: bool) {
    let mut literal = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            literal.push(ch);
            continue;
        }
        let value = match chars.peek().copied() {
            Some('?') => {
                chars.next();
                Some(session.dollar_status.to_string())
            }
            Some('$') => {
                chars.next();
                Some(std::process::id().to_string())
            }
            Some('{') => {
                chars.next();
                let mut name = String::new();
                while chars.peek().is_some_and(|ch| *ch != '}') {
                    name.push(chars.next().unwrap());
                }
                if chars.peek() == Some(&'}') {
                    chars.next();
                }
                Some(
                    session
                        .var(name.as_bytes())
                        .map(|value| String::from_utf8_lossy(value).into_owned())
                        .unwrap_or_default(),
                )
            }
            _ => {
                let mut name = String::new();
                while chars
                    .peek()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                {
                    name.push(chars.next().unwrap());
                }
                if name.is_empty() {
                    literal.push('$');
                    None
                } else {
                    Some(
                        session
                            .var(name.as_bytes())
                            .map(|value| String::from_utf8_lossy(value).into_owned())
                            .unwrap_or_default(),
                    )
                }
            }
        };
        if let Some(value) = value {
            builder.literal(&std::mem::take(&mut literal), quoted);
            builder.expansion(&value, quoted);
        }
    }
    builder.literal(&literal, quoted);
}

pub(super) fn expand_word(
    session: &Session,
    word: &ShellWord,
) -> Result<Vec<String>, ExpansionError> {
    let mut output = Vec::new();
    for field in expand_fields(session, word, true)? {
        if field.glob && has_glob_meta(&field.pattern) {
            output.extend(expand_glob(session, &field.pattern)?);
        } else {
            output.push(field.text);
        }
    }
    Ok(output)
}

/// Expands a word that stays one string: no splitting and no globbing, as for
/// assignment values and redirection targets.
pub(super) fn expand_word_to_string(
    session: &Session,
    word: &ShellWord,
) -> Result<String, ExpansionError> {
    let fields = expand_fields(session, word, false)?;
    Ok(fields
        .into_iter()
        .map(|field| field.text)
        .collect::<Vec<_>>()
        .join(" "))
}

fn expand_command_words(
    session: &Session,
    words: &[ShellWord],
) -> Result<Vec<String>, ExpansionError> {
    let mut output = Vec::new();
    for word in words {
        output.extend(expand_word(session, word)?);
    }
    Ok(output)
}

fn expand_command_substitution(session: &Session, source: &str) -> Result<String, ExpansionError> {
    let line = ShellParser::new(source)
        .parse_line()
        .map_err(|message| ExpansionError::usage(format!("command substitution: {message}")))?;
    let mut nested = session.fork_for_substitution();
    let output = execute_shell_line(&mut nested, line, source);
    // Diagnostics reach the terminal as they would from any command; the
    // substitution's status does not stop the command that uses it.
    let _ = io::stderr().write_all(&output.stderr);
    if output.policy_refused {
        return Err(ExpansionError::policy("0:0: command refused by policy in child evaluator"));
    }
    let mut text = String::from_utf8(output.stdout)
        .map_err(|_| ExpansionError::usage("command substitution produced non-UTF-8 output"))?;
    // Trailing newlines are not part of a substitution's value.
    text.truncate(text.trim_end_matches('\n').len());
    Ok(text)
}

fn expand_arithmetic(session: &Session, source: &str) -> Result<String, ExpansionError> {
    ArithmeticParser::new(session, source)
        .parse()
        .map(|value| value.to_string())
}

fn expand_tilde(session: &Session, word: &str) -> String {
    let Some(home) = &session.home else {
        return word.to_string();
    };
    if word == "~" {
        home.display().to_string()
    } else if let Some(rest) = word.strip_prefix("~/") {
        home.join(rest).display().to_string()
    } else {
        word.to_string()
    }
}

/// Reads a number as it is written in an expression: decimal, `0x1f` or `017`.
fn arithmetic_integer(digits: &str) -> Option<i64> {
    let (radix, digits) = if let Some(hex) = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
        (16, hex)
    } else if digits.len() > 1 && digits.starts_with('0') {
        (8, digits)
    } else {
        (10, digits)
    };
    if digits.starts_with(['+', '-']) {
        return None;
    }
    i64::from_str_radix(digits, radix).ok()
}

struct ArithmeticParser<'a> {
    session: &'a Session,
    source: &'a str,
    pos: usize,
    /// In a branch that `&&`, `||` or `?` leaves out, where no operation fails.
    skipped: bool,
}

impl<'a> ArithmeticParser<'a> {
    fn new(session: &'a Session, source: &'a str) -> Self {
        Self {
            session,
            source,
            pos: 0,
            skipped: false,
        }
    }

    fn parse(mut self) -> Result<i64, ExpansionError> {
        let value = self.parse_expr()?;
        self.skip_ws();
        if self.pos != self.source.len() {
            return Err(self.error("unexpected token in arithmetic expansion"));
        }
        Ok(value)
    }

    fn parse_expr(&mut self) -> Result<i64, ExpansionError> {
        let condition = self.parse_binary(0)?;
        self.skip_ws();
        if !self.take('?') {
            return Ok(condition);
        }
        let chosen = self.parse_branch(condition != 0, Self::parse_expr)?;
        self.skip_ws();
        if !self.take(':') {
            return Err(self.error("expected ':' in arithmetic expansion"));
        }
        let other = self.parse_branch(condition == 0, Self::parse_expr)?;
        Ok(if condition != 0 { chosen } else { other })
    }

    fn parse_branch(&mut self, wanted: bool, parse: impl FnOnce(&mut Self) -> Result<i64, ExpansionError>) -> Result<i64, ExpansionError> {
        let outer = self.skipped;
        self.skipped |= !wanted;
        let value = parse(self);
        self.skipped = outer;
        value
    }

    /// The operator at the cursor and how strongly it binds.
    fn operator(&mut self) -> Option<(&'static str, u8)> {
        // A longer one stands before the one that it starts with.
        const OPERATORS: [(&str, u8); 19] = [
            ("||", 0), ("&&", 1), ("|", 2), ("^", 3), ("&", 4), ("==", 5), ("!=", 5), ("<<", 7), (">>", 7), ("<=", 6),
            (">=", 6), ("<", 6), (">", 6), ("+", 8), ("-", 8), ("**", 10), ("*", 9), ("/", 9), ("%", 9),
        ];
        self.skip_ws();
        let rest = &self.source[self.pos..];
        OPERATORS.into_iter().find(|(operator, _)| rest.starts_with(operator))
    }

    fn parse_binary(&mut self, weakest: u8) -> Result<i64, ExpansionError> {
        let mut left = self.parse_unary()?;
        while let Some((operator, strength)) = self.operator()
            && strength >= weakest
        {
            self.pos += operator.len();
            let wanted = match operator {
                "&&" => left != 0,
                "||" => left == 0,
                _ => true,
            };
            // Only powers group to the right.
            let next = if operator == "**" { strength } else { strength + 1 };
            let right = self.parse_branch(wanted, |parser| parser.parse_binary(next))?;
            left = self.apply(operator, left, right)?;
        }
        Ok(left)
    }

    fn apply(&self, operator: &str, left: i64, right: i64) -> Result<i64, ExpansionError> {
        let value = match operator {
            "||" => Some(i64::from(left != 0 || right != 0)),
            "&&" => Some(i64::from(left != 0 && right != 0)),
            "|" => Some(left | right),
            "^" => Some(left ^ right),
            "&" => Some(left & right),
            "==" => Some(i64::from(left == right)),
            "!=" => Some(i64::from(left != right)),
            "<=" => Some(i64::from(left <= right)),
            ">=" => Some(i64::from(left >= right)),
            "<" => Some(i64::from(left < right)),
            ">" => Some(i64::from(left > right)),
            "+" => left.checked_add(right),
            "-" => left.checked_sub(right),
            "*" => left.checked_mul(right),
            "/" | "%" if right == 0 && !self.skipped => return Err(self.error("division by zero")),
            "/" => left.checked_div(right),
            "%" => left.checked_rem(right),
            "<<" | ">>" | "**" if !self.skipped && (right < 0 || (operator != "**" && right > 63)) => {
                return Err(self.error(format!("{operator} by {right} in arithmetic expansion")));
            }
            "<<" => Some(left.wrapping_shl(right as u32)),
            ">>" => Some(left.wrapping_shr(right as u32)),
            _ => u32::try_from(right).ok().and_then(|right| left.checked_pow(right)),
        };
        match value {
            Some(value) => Ok(value),
            None if self.skipped => Ok(0),
            None => Err(self.error("arithmetic overflow")),
        }
    }

    fn parse_unary(&mut self) -> Result<i64, ExpansionError> {
        self.skip_ws();
        if self.take('+') {
            return self.parse_unary();
        }
        if self.take('-') {
            return self
                .parse_unary()?
                .checked_neg()
                .ok_or_else(|| self.error("arithmetic overflow"));
        }
        if self.take('!') {
            return Ok((self.parse_unary()? == 0) as i64);
        }
        if self.take('~') {
            return Ok(!self.parse_unary()?);
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<i64, ExpansionError> {
        self.skip_ws();
        if self.take('(') {
            let value = self.parse_expr()?;
            self.skip_ws();
            if !self.take(')') {
                return Err(self.error("expected ')' in arithmetic expansion"));
            }
            return Ok(value);
        }
        if self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            return self.parse_number();
        }
        if self.peek() == Some('$') {
            self.pos += '$'.len_utf8();
        }
        if self
            .peek()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        {
            return self.parse_variable();
        }
        Err(self.error("expected arithmetic value"))
    }

    fn parse_number(&mut self) -> Result<i64, ExpansionError> {
        let start = self.pos;
        while self.peek().is_some_and(|ch| ch.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        arithmetic_integer(&self.source[start..self.pos]).ok_or_else(|| self.error("invalid arithmetic integer"))
    }

    fn parse_variable(&mut self) -> Result<i64, ExpansionError> {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            self.pos += 1;
        }
        let name = &self.source[start..self.pos];
        let Some(value) = self.session.var(name.as_bytes()) else {
            return Ok(0);
        };
        let text = String::from_utf8_lossy(value);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }
        // A value such as 08 counts as decimal, as in ish.
        trimmed
            .parse::<i64>()
            .ok()
            .or_else(|| arithmetic_integer(trimmed))
            .ok_or_else(|| self.error(format!("invalid arithmetic variable '{name}'")))
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|ch| ch.is_whitespace()) {
            self.pos += self.peek().unwrap().len_utf8();
        }
    }

    fn take(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += expected.len_utf8();
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.pos..].chars().next()
    }

    fn error(&self, message: impl Into<String>) -> ExpansionError {
        ExpansionError::usage(format!("0:0: arithmetic error: {}", message.into()))
    }
}

pub(super) fn xsh_word(word: &str) -> String {
    if !word.is_empty()
        && !word.starts_with('.')
        && word.bytes().all(|byte| {
            matches!(
                byte,
                b'A'..=b'Z'
                    | b'a'..=b'z'
                    | b'0'..=b'9'
                    | b'_'
                    | b'@'
                    | b'%'
                    | b'+'
                    | b'='
                    | b':'
                    | b','
                    | b'.'
                    | b'/'
                    | b'-'
            )
        })
    {
        return word.to_string();
    }
    let mut out = String::from("\"");
    for ch in word.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn shell_quote(word: &str) -> String {
    if word
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&byte))
    {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub(super) fn parse_env_assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    valid_env_name(name).then_some((name, value))
}

pub(super) fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Commands the shell runs itself, after alias expansion, so their behavior
/// does not depend on which `echo` the platform ships.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InternalCommand {
    Echo,
    Printf,
    Test,
    Bracket,
    Pwd,
    True,
    False,
}

fn internal_command_name(name: &str) -> Option<InternalCommand> {
    Some(match name {
        "echo" => InternalCommand::Echo,
        "printf" => InternalCommand::Printf,
        "test" => InternalCommand::Test,
        "[" => InternalCommand::Bracket,
        "pwd" => InternalCommand::Pwd,
        "true" => InternalCommand::True,
        "false" => InternalCommand::False,
        _ => return None,
    })
}

/// Runs an internal command. `args` excludes the command name.
fn run_internal(session: &Session, kind: InternalCommand, args: &[String]) -> BuiltinRun {
    match kind {
        InternalCommand::Printf => run_printf(args),
        InternalCommand::Test => test_command::run_test(args, &session.cwd),
        InternalCommand::Bracket => test_command::run_bracket(args, &session.cwd),
        InternalCommand::True => BuiltinRun::status(0),
        InternalCommand::False => BuiltinRun::status(1),
        InternalCommand::Pwd => BuiltinRun {
            status: 0,
            stdout: format!("{}\n", session.cwd.display()).into_bytes(),
            stderr: Vec::new(),
        },
        InternalCommand::Echo => {
            let mut index = 0;
            let mut newline = true;
            let mut escape = false;
            while let Some(flag) = args.get(index) {
                let letters = flag.strip_prefix('-').unwrap_or("");
                if letters.is_empty() || !letters.bytes().all(|letter| matches!(letter, b'n' | b'e' | b'E')) {
                    break;
                }
                for letter in letters.bytes() {
                    match letter {
                        b'n' => newline = false,
                        letter => escape = letter == b'e',
                    }
                }
                index += 1;
            }
            let text = args[index..].join(" ");
            let (mut stdout, ended) = if escape { unescape_echo(&text) } else { (text.into_bytes(), false) };
            if newline && !ended {
                stdout.push(b'\n');
            }
            BuiltinRun { status: 0, stdout, stderr: Vec::new() }
        }
    }
}


/*
Adapted from ish c30a151, crates/epsh/src/builtins.rs.

MIT License

Copyright (c) 2026 joshuarli

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
fn run_printf(args: &[String]) -> BuiltinRun {
    let args = args.strip_prefix(&["--".to_string()]).unwrap_or(args);
    if args.is_empty() {
        return BuiltinRun { status: 1, stdout: Vec::new(), stderr: b"printf: usage: printf format [arguments]\n".to_vec() };
    }

    let format = &args[0];
    let mut arg_idx = 1;
    let fmt_chars: Vec<char> = format.chars().collect();
    let mut out = Vec::new();
    let mut stderr = Vec::new();

    let push = |out: &mut Vec<u8>, ch: char| out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());

    loop {
        let mut i = 0;
        let arg_start = arg_idx;
        while i < fmt_chars.len() {
            if fmt_chars[i] == '\\' {
                i += 1;
                if i < fmt_chars.len() {
                    match fmt_chars[i] {
                        'n' => push(&mut out, '\n'),
                        't' => push(&mut out, '\t'),
                        'r' => push(&mut out, '\r'),
                        '\\' => push(&mut out, '\\'),
                        '"' => push(&mut out, '"'),
                        'a' => push(&mut out, '\x07'),
                        'b' => push(&mut out, '\x08'),
                        'f' => push(&mut out, '\x0c'),
                        'v' => push(&mut out, '\x0b'),
                        '0' => {
                            i += 1;
                            let start = i;
                            while i < fmt_chars.len()
                                && i < start + 3
                                && matches!(fmt_chars[i], '0'..='7')
                            {
                                i += 1;
                            }
                            let oct: String = fmt_chars[start..i].iter().collect();
                            let n = u8::from_str_radix(&oct, 8).unwrap_or(0);
                            out.push(n);
                            continue;
                        }
                        'e' => push(&mut out, '\x1b'),
                        'x' if fmt_chars.get(i + 1).is_some_and(char::is_ascii_hexdigit) => {
                            let digits: String = fmt_chars[i + 1..].iter().take(2).take_while(|digit| digit.is_ascii_hexdigit()).collect();
                            out.push(u8::from_str_radix(&digits, 16).unwrap_or(0));
                            i += digits.len();
                        }
                        c => {
                            push(&mut out, '\\');
                            push(&mut out, c);
                        }
                    }
                    i += 1;
                } else {
                    push(&mut out, '\\');
                }
            } else if fmt_chars[i] == '%' {
                i += 1;
                if i >= fmt_chars.len() {
                    push(&mut out, '%');
                    break;
                }
                let mut flags = String::new();
                while i < fmt_chars.len() && matches!(fmt_chars[i], '-' | '+' | ' ' | '0' | '#')
                {
                    flags.push(fmt_chars[i]);
                    i += 1;
                }
                let width = printf_count(&fmt_chars, &mut i, args, &mut arg_idx, &mut stderr);
                // A negative width from an argument means the left side.
                if width.is_some_and(|width| width < 0) {
                    flags.push('-');
                }
                let width = width.map_or(0, |width| usize::try_from(width.unsigned_abs()).unwrap_or(usize::MAX));
                let mut precision = None;
                if i < fmt_chars.len() && fmt_chars[i] == '.' {
                    i += 1;
                    let count = printf_count(&fmt_chars, &mut i, args, &mut arg_idx, &mut stderr).unwrap_or(0);
                    precision = (count >= 0).then(|| usize::try_from(count).unwrap_or(usize::MAX));
                }
                if i >= fmt_chars.len() {
                    stderr.extend_from_slice(b"printf: `%': missing format character\n");
                    return BuiltinRun { status: 1, stdout: out, stderr };
                }
                // For text the precision only cuts. The rest is kept in memory before it is written.
                let long = if fmt_chars[i] == 's' { width } else { width.max(precision.unwrap_or(0)) };
                if long > PRINTF_FIELD_MOST {
                    stderr.extend(format!("printf: a field of {long} characters: Result too large\n").into_bytes());
                    return BuiltinRun { status: 1, stdout: out, stderr };
                }
                let conv = fmt_chars[i];
                i += 1;
                let left_align = flags.contains('-');
                let pad = |out: &mut Vec<u8>, text: &[u8]| {
                    let padding = width.saturating_sub(String::from_utf8_lossy(text).chars().count());
                    if !left_align {
                        out.extend(std::iter::repeat_n(b' ', padding));
                    }
                    out.extend_from_slice(text);
                    if left_align {
                        out.extend(std::iter::repeat_n(b' ', padding));
                    }
                };
                match conv {
                    's' => {
                        let val = args.get(arg_idx).map(|s| s.as_str()).unwrap_or("");
                        arg_idx += 1;
                        let val = if let Some(precision) = precision {
                            let bytes = val.as_bytes();
                            &bytes[..bytes.len().min(precision)]
                        } else {
                            val.as_bytes()
                        };
                        pad(&mut out, val);
                    }
                    'd' | 'i' | 'o' | 'u' | 'x' | 'X' | 'e' | 'E' | 'f' | 'F' | 'g' | 'G' => {
                        let text = args.get(arg_idx).map_or("", String::as_str);
                        arg_idx += 1;
                        let (number, whole) = printf_number(text, conv);
                        if !whole {
                            stderr.extend(format!("printf: {text}: invalid number\n").into_bytes());
                        }
                        out.extend(number.format(&flags, width, precision, conv));
                    }
                    'c' => {
                        let val = args.get(arg_idx).and_then(|s| s.chars().next());
                        arg_idx += 1;
                        pad(&mut out, val.map(String::from).unwrap_or_default().as_bytes());
                    }
                    '%' => push(&mut out, '%'),
                    'b' => {
                        let val = args.get(arg_idx).map(|s| s.as_str()).unwrap_or("");
                        arg_idx += 1;
                        let (text, ended) = unescape_echo(val);
                        pad(&mut out, &text);
                        if ended {
                            return BuiltinRun { status: i32::from(!stderr.is_empty()), stdout: out, stderr };
                        }
                    }
                    c => {
                        stderr.extend(format!("printf: `{c}': invalid format character\n").into_bytes());
                        return BuiltinRun { status: 1, stdout: out, stderr };
                    }
                }
            } else {
                push(&mut out, fmt_chars[i]);
                i += 1;
            }
        }
        if arg_idx == arg_start || arg_idx >= args.len() {
            break;
        }
    }

    BuiltinRun { status: i32::from(!stderr.is_empty()), stdout: out, stderr }
}

/// The longest field that `printf` pads a value to. A slip of the finger must not take all memory.
const PRINTF_FIELD_MOST: usize = 1 << 24;

/// Reads a width or a precision, which `*` takes from the next argument.
fn printf_count(format: &[char], at: &mut usize, args: &[String], arg_idx: &mut usize, stderr: &mut Vec<u8>) -> Option<i64> {
    if format.get(*at) == Some(&'*') {
        *at += 1;
        let text = args.get(*arg_idx).map_or("", String::as_str);
        *arg_idx += 1;
        let (number, whole) = printf_number(text, 'd');
        if !whole {
            stderr.extend(format!("printf: {text}: invalid number\n").into_bytes());
        }
        let PrintfNumber::Whole(count) = number else { return None };
        return i64::try_from(count).ok();
    }
    let digits: String = format[*at..].iter().take_while(|digit| digit.is_ascii_digit()).collect();
    *at += digits.len();
    if digits.is_empty() { None } else { Some(digits.parse().unwrap_or(i64::MAX)) }
}

enum PrintfNumber {
    Whole(i128),
    Float(f64),
}

/// The number that a conversion prints for an argument, and whether all of the
/// argument was one. `'A` is the code of the character.
fn printf_number(text: &str, conv: char) -> (PrintfNumber, bool) {
    let float = matches!(conv, 'e' | 'E' | 'f' | 'F' | 'g' | 'G');
    let as_wanted = |value: i128| if float { PrintfNumber::Float(value as f64) } else { PrintfNumber::Whole(value) };
    let text = text.trim_start();
    if text.is_empty() {
        return (as_wanted(0), true);
    }
    if let Some(quoted) = text.strip_prefix(['\'', '"']) {
        return (as_wanted(quoted.chars().next().map_or(0, |ch| i128::from(u32::from(ch)))), true);
    }
    if float && let Ok(value) = text.parse::<f64>() {
        return (PrintfNumber::Float(value), true);
    }
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (radix, digits) = if let Some(hex) = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
        (16, hex)
    } else if digits.len() > 1 && digits.starts_with('0') && !float {
        (8, digits)
    } else {
        (10, digits)
    };
    if float && radix == 10 {
        // The longest start of the text that is a number.
        let value = (1..text.len()).rev().filter(|end| text.is_char_boundary(*end)).find_map(|end| text[..end].parse::<f64>().ok());
        return (PrintfNumber::Float(value.unwrap_or(0.0)), false);
    }
    let count = digits.bytes().take_while(|digit| char::from(*digit).is_digit(radix)).count();
    let value = i128::from_str_radix(&digits[..count], radix).unwrap_or(if count == 0 { 0 } else { i128::MAX });
    let value = if negative { -value } else { value };
    let fits = if matches!(conv, 'd' | 'i') {
        value.clamp(i128::from(i64::MIN), i128::from(i64::MAX))
    } else {
        value.clamp(i128::from(i64::MIN), i128::from(u64::MAX))
    };
    (as_wanted(fits), count > 0 && count == digits.len() && fits == value)
}

impl PrintfNumber {
    fn format(&self, flags: &str, width: usize, precision: Option<usize>, conv: char) -> Vec<u8> {
        let mut template = format!("%{flags}*.*");
        if matches!(self, Self::Whole(_)) {
            template.push_str("ll");
        }
        template.push(conv);
        let template = std::ffi::CString::new(template).expect("a format of flags and letters has no NUL");
        let limit = |count: usize| i32::try_from(count).unwrap_or(i32::MAX / 2);
        let width = limit(width);
        // A negative precision counts as none.
        let precision = precision.map_or(-1, limit);
        let print = |buffer: &mut [u8]| {
            // SAFETY: the template holds only flags, a width and a precision that are both passed as ints, and one
            // conversion of the type that is passed. The buffer is as long as is said.
            unsafe {
                match self {
                    Self::Whole(value) => libc::snprintf(buffer.as_mut_ptr().cast(), buffer.len(), template.as_ptr(), width, precision, *value as libc::c_longlong),
                    Self::Float(value) => libc::snprintf(buffer.as_mut_ptr().cast(), buffer.len(), template.as_ptr(), width, precision, *value),
                }
            }
        };
        let mut buffer = vec![0; 64];
        let needed = usize::try_from(print(&mut buffer)).unwrap_or(0);
        if needed >= buffer.len() {
            buffer.resize(needed + 1, 0);
            print(&mut buffer);
        }
        buffer.truncate(needed);
        buffer
    }
}

/// Decodes the escapes of `echo -e` and `%b`, and tells whether `\c` ended the output.
fn unescape_echo(text: &str) -> (Vec<u8>, bool) {
    let mut result = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        let Some((&escape, after)) = rest.split_first().filter(|_| byte == b'\\') else {
            result.push(byte);
            continue;
        };
        rest = after;
        let digits = |radix: u32, most: usize| after.iter().take(most).take_while(|digit| char::from(**digit).is_digit(radix)).count();
        let number = |digits: &[u8], radix: u32| digits.iter().fold(0_u32, |number, digit| number * radix + char::from(*digit).to_digit(radix).unwrap_or(0)) as u8;
        match escape {
            b'n' => result.push(b'\n'),
            b't' => result.push(b'\t'),
            b'\\' => result.push(b'\\'),
            b'a' => result.push(0x07),
            b'b' => result.push(0x08),
            b'e' => result.push(0x1b),
            b'f' => result.push(0x0c),
            b'r' => result.push(b'\r'),
            b'v' => result.push(0x0b),
            b'c' => return (result, true),
            b'0' => {
                let (octal, after) = after.split_at(digits(8, 3));
                result.push(number(octal, 8));
                rest = after;
            }
            b'x' if digits(16, 2) > 0 => {
                let (hex, after) = after.split_at(digits(16, 2));
                result.push(number(hex, 16));
                rest = after;
            }
            other => result.extend([b'\\', other]),
        }
    }
    (result, false)
}

/// What a builtin produced, before redirections and pipes decide where it goes.
struct BuiltinRun {
    status: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl BuiltinRun {
    fn status(status: i32) -> Self {
        Self {
            status,
            stdout: Vec::new(),
            stderr: Vec::new(),
        }
    }

    fn into_output(self) -> CommandOutput {
        CommandOutput {
            status: self.status,
            stdout: self.stdout,
            stderr: self.stderr,
            process_status: Some(ProcessStatus::exited(self.status)),
            history_source: None,
            policy_refused: false,
        }
    }
}

/// Where a builtin's stream ends up once redirections are applied.
#[derive(Clone, Copy)]
enum Sink {
    Stdout,
    Stderr,
    File(usize),
}

/// Applies a command's redirections to the output of a builtin. Returns the
/// bytes that still belong on stdout and stderr; a redirection that cannot be
/// opened fails the command.
fn apply_builtin_redirections(
    session: &Session,
    redirections: &[super::shell::Redirection],
    run: BuiltinRun,
) -> CommandOutput {
    if redirections.is_empty() {
        return run.into_output();
    }
    match open_builtin_redirections(session, redirections) {
        Ok(plan) => plan.apply(run),
        Err(output) => output,
    }
}

/// Opened redirection sinks, so a builtin's targets exist before it runs.
struct RedirectionPlan {
    files: Vec<fs::File>,
    stdout_sink: Sink,
    stderr_sink: Sink,
}

impl RedirectionPlan {
    fn apply(self, run: BuiltinRun) -> CommandOutput {
        let mut files = self.files;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        for (sink, bytes) in [(self.stdout_sink, run.stdout), (self.stderr_sink, run.stderr)] {
            match sink {
                Sink::Stdout => stdout.extend_from_slice(&bytes),
                Sink::Stderr => stderr.extend_from_slice(&bytes),
                Sink::File(index) => {
                    let _ = files[index].write_all(&bytes);
                }
            }
        }
        CommandOutput {
            status: run.status,
            stdout,
            stderr,
            process_status: Some(ProcessStatus::exited(run.status)),
            history_source: None,
            policy_refused: false,
        }
    }
}

fn open_builtin_redirections(
    session: &Session,
    redirections: &[super::shell::Redirection],
) -> Result<RedirectionPlan, CommandOutput> {
    let mut files: Vec<fs::File> = Vec::new();
    let mut stdout_sink = Sink::Stdout;
    let mut stderr_sink = Sink::Stderr;
    for redirection in redirections {
        let target = match expand_word_to_string(session, &redirection.target) {
            Ok(target) => target,
            Err(error) => return Err(expansion_error_output(error)),
        };
        let path = if Path::new(&target).is_absolute() {
            PathBuf::from(&target)
        } else {
            session.cwd.join(&target)
        };
        let open_target = |mode| {
            let mut policy = super::foreground::LaunchPolicy::install();
            open_redirection(&path, mode, &mut policy)
        };
        let open = |append: bool, files: &mut Vec<fs::File>| -> Result<Sink, CommandOutput> {
            let mode = if append { FileRedirectionMode::Append } else { FileRedirectionMode::Write };
            match open_target(mode) {
                Ok(file) => {
                    files.push(file);
                    Ok(Sink::File(files.len() - 1))
                }
                Err(error) if error.kind == "canceled" => Err(interrupted_output()),
                Err(RunError { message: error, .. }) => Err(BuiltinRun {
                    status: 2,
                    stdout: Vec::new(),
                    stderr: text_bytes(format!("{target}: {error}\nxshi: {error}\n")),
                }
                .into_output()),
            }
        };
        match redirection.kind {
            ShellRedirectionKind::StdinClose => {}
            ShellRedirectionKind::Stdin => {
                if let Err(error) = open_target(FileRedirectionMode::Read) {
                    if error.kind == "canceled" {
                        return Err(interrupted_output());
                    }
                    let error = error.message;
                    return Err(BuiltinRun {
                        status: 1,
                        stdout: Vec::new(),
                        stderr: text_bytes(format!("xshi: {target}: {error}\n")),
                    }
                    .into_output());
                }
            }
            ShellRedirectionKind::StdoutWrite | ShellRedirectionKind::StdoutAppend => {
                stdout_sink = open(
                    redirection.kind == ShellRedirectionKind::StdoutAppend,
                    &mut files,
                )?;
            }
            ShellRedirectionKind::StderrWrite | ShellRedirectionKind::StderrAppend => {
                stderr_sink = open(
                    redirection.kind == ShellRedirectionKind::StderrAppend,
                    &mut files,
                )?;
            }
            ShellRedirectionKind::BothWrite | ShellRedirectionKind::BothAppend => {
                let sink = open(
                    redirection.kind == ShellRedirectionKind::BothAppend,
                    &mut files,
                )?;
                stdout_sink = sink;
                stderr_sink = sink;
            }
            ShellRedirectionKind::StdoutToStderr => stdout_sink = stderr_sink,
            ShellRedirectionKind::StderrToStdout => stderr_sink = stdout_sink,
        }
    }
    Ok(RedirectionPlan {
        files,
        stdout_sink,
        stderr_sink,
    })
}


#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SessionBuiltin {
    Export,
    Fg,
    Noop,
    Cd,
    Set,
    Unset,
    Alias,
    Z,
    Denv,
    Clear,
    Fdu,
    List,
    ListHidden,
    Which,
    History,
    Command,
    File(super::fs_command::FileOperation),
    RemoveTree,
    Sync,
}

fn session_builtin_name(name: &str) -> Option<SessionBuiltin> {
    Some(match name {
        "export" => SessionBuiltin::Export,
        "fg" => SessionBuiltin::Fg,
        ":" => SessionBuiltin::Noop,
        "cd" => SessionBuiltin::Cd,
        "set" => SessionBuiltin::Set,
        "unset" => SessionBuiltin::Unset,
        "alias" => SessionBuiltin::Alias,
        "z" => SessionBuiltin::Z,
        "denv" => SessionBuiltin::Denv,
        "c" => SessionBuiltin::Clear,
        "fdu" => SessionBuiltin::Fdu,
        "l" => SessionBuiltin::List,
        "ll" => SessionBuiltin::ListHidden,
        "w" | "which" | "type" => SessionBuiltin::Which,
        "history" => SessionBuiltin::History,
        "command" => SessionBuiltin::Command,
        "cp" => SessionBuiltin::File(super::fs_command::FileOperation::Copy),
        "mv" => SessionBuiltin::File(super::fs_command::FileOperation::Move),
        "rmrf" => SessionBuiltin::RemoveTree,
        "rsync" => SessionBuiltin::Sync,
        _ => return None,
    })
}

/// A builtin that runs on XSH's transfer engine in the shell process.
#[derive(Clone, Copy)]
enum NativeFileCommand {
    File(super::fs_command::FileOperation),
    RemoveTree,
    Sync,
}

impl NativeFileCommand {
    fn of(kind: SessionBuiltin) -> Option<Self> {
        match kind {
            SessionBuiltin::File(operation) => Some(Self::File(operation)),
            SessionBuiltin::RemoveTree => Some(Self::RemoveTree),
            SessionBuiltin::Sync => Some(Self::Sync),
            _ => None,
        }
    }
}

/// Resolves `HOME` and `TMPDIR` the way the command's own environment would
/// see them: exported values, overridden by assignment prefixes.
fn native_file_context(
    session: &Session,
    assignments: &[ShellWord],
) -> Result<super::fs_command::FileContext, CommandOutput> {
    let exported = |name: &[u8]| {
        session
            .env
            .get(name)
            .map(|value| String::from_utf8_lossy(value).into_owned())
    };
    let mut home = exported(b"HOME");
    let mut scratch = exported(b"TMPDIR");
    for word in assignments {
        let expanded = expand_word_to_string(session, word).map_err(expansion_error_output)?;
        match parse_env_assignment(&expanded) {
            Some(("HOME", value)) => home = Some(value.to_owned()),
            Some(("TMPDIR", value)) => scratch = Some(value.to_owned()),
            _ => {}
        }
    }
    Ok(super::fs_command::FileContext {
        cwd: session.cwd.clone(),
        home: home.filter(|home| !home.is_empty()).map(PathBuf::from),
        scratch: scratch.map_or_else(|| PathBuf::from("/tmp"), PathBuf::from),
    })
}

fn native_stream<'a>(
    sink: Sink,
    files: &[fs::File],
    buffer: &'a mut Vec<u8>,
) -> io::Result<super::foreground::Sink<'a>> {
    match sink {
        Sink::Stdout | Sink::Stderr => Ok(super::foreground::Sink::Buffer(buffer)),
        Sink::File(index) => Ok(super::foreground::Sink::File(files[index].try_clone()?)),
    }
}

/// Runs `cp`, `mv`, `rsync` or `rmrf` with its streams bound to the opened
/// redirection targets, so a failing target stops the work as it happens.
fn run_native_file_command(
    session: &Session,
    command: &SimpleCommand,
    native: NativeFileCommand,
    name: &str,
    args: &[String],
    plan: Option<RedirectionPlan>,
) -> CommandOutput {
    let assignments = command
        .words
        .iter()
        .take_while(|word| parse_env_assignment(&word.text()).is_some())
        .count();
    let context = match native_file_context(session, &command.words[..assignments]) {
        Ok(context) => context,
        Err(output) => return output,
    };
    let (files, stdout_sink, stderr_sink) = match plan {
        Some(plan) => (plan.files, plan.stdout_sink, plan.stderr_sink),
        None => (Vec::new(), Sink::Stdout, Sink::Stderr),
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let status = {
        let streams = native_stream(stdout_sink, &files, &mut out)
            .and_then(|stdout| Ok((stdout, native_stream(stderr_sink, &files, &mut err)?)));
        match streams {
            Ok((stdout, stderr)) => {
                let mut streams = super::foreground::Streams { stdout, stderr };
                match native {
                    NativeFileCommand::File(operation) => {
                        super::fs_command::run(operation, args, &context, &mut streams)
                    }
                    NativeFileCommand::RemoveTree => {
                        super::rmrf::run(name, args, &context, &mut streams)
                    }
                    NativeFileCommand::Sync => super::sync_command::run(args, &context, &mut streams),
                }
            }
            Err(error) => {
                writeln!(err, "xshi: {name}: {error}").ok();
                1
            }
        }
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    for (sink, bytes) in [(stdout_sink, out), (stderr_sink, err)] {
        match sink {
            Sink::Stdout => stdout.extend_from_slice(&bytes),
            Sink::Stderr => stderr.extend_from_slice(&bytes),
            Sink::File(_) => {}
        }
    }
    CommandOutput {
        status,
        stdout,
        stderr,
        process_status: Some(ProcessStatus::exited(status)),
        history_source: None,
        policy_refused: false,
    }
}

fn command_description(
    session: &Session,
    name: &str,
    verbose: bool,
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
) -> i32 {
    use io::Write as _;
    if builtin::is_refused_builtin(name) {
        if verbose { writeln!(stderr, "{name}: not found").ok(); }
        return 1;
    }
    let builtin = builtin::is_builtin(name) || is_builtin_name(name) || internal_command_name(name).is_some();
    if builtin {
        if verbose {
            writeln!(stdout, "{name} is a shell builtin").ok();
        } else {
            writeln!(stdout, "{name}").ok();
        }
        return 0;
    }
    let path_env = session
        .env
        .get(b"PATH".as_slice())
        .map_or(&[][..], Vec::as_slice);
    let found = if name.contains('/') {
        is_executable_file(&session.cwd.join(name)).then(|| PathBuf::from(name))
    } else {
        super::path::scan_path(name, path_env)
    };
    if let Some(found) = found {
        if verbose {
            writeln!(stdout, "{name} is {}", found.display()).ok();
        } else {
            writeln!(stdout, "{}", found.display()).ok();
        }
        return 0;
    }
    if verbose { writeln!(stderr, "{name}: not found").ok(); }
    1
}

fn is_builtin_name(name: &str) -> bool {
    session_builtin_name(name).is_some() || internal_command_name(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::{
        ChainOp, ProcessStatus, Session, ShellParser, ShellRedirectionKind, ShellToken, ShellWord,
        ShellWordPart, execute_line, is_xsh_source, lex_shell, plan_rejection, set_env_bytes,
        shell_status, validate_assignment_prefix,
    };
    use crate::xshi::interactive::denv::DenvState;
    use crate::xshi::interactive::history::History;
    use crate::xshi::interactive::shell::SimpleCommand;

    fn shell_word(text: &str) -> ShellWord {
        ShellWord {
            source_end: 0,
            parts: vec![ShellWordPart::Text {
                text: text.to_string(),
                expand: true,
                glob: true,
            }],
        }
    }

    #[test]
    fn lexes_shell_operators_and_redirections() {
        let tokens = lex_shell("FOO=bar echo hi |& wc -c 2>&1").unwrap();
        assert!(tokens.contains(&ShellToken::PipeErr));
        assert!(tokens.contains(&ShellToken::Redir(ShellRedirectionKind::StderrToStdout)));
    }

    #[test]
    fn lexes_arithmetic_expansion_distinct_from_command_substitution() {
        let tokens = lex_shell("echo $((1 + 2)) \"x$((3 * 4))\" $(printf ok)").unwrap();
        let ShellToken::Word(word) = &tokens[1] else {
            panic!("expected arithmetic word");
        };
        assert_eq!(
            word.parts,
            vec![ShellWordPart::ArithmeticExpansion {
                source: "1 + 2".to_string(),
                glob: true,
            }]
        );
        let ShellToken::Word(word) = &tokens[2] else {
            panic!("expected quoted arithmetic word");
        };
        assert_eq!(
            word.parts,
            vec![
                ShellWordPart::Text {
                    text: "x".to_string(),
                    expand: true,
                    glob: false,
                },
                ShellWordPart::ArithmeticExpansion {
                    source: "3 * 4".to_string(),
                    glob: false,
                },
            ]
        );
        let ShellToken::Word(word) = &tokens[3] else {
            panic!("expected command substitution word");
        };
        assert!(matches!(
            word.parts.as_slice(),
            [ShellWordPart::CommandSubstitution { source, glob: true }] if source == "printf ok"
        ));
    }

    #[test]
    fn command_wrappers_dispatch_builtins_and_external_programs() {
        let mut session = Session::for_test();
        session.capturing = true;
        for source in ["command echo okay", "command -p -- command echo okay", "command /bin/echo okay"] {
            let output = execute_line(&mut session, source);
            assert_eq!(output.status, 0, "{source}");
            assert_eq!(output.stdout, b"okay\n", "{source}");
            assert!(output.stderr.is_empty(), "{source}");
        }
    }

    #[test]
    fn command_descriptions_follow_option_order_and_reserved_policy() {
        let mut session = Session::for_test();
        for source in ["command", "command -p", "command --"] {
            assert_eq!(execute_line(&mut session, source).status, 0);
        }
        let output = execute_line(&mut session, "command -p -V -- exit");
        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"exit is a shell builtin\n");
        let output = execute_line(&mut session, "command -v eval");
        assert_eq!(output.status, 1);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }

    #[test]
    fn dynamic_refusal_precedes_target_redirections() {
        let mut session = Session::for_test();
        let temp = tempfile::tempdir().unwrap();
        session.cwd = temp.path().to_path_buf();
        let output = execute_line(&mut session, "set TARGET eval; command $TARGET echo forbidden > marker");
        assert_eq!(output.status, 2);
        assert!(output.policy_refused);
        assert_eq!(output.stderr, b"xshi: 1:25: eval: builtin is not available\n");
        assert!(!temp.path().join("marker").exists());
        let output = execute_line(&mut session, "set TARGET echo; $TARGET ordinary");
        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"ordinary\n");
    }

    #[test]
    fn dynamic_refusal_uses_the_quoted_command_span_after_repeated_unicode_text() {
        let mut session = Session::for_test();
        let source = "set TARGET eval; echo '更新 $TARGET'; \"$TARGET\" forbidden";
        let output = execute_line(&mut session, source);
        assert_eq!(output.status, 2);
        let end = source.rfind("\"$TARGET\"").unwrap() + "\"$TARGET\"".len();
        let column = source[..end].chars().count() + 1;
        assert_eq!(output.stderr, format!("xshi: 1:{column}: eval: builtin is not available\n").as_bytes());
    }

    #[test]
    fn native_handler_refusal_does_not_abort_the_substitution_caller() {
        let mut session = Session::for_test();
        for source in ["echo $(cp source target)", "echo $(command l)", "echo $(history reset)"] {
            let output = execute_line(&mut session, source);
            assert_eq!(output.status, 0, "{source}");
            assert_eq!(output.stdout, b"\n", "{source}");
            assert!(!output.policy_refused, "{source}");
        }
    }

    #[test]
    fn test_and_bracket_use_the_session_directory_without_path_lookup() {
        let mut session = Session::for_test();
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("present"), "data").unwrap();
        session.cwd = temp.path().to_path_buf();
        session.env.insert(b"PATH".to_vec(), Vec::new());
        for (source, status) in [("test -e present", 0), ("command test -e absent", 1), ("[ -f present ]", 0), ("[ present", 2), ("test", 1), ("test 1 -eq 1 -a ! -d absent", 0)] {
            assert_eq!(execute_line(&mut session, source).status, status, "{source}");
        }
    }

    #[test]
    fn printf_keeps_unknown_escapes_and_decodes_zero_prefixed_octal() {
        let mut session = Session::for_test();
        let output = execute_line(&mut session, r"printf '\200\0377\n'");
        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"\\200\xff\n");
        assert!(output.stderr.is_empty());
        let output = execute_line(&mut session, r"printf '[%5.2s][%04d][%b]' unicode 7 'a\nb'");
        assert_eq!(output.stdout, b"[   un][0007][a\nb]");
        let output = execute_line(&mut session, r"USER=$(printf '\200')");
        assert_eq!(output.status, 0);
        assert_eq!(session.var(b"USER"), Some(&b"\\200"[..]));
    }

    #[test]
    fn printf_prints_numbers_as_other_shells_do() {
        let mut session = Session::for_test();
        for (source, stdout, status) in [
            (r"printf '%.2f|%8.3f|%-7.1f|%e|%g\n' 3.14159 2.5 1 1500 0.5", "3.14|   2.500|1.0    |1.500000e+03|0.5\n", 0),
            (r"printf '%+d|% d|%.3d|%05d|%-4d|\n' 5 5 5 -5 5", "+5| 5|005|-0005|5   |\n", 0),
            (r"printf '%x|%X|%#x|%o|%u\n' 255 255 255 8 -1", "ff|FF|0xff|10|18446744073709551615\n", 0),
            (r#"printf '%d|%d|%d|%d\n' 0x1F 010 +3 "'A""#, "31|8|3|65\n", 0),
            (r"printf '%*d|%-*d|%.*f\n' 4 7 4 7 1 2.55", "   7|7   |2.5\n", 0),
            (r"printf '%3c|%-3c|%%\n' abc x", "  a|x  |%\n", 0),
            (r"printf '%d|%d\n' 12x", "12|0\n", 1),
            (r"printf '%f\n' 1.5x", "1.500000\n", 1),
            (r"printf '%d|%s\n'", "0|\n", 0),
            (r"printf 'a%q' x", "a", 1),
            (r"printf 'a%'", "a%", 0),
            (r"printf 'a%5'", "a", 1),
            (r"printf -- '--%s--' x", "--x--", 0),
            (r"printf '%d\n' 99999999999999999999", "9223372036854775807\n", 1),
            (r"printf '\e[1m\x41\n'", "\x1b[1mA\n", 0),
            (r"printf '%b|%b' 'a\0101' 'b\cc' d", "aA|b", 0),
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!((String::from_utf8_lossy(&output.stdout).as_ref(), output.status), (stdout, status), "{source}");
            assert_eq!(output.stderr.is_empty(), status == 0, "{source}");
        }
    }

    #[test]
    fn printf_refuses_a_field_that_would_fill_the_memory() {
        let mut session = Session::for_test();
        for source in [
            "printf 'a%99999999999s' x",
            "printf 'a%-2147483647d' 5",
            "printf 'a%99999999999999999999s' x",
            "printf 'a%*d' 99999999999 5",
            "printf 'a%*s' -99999999999 x",
            "printf 'a%*b' 99999999999999999999 x",
            "printf 'a%.99999999999d' 5",
            "printf 'a%.*f' 99999999999 5",
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!((output.stdout.as_slice(), output.status), (b"a".as_slice(), 1), "{source}");
            assert!(String::from_utf8_lossy(&output.stderr).contains("Result too large"), "{source}");
        }
        for (source, length) in [("printf %5000000s x", 5_000_000), ("printf %.99999999999s ab", 2), ("printf '%.*f' -1 2.5", 8)] {
            let output = execute_line(&mut session, source);
            assert_eq!((output.stdout.len(), output.status), (length, 0), "{source}");
        }
        assert_eq!(execute_line(&mut session, "printf '%*d' abc 5").status, 1);
    }

    #[test]
    fn echo_takes_joined_flags_and_decodes_escapes() {
        let mut session = Session::for_test();
        for (source, stdout) in [
            (r"echo -ne '\033[1mbold\e[0m'", "\x1b[1mbold\x1b[0m"),
            (r"echo -en 'a\tb'", "a\tb"),
            (r"echo -e '\x41\0102 \q a\cb'", "AB \\q a"),
            (r"echo -nE 'a\tb'", "a\\tb"),
            ("echo -nx a", "-nx a\n"),
            ("echo - a", "- a\n"),
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{source}");
        }
    }

    #[test]
    fn a_backslash_between_double_quotes_stays_before_an_ordinary_character() {
        let mut session = Session::for_test();
        set_env_bytes(&mut session.env, b"N", b"5");
        for (source, stdout) in [
            (r#"echo "a\nb \d+ C:\new \.""#, "a\\nb \\d+ C:\\new \\.\n"),
            (r#"echo "\$N \"q\" \\ \`x\` $N""#, "$N \"q\" \\ `x` 5\n"),
            ("echo \"one \\\ntwo\"", "one two\n"),
            (r#"printf "%s-%d\n" a 5"#, "a-5\n"),
            (r#"echo "$(echo "a\.b" "\$N")""#, "a\\.b $N\n"),
            (r"echo `echo 'a\.b' \$N`", "a\\.b 5\n"),
            (r#"echo "`echo \"a  b\"`""#, "a  b\n"),
            (r"echo a\nb", "anb\n"),
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{source}");
        }
    }

    #[test]
    fn a_leading_negation_covers_the_first_pipeline_of_a_list() {
        let mut session = Session::for_test();
        for (source, stdout, status) in [
            ("! true; echo $?", "1\n", 0),
            ("! false; echo $?", "0\n", 0),
            ("! true && echo no", "", 1),
            ("! false && echo yes", "yes\n", 0),
            ("! true || echo yes", "yes\n", 0),
            ("! false | true; echo $?", "1\n", 0),
            ("true; ! true", "", 1),
            ("! true", "", 1),
            ("! false", "", 0),
            ("! $NOTHING true; echo $?", "1\n", 0),
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!((String::from_utf8_lossy(&output.stdout).as_ref(), output.status), (stdout, status), "{source}");
        }
    }

    #[test]
    fn expands_shell_arithmetic() {
        let mut session = Session::for_test();
        set_env_bytes(&mut session.env, b"N", b"5");
        let output = execute_line(&mut session, "RESULT=$((1 + 2 * N))");
        assert_eq!(output.status, 0);
        assert_eq!(session.var(b"RESULT"), Some(&b"11"[..]));
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    }

    #[test]
    fn arithmetic_compares_shifts_and_chooses() {
        let mut session = Session::for_test();
        set_env_bytes(&mut session.env, b"N", b"5");
        set_env_bytes(&mut session.env, b"HEX", b"0x1F");
        set_env_bytes(&mut session.env, b"MONTH", b"08");
        for (expression, value) in [
            ("1 << 20", "1048576"), ("-8 >> 1", "-4"), ("2 ** 10", "1024"), ("2 ** 3 ** 2", "512"), ("-2 ** 2", "4"),
            ("5 & 3 | 8", "9"), ("6 ^ 3", "5"), ("~0", "-1"), ("1 + 1 == 2", "1"), ("N != 5", "0"), ("N > 4 && N <= 5", "1"),
            ("0 || 0", "0"), ("N > 9 ? 1 : N > 4 ? 2 : 3", "2"), ("0 && 1 / 0", "0"), ("1 || 1 / 0", "1"), ("1 ? 7 : 1 % 0", "7"),
            ("0x1f + 010", "39"), ("HEX", "31"), ("MONTH + 1", "9"), ("10 - 2 * 3 - 1", "3"), ("!N", "0"), ("7 % 4 * 2", "6"),
        ] {
            let output = execute_line(&mut session, &format!("echo $(({expression}))"));
            assert_eq!(String::from_utf8_lossy(&output.stdout), format!("{value}\n"), "{expression}");
        }
        for expression in ["1 / 0", "1 << 64", "2 ** -1", "2 ** 63", "08", "0x", "1 +", "1 ? 2", "N = 3", "3x"] {
            let output = execute_line(&mut session, &format!("echo $(({expression}))"));
            assert_eq!(output.status, 2, "{expression}");
        }
    }

    #[test]
    fn a_line_of_redirections_alone_opens_its_files() {
        let mut session = Session::for_test();
        let temp = tempfile::tempdir().unwrap();
        session.cwd = temp.path().to_path_buf();
        std::fs::write(temp.path().join("log"), "old\n").unwrap();
        for (source, status, new, log) in [
            (">> log", 0, None, "old\n"),
            ("> new", 0, Some(""), "old\n"),
            ("> log", 0, Some(""), ""),
            ("> missing/file", 2, Some(""), ""),
        ] {
            assert_eq!(execute_line(&mut session, source).status, status, "{source}");
            assert_eq!(std::fs::read_to_string(temp.path().join("new")).ok().as_deref(), new, "{source}");
            assert_eq!(std::fs::read_to_string(temp.path().join("log")).unwrap(), log, "{source}");
        }
    }

    #[test]
    fn repeated_shell_runs_accept_dynamic_environment_names() {
        let mut session = Session::for_test();
        let true_path = if cfg!(target_os = "macos") {
            "/usr/bin/true"
        } else {
            "/bin/true"
        };

        for index in 0..8 {
            let output = execute_line(
                &mut session,
                &format!("DYNAMIC_SESSION_{index}=ok {true_path}"),
            );
            assert_eq!(output.status, 0);
        }
    }

    #[test]
    fn submitted_xsh_sources_prepare_embedded_calls_after_failures_in_one_session() {
        let mut session = Session::for_test();
        for source in [
            "print shlex.quote(\"a b\")",
            "print bytes.human(4096)",
            "print tui.left_pad(\"x\", 4)",
            "print hash.parse_check_line(\"aa  b\")?.hex",
        ] {
            let output = execute_line(&mut session, source);
            assert_eq!(output.status, 0, "{source}: {:?}", output.stderr);
            assert!(!output.stdout.is_empty(), "{source}");
        }

        assert_eq!(
            execute_line(&mut session, "let submission_only = 7").status,
            0
        );

        for (source, diagnostic) in [
            ("print (", true),
            ("let value = submission_only", true),
            ("abort(9)", false),
        ] {
            let output = execute_line(&mut session, source);
            assert_ne!(output.status, 0, "{source}");
            if diagnostic {
                assert!(!output.stderr.is_empty(), "{source}");
            }

            let recovered = execute_line(&mut session, "print shlex.quote(\"after failure\")");
            assert_eq!(recovered.status, 0, "{source}: {:?}", recovered.stderr);
            assert_eq!(recovered.stdout, b"'after failure'\n");
        }

        assert_eq!(execute_line(&mut session, "true").status, 0);
        let after_shell = execute_line(&mut session, "print bytes.human(4096)");
        assert_eq!(after_shell.status, 0, "{:?}", after_shell.stderr);
    }

    #[test]
    fn parses_chains() {
        let line = ShellParser::new("false || echo ok; true")
            .parse_line()
            .unwrap();
        assert_eq!(line.chains.len(), 3);
        assert_eq!(line.chains[1].op, ChainOp::Or);
        assert_eq!(line.chains[2].op, ChainOp::Sequence);
    }

    #[test]
    fn comments_and_combined_redirections_lex() {
        // A comment runs to the end of the line and is not part of a word.
        let tokens = lex_shell("echo hi # later").unwrap();
        assert_eq!(tokens.len(), 2);
        assert_eq!(lex_shell("echo a#b").unwrap().len(), 2);
        assert_eq!(lex_shell("# only a comment").unwrap().len(), 0);
        // `&>` and `&>>` send both output streams to a file.
        assert!(matches!(
            lex_shell("echo hi &> out").unwrap().as_slice(),
            [_, _, ShellToken::Redir(ShellRedirectionKind::BothWrite), _]
        ));
        assert!(matches!(
            lex_shell("echo hi &>> out").unwrap().as_slice(),
            [_, _, ShellToken::Redir(ShellRedirectionKind::BothAppend), _]
        ));
    }

    #[test]
    fn fd_duplication_carries_its_own_target() {
        let line = ShellParser::new("cat missing 2>&1 | wc")
            .parse_line()
            .unwrap();
        let command = &line.chains[0].pipeline.commands[0];
        assert_eq!(command.words.len(), 2);
        assert_eq!(command.redirections.len(), 1);
        assert_eq!(
            command.redirections[0].kind,
            ShellRedirectionKind::StderrToStdout
        );
    }

    #[test]
    fn ish_refused_syntax_is_rejected_before_running() {
        for (line, message) in [
            ("sleep 1 &", "background jobs (`&`) are not supported"),
            ("sleep 1 & echo ran", "background jobs (`&`) are not supported"),
            ("if true; then echo ran; fi", "if commands are not supported"),
            ("for i in a; do echo ran; done", "for commands are not supported"),
            ("while false; do :; done", "while commands are not supported"),
            ("until false; do :; done", "until commands are not supported"),
            ("case x in x) :;; esac", "case commands are not supported"),
            ("f() { echo ran; }", "function definitions are not supported"),
            ("eval echo ran", "`eval` is not supported"),
            ("exec echo ran", "`exec` is not supported"),
            ("source /dev/null", "`source` is not supported"),
            ("trap ignored TERM", "`trap` is not supported"),
            ("echo ${HOME:-ran}", "parameter operators are not supported"),
            ("echo ${#HOME}", "parameter operators are not supported"),
            ("echo ${HOME%x}", "parameter operators are not supported"),
            ("echo $(( ${HOME:-1} ))", "parameter operators are not supported"),
            ("echo \"${HOME:-ran}\"", "parameter operators are not supported"),
            ("echo $(eval ran)", "`eval` is not supported"),
            ("echo `eval ran`", "`eval` is not supported"),
            ("z nothing; echo ran", "must be the only command on its line"),
            ("command exit", "must be the only command on its line"),
        ] {
            let rejection = plan_rejection(line).unwrap_or_else(|| panic!("{line} was accepted"));
            assert!(
                rejection.contains(message),
                "{line}: {rejection} did not contain {message}"
            );
        }

        for line in [
            "echo ${HOME}",
            "echo '${HOME:-literal}'",
            "echo \\${HOME:-literal}",
            "echo ok${HOME}; echo fine",
            "sleep 1 && echo fine",
        ] {
            assert_eq!(plan_rejection(line), None, "{line}");
        }
    }

    #[test]
    fn xsh_control_starts_are_not_shell_compound_commands() {
        assert!(is_xsh_source("if true { print 1 }"));
        assert!(is_xsh_source("for x in [1] { print x }"));
        assert!(is_xsh_source("while false { print 1 }"));
        assert!(!is_xsh_source("if true; then echo x; fi"));
        assert!(!is_xsh_source("for i in a; do echo $i; done"));
        assert!(!is_xsh_source("while false; do :; done"));

        let mut session = Session::for_test();
        let output = execute_line(&mut session, "if true { print 1 }");
        assert_eq!(output.status, 0, "{:?}", output.stderr);
        assert_eq!(output.stdout, b"1\n");
    }

    #[test]
    fn aliases_expand_before_builtin_dispatch() {
        let mut session = Session::for_test();
        let w = execute_line(&mut session, "w fg");
        assert_eq!(w.status, 0);
        assert!(String::from_utf8(w.stdout).unwrap().contains("fg: builtin"));

        session.aliases.set(
            "fg".to_string(),
            vec!["echo".to_string(), "alias".to_string()],
        );

        let fg = execute_line(&mut session, "fg");
        assert_eq!(fg.status, 0);
        assert_eq!(String::from_utf8(fg.stdout).unwrap(), "alias\n");
    }

    #[test]
    fn rejects_invalid_leading_env_assignment() {
        let command = SimpleCommand {
            words: vec![shell_word("BAD-NAME=value"), shell_word("echo")],
            redirections: Vec::new(),
        };
        assert!(validate_assignment_prefix(&command).is_err());

        let command = SimpleCommand {
            words: vec![shell_word("echo"), shell_word("BAD-NAME=value")],
            redirections: Vec::new(),
        };
        assert!(validate_assignment_prefix(&command).is_ok());
    }

    #[test]
    fn bool_classification_keeps_commands_and_expressions_distinct() {
        assert!(!is_xsh_source("false"));
        assert!(!is_xsh_source("true && echo ok"));
        assert!(is_xsh_source("false or true"));
        assert!(is_xsh_source("true == false"));
    }

    #[test]
    fn module_classification_does_not_capture_paths_with_dots() {
        assert!(is_xsh_source("fs.write /tmp/x \"ok\""));
        assert!(!is_xsh_source(
            "/src/target/repo/.work/muon-0.5.0/build/tool --flag"
        ));
        assert!(!is_xsh_source("./tool.with.dot --flag"));
    }

    #[test]
    fn shell_guidance_shims_do_not_shadow_xsh_list_expressions() {
        let mut session = Session::for_test();

        // The XSH checker, not a `[` shell shim, judges the line: a bare list
        // is a discarded value there.
        let list = execute_line(&mut session, "[1, 2]");
        assert_eq!(list.status, 2);
        assert!(
            String::from_utf8_lossy(&list.stderr).contains("check.ignored-result"),
            "{}",
            String::from_utf8_lossy(&list.stderr)
        );
    }

    #[test]
    fn maps_exec_statuses_to_shell_codes() {
        let mut status = ProcessStatus::from_segments(vec![xsh::process::ProcessSegmentStatus {
            index: 0,
            target: b"missing".to_vec(),
            pid: None,
            success: false,
            kind: xsh::process::ProcessSegmentStatusKind::Exec,
            code: None,
            error_kind: Some("not-found".to_string()),
            error_message: Some("executable not found".to_string()),
            errno: None,
            usage: None,
        }]);
        assert_eq!(shell_status(&status), 127);
        status.segments[0].error_kind = Some("permission-denied".to_string());
        assert_eq!(shell_status(&status), 126);
    }
}
