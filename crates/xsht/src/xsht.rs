#[path = "api.rs"]
pub mod api;
#[path = "app.rs"]
pub mod app;
#[path = "cli/mod.rs"]
pub mod cli;
#[path = "commands.rs"]
pub(crate) mod commands;
#[path = "config.rs"]
pub(crate) mod config;
#[path = "edit.rs"]
pub(crate) mod edit;
#[path = "export_analysis.rs"]
pub(crate) mod export_analysis;
#[path = "format.rs"]
pub mod format;
#[path = "grep.rs"]
pub mod grep;
#[path = "guide.rs"]
pub(crate) mod guide;
#[path = "help.rs"]
pub(crate) mod help;
#[path = "help_text.rs"]
pub(crate) mod help_text;
#[path = "lint.rs"]
pub mod lint;
#[path = "table.rs"]
pub(crate) mod table;
#[cfg(feature = "native-tests")]
#[path = "xsht/test.rs"]
pub(crate) mod test;
#[path = "trace.rs"]
pub mod trace;
#[cfg(not(feature = "native-tests"))]
pub(crate) mod test {
    use crate::xsht::cli::CliOutput;

    #[allow(dead_code)]
    #[derive(Clone, Debug)]
    pub(crate) struct TestOptions {
        pub(crate) filters: Vec<String>,
        pub(crate) list: bool,
        pub(crate) list_json: bool,
        pub(crate) exact: bool,
        pub(crate) exact_ids: Vec<String>,
        pub(crate) record_impact: Option<std::path::PathBuf>,
        pub(crate) affected: Option<std::path::PathBuf>,
        pub(crate) affected_since: Option<String>,
        pub(crate) shadow: bool,
        pub(crate) explain: bool,
        pub(crate) impact_json: Option<std::path::PathBuf>,
        pub(crate) isolate_files: bool,
        pub(crate) worker_directory: Option<std::path::PathBuf>,
        pub(crate) exact_ids_file: Option<std::path::PathBuf>,
        pub(crate) events_jsonl: Option<std::path::PathBuf>,
        pub(crate) progress: bool,
        pub(crate) nocapture: bool,
        pub(crate) fail_fast: bool,
        pub(crate) keep_temp: bool,
        pub(crate) jobs: Option<usize>,
        pub(crate) timeout: Option<std::time::Duration>,
        pub(crate) coverage: bool,
        pub(crate) api: bool,
        pub(crate) coverage_json_out: Option<String>,
        pub(crate) force_frames: bool,
    }

    pub(crate) fn test_scripts(_: TestOptions) -> CliOutput {
        CliOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: b"xsht test requires a build with the native-tests feature\n".to_vec(),
            trace_text: String::new(),
            syscall_summary: None,
        }
    }
}

#[cfg(test)]
#[path = "path_method_lowering_tests.rs"]
mod path_method_lowering_tests;
