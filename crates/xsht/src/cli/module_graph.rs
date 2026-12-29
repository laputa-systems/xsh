use crate::xsht::cli::{CliOutput, text_bytes};
use xsh::frontend::load::{ModuleGraph, resolve_module_graph};

/// A change in the meaning of a field changes this number.
const SCHEMA_VERSION: u32 = 1;

#[derive(deser::Serialize)]
struct Report {
    schema_version: u32,
    runtime_revision: Option<&'static str>,
    #[deser(flatten)]
    graph: ModuleGraph,
}

pub fn module_graph(root: &str, entries: &[String]) -> CliOutput {
    let encoded = resolve_module_graph(root.as_ref(), entries).and_then(|graph| {
        let report = Report { schema_version: SCHEMA_VERSION, runtime_revision: xsh::version::source_revision(), graph };
        deser_json::to_string(&report).map_err(|error| format!("cannot encode the graph: {error}\n"))
    });
    let (status, stdout, stderr) = match encoded {
        Ok(encoded) => (0, format!("{encoded}\n"), String::new()),
        Err(message) => (2, String::new(), format!("xsht module-graph: {message}")),
    };
    CliOutput { status, stdout: text_bytes(stdout), stderr: text_bytes(stderr), trace_text: String::new(), syscall_summary: None }
}
