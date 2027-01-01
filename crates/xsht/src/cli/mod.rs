
use crate::xsht::trace::SyscallSummary;
use xsh::execution::script::ScriptOutput;
use xsh::process::cancellation_requested_signal;

/// Result contract shared by `xsht::cli` command adapters.
#[derive(Clone, Debug)]
pub struct CliOutput {
    pub status: u8,
    pub stdout: Vec<u8>,
    /// Script's own stderr (no trace text).
    pub stderr: Vec<u8>,
    /// Rendered trace output (XSH trace + syscall summary). Empty when no trace was requested
    /// or when a trace_file was specified.
    pub trace_text: String,
    /// Structured syscall summary returned to callers that need per-syscall counts.
    #[allow(dead_code)]
    pub syscall_summary: Option<SyscallSummary>,
}

impl From<ScriptOutput> for CliOutput {
    fn from(output: ScriptOutput) -> Self {
        Self {
            status: output.status,
            stdout: output.stdout,
            stderr: output.stderr,
            trace_text: String::new(),
            syscall_summary: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceOptions {
    pub script: String,
    pub args: Vec<String>,
    pub raw: bool,
    pub format: TraceFormat,
    pub file: Option<String>,
    pub syscalls: bool,
    pub top_syscalls: usize,
    pub limit: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceFormat {
    Text,
    Jsonl,
    Flamegraph,
}

fn text_bytes(text: impl Into<String>) -> Vec<u8> {
    text.into().into_bytes()
}

fn push_text(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(text.as_bytes());
}

pub fn cancellation_output() -> Option<CliOutput> {
    let signal = cancellation_requested_signal()?;
    Some(CliOutput {
        status: cancellation_status(signal),
        stdout: Vec::new(),
        stderr: text_bytes(format!(
            "xsht: interrupted by {}\n",
            cancellation_signal_name(signal)
        )),
        trace_text: String::new(),
        syscall_summary: None,
    })
}

fn cancellation_status(signal: i32) -> u8 {
    (128 + signal).clamp(1, 255) as u8
}

fn cancellation_signal_name(signal: i32) -> String {
    match signal {
        libc::SIGINT => "SIGINT".to_string(),
        libc::SIGTERM => "SIGTERM".to_string(),
        _ => format!("signal {signal}"),
    }
}

mod api;
mod check;
mod coverage;
mod desugar;
mod files;
mod fmt;
mod grep;
mod highlight;
mod lint;
mod module_graph;
mod refactor;
mod profile;
mod surface;
#[cfg(feature = "native-tests")]
pub(crate) use {profile::sha256_reader, surface::{import_closure, lexical_normalize}};
mod syntax_tree;
mod timing;
mod trace;

// Recursive schema checking and lowering need more stack than the platform's
// small default worker stack. Each frontend worker reserves a fixed bound.
pub(crate) const FRONTEND_WORKER_STACK_BYTES: usize = 16 * 1024 * 1024;

pub use api::api_command;
pub use check::{
    AnnotationPolicy, AnnotationSelection, CheckFormat, check_paths_timed, compare_paths_timed,
};
pub use coverage::CoverageCollector;
pub use desugar::desugar_script;
pub use files::{
    CONFIG_FILE_NAME, CoverageConfig, DeadCodeConfig, FormatConfig, XshConfig, load_config,
};
pub(crate) use files::{
    ConfigCache, DiscoveryFor, collect_xsh_files, discover_scripts, is_path_excluded,
    nearest_config_for_file, repository_root,
};
pub use fmt::format_files;
pub use grep::grep_scripts;
pub use highlight::highlight_script;
pub use lint::{lint_files, lint_files_timed};
pub(crate) use lint::lint_files_selected_timed;
pub use module_graph::module_graph;
pub use refactor::refactor_scripts;
pub use profile::{ProfileMode, ProfileOptions, profile_script};
pub use surface::surface_command;
pub use syntax_tree::ast_script;
pub(crate) use syntax_tree::query_syntax;
pub use timing::StageTimings;
pub use trace::trace_script;
