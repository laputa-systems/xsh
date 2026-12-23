mod compare;
pub use compare::compare_paths_timed;

use crate::xsht::cli::timing::{Stage, StageTimings};
use crate::xsht::cli::{
    CliOutput, ConfigCache, DiscoveryFor, cancellation_output, discover_scripts,
    load_config, text_bytes,
};
use crate::xsht::config::config_for_file;
use crate::xsht::format::Formatter;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use xsh::diagnostic::{Diagnostic, DiagnosticCode, DiagnosticRenderer, LabelStyle};
use xsh::execution::evaluator::Evaluator;
use xsh::frontend::check::{
    AnnotationFact, AnnotationFactKind, CheckOptions, CheckOutput, CheckSession, Checker,
};
use xsh::frontend::load as loader;
use xsh::frontend::source::{SourceId, SourceMap};
use xsh::frontend::syntax::arena::{ArenaProgram, ArenaRange, ArenaStmtKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnnotationPolicy {
    params: bool,
    returns: bool,
    exports: bool,
    locals: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnnotationSelection {
    Configured,
    Policy(AnnotationPolicy),
}

impl AnnotationPolicy {
    pub(crate) fn annotates_returns(self) -> bool {
        self.returns
    }

    pub fn defaults() -> Self {
        Self {
            params: true,
            returns: true,
            exports: true,
            locals: false,
        }
    }

    pub fn signatures() -> Self {
        Self {
            params: true,
            returns: true,
            exports: false,
            locals: false,
        }
    }

    pub fn with_locals() -> Self {
        Self {
            locals: true,
            ..Self::defaults()
        }
    }

    pub fn all() -> Self {
        Self {
            params: true,
            returns: true,
            exports: true,
            locals: true,
        }
    }

    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut policy = Self {
            params: false,
            returns: false,
            exports: false,
            locals: false,
        };
        for name in names {
            match name.trim() {
                "" => {}
                "default" | "defaults" => policy = Self::defaults(),
                "signature" | "signatures" => policy = Self::signatures(),
                "all" => policy = Self::all(),
                "none" => {
                    policy = Self {
                        params: false,
                        returns: false,
                        exports: false,
                        locals: false,
                    };
                }
                "params" | "parameters" => policy.params = true,
                "returns" | "return" => policy.returns = true,
                "exports" | "exported" => policy.exports = true,
                "locals" | "local-bindings" => policy.locals = true,
                other => {
                    return Err(format!(
                        "unknown annotation class '{other}' (expected params, returns, exports, locals, default, signatures, all, or none)"
                    ));
                }
            }
        }
        Ok(policy)
    }

    pub fn from_arg(value: &str) -> Result<Self, String> {
        if value == "locals" {
            return Ok(Self::with_locals());
        }
        Self::from_names(value.split(','))
    }
}

/// How `xsht check` writes the diagnostics it finds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckFormat {
    /// Rendered for a reader, on stderr.
    Text,
    /// One JSON object per diagnostic per line, on stdout; see
    /// [`Diagnostic::to_json_line`].
    Json,
}

/// `xsht check` over files or directories, recording stage times in `timings`.
pub fn check_paths_timed(
    paths: &[String],
    annotation_selection: Option<AnnotationSelection>,
    summary: bool,
    format: CheckFormat,
    timings: &StageTimings,
) -> CliOutput {
    if let Some(output) = cancellation_output() {
        return output;
    }

    let discover_started = Instant::now();

    let config = match load_config() {
        Ok(config) => config,
        Err(message) => {
            return CliOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xsht: {message}\n")),
                trace_text: String::new(),
                syscall_summary: None,
            };
        }
    };
    let mut files = match discover_scripts(
        paths,
        &config,
        &ConfigCache::default(),
        DiscoveryFor::Scripts,
    ) {
        Ok(files) => files,
        Err(message) => {
            if let Some(output) = cancellation_output() {
                return output;
            }
            return CliOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: text_bytes(format!("xsht: {message}\n")),
                trace_text: String::new(),
                syscall_summary: None,
            };
        }
    };
    let mut summary_counts = CheckSummary::default();
    let mut status = 0;
    let mut stderr = String::new();
    let mut checked_files: rustc_hash::FxHashSet<String> = rustc_hash::FxHashSet::default();
    files.retain(|file| {
        let canonical = file
            .canonicalize()
            .unwrap_or_else(|_| file.clone())
            .to_string_lossy()
            .into_owned();
        checked_files.insert(canonical)
    });
    timings.record(Stage::Discover, discover_started.elapsed());

    let shared_workspace = if annotation_selection.is_none() {
        let load_started = Instant::now();
        let workspace = load_check_workspace(&files);
        timings.record(Stage::Load, load_started.elapsed());
        if let Some(output) = cancellation_output() {
            return output;
        }
        workspace
    } else {
        None
    };
    let skipped = if annotation_selection.is_none()
        && let Some(workspace) = shared_workspace.as_ref()
    {
        skipped_roots(&files, workspace)
    } else {
        vec![false; files.len()]
    };
    let work_indices = (0..files.len())
        .filter(|&index| !skipped[index])
        .collect::<Vec<_>>();
    // Annotation rewrites files that later entries import, so each entry must
    // finish before the next one loads.
    let worker_count = if annotation_selection.is_some() {
        1
    } else {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
            .min(work_indices.len().max(1))
    };
    let next_file = AtomicUsize::new(0);
    let mut reports = std::thread::scope(|scope| {
        let (report_tx, report_rx) = crossbeam_channel::unbounded();
        for _ in 0..worker_count {
            let report_tx = report_tx.clone();
            let (files, work_indices, next_file) = (&files, &work_indices, &next_file);
            let shared_workspace = shared_workspace.as_ref();
            std::thread::Builder::new()
                .name("xsht-check".to_string())
                .stack_size(super::FRONTEND_WORKER_STACK_BYTES)
                .spawn_scoped(scope, move || {
                    loop {
                        if cancellation_output().is_some() {
                            break;
                        }
                        let work_index = next_file.fetch_add(1, Ordering::Relaxed);
                        let Some(&file_index) = work_indices.get(work_index) else {
                            break;
                        };
                        let file = &files[file_index];
                        let report = check_entry(
                            &file.to_string_lossy(),
                            annotation_selection,
                            timings,
                            shared_workspace,
                        );
                        if report_tx.send((file_index, report)).is_err() {
                            break;
                        }
                    }
                })
                .expect("spawn checker worker");
        }
        drop(report_tx);
        report_rx.iter().collect::<Vec<_>>()
    });
    if let Some(output) = cancellation_output() {
        return output;
    }
    assert_eq!(reports.len(), work_indices.len(), "checker worker panicked");
    if skipped.iter().any(|&skipped| skipped)
        && reports.iter().any(|(_, report)| report_has_diagnostics(report))
    {
        let workspace = shared_workspace.as_ref();
        for file_index in 0..files.len() {
            if !skipped[file_index] {
                continue;
            }
            if let Some(output) = cancellation_output() {
                return output;
            }
            let file = &files[file_index];
            let report = check_entry(
                &file.to_string_lossy(),
                annotation_selection,
                timings,
                workspace,
            );
            reports.push((file_index, report));
        }
    }

    // Entries are checked in any order and reported in file order, so the
    // output and the cross-file deduplication never depend on scheduling.
    reports.sort_unstable_by_key(|(file_index, _)| *file_index);
    let mut seen_diagnostics: rustc_hash::FxHashSet<String> = rustc_hash::FxHashSet::default();
    let mut stdout = String::new();
    let mut write_new_diagnostics =
        |stderr: &mut String, diagnostics: &[Diagnostic], sources: &SourceMap| {
            let new_diags: Vec<_> = diagnostics
                .iter()
                .filter(|d| seen_diagnostics.insert(diagnostic_key(d, sources)))
                .cloned()
                .collect();
            if !new_diags.is_empty() {
                match format {
                    CheckFormat::Text => stderr.push_str(&DiagnosticRenderer::new().render(&new_diags, sources)),
                    CheckFormat::Json => {
                        for diagnostic in &new_diags {
                            stdout.push_str(&diagnostic.to_json_line(sources));
                            stdout.push('\n');
                        }
                    }
                }
                summary_counts.observe_diagnostics(&new_diags, sources);
            }
        };
    for (_, report) in &reports {
        for part in &report.output {
            match part {
                EntryOutput::Text(text) => stderr.push_str(text),
                EntryOutput::Diagnostics(diagnostics) => {
                    write_new_diagnostics(&mut stderr, diagnostics, &report.sources);
                }
            }
        }
        if let Some(entry_status) = report.status {
            status = entry_status;
        }
    }
    for (_, report) in &reports {
        if !report.lowering_diagnostics.is_empty() {
            write_new_diagnostics(&mut stderr, &report.lowering_diagnostics, &report.sources);
            status = 2;
        }
    }

    if summary {
        summary_counts.write_to(&mut stderr);
    }
    timings.set_files(checked_files.len());

    CliOutput {
        status,
        stdout: text_bytes(stdout),
        stderr: text_bytes(stderr),
        trace_text: String::new(),
        syscall_summary: None,
    }
}

/// One part of an entry's stderr, in the order the entry produced it.
enum EntryOutput {
    Text(String),
    /// Rendered unless an earlier entry already reported the same diagnostic.
    Diagnostics(Vec<Diagnostic>),
}

struct CheckWorkspace {
    sources: Arc<SourceMap>,
    program: Arc<xsh::frontend::syntax::arena::ArenaProgram>,
    session: CheckSession,
    entries: rustc_hash::FxHashMap<String, loader::LoadedArenaEntry>,
}

fn canonical_path(path: &std::path::Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn entry_imports(files: &[std::path::PathBuf], workspace: &CheckWorkspace) -> Vec<rustc_hash::FxHashSet<usize>> {
    let program = workspace.program.as_ref();
    let file_indices = files
        .iter()
        .enumerate()
        .map(|(index, file)| (canonical_path(file), index))
        .collect::<rustc_hash::FxHashMap<_, _>>();
    let mut imports = vec![rustc_hash::FxHashSet::default(); files.len()];
    for (index, file) in files.iter().enumerate() {
        let path = file.to_string_lossy();
        let Some(entry) = workspace.entries.get(path.as_ref()) else {
            continue;
        };
        if !entry.diagnostics.is_empty() {
            continue;
        }
        let entry_path = canonical_path(file);
        let mut pending = Vec::new();
        let mut visited = rustc_hash::FxHashSet::default();
        for statement in program.arena.stmt_ids(entry.statements) {
            if let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement)
                && let Some(key) = program.arena.use_stmt(use_id).resolved.as_ref()
            {
                pending.push(Arc::clone(key));
            }
        }
        while let Some(key) = pending.pop() {
            if !visited.insert(Arc::clone(&key)) {
                continue;
            }
            for module in program
                .modules
                .iter()
                .filter(|module| module.key.as_str() == key.as_ref())
            {
                if let Some(source) = workspace.sources.get(module.source_id) {
                    let path = canonical_path(std::path::Path::new(source.name()));
                    if path != entry_path
                        && let Some(&imported) = file_indices.get(&path)
                    {
                        imports[index].insert(imported);
                    }
                }
                for statement in program.module_statements(module) {
                    if let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement)
                        && let Some(next) = program.arena.use_stmt(use_id).resolved.as_ref()
                    {
                        pending.push(Arc::clone(next));
                    }
                }
            }
        }
    }
    imports
}

fn skipped_roots(files: &[std::path::PathBuf], workspace: &CheckWorkspace) -> Vec<bool> {
    let imports = entry_imports(files, workspace);
    let standard_records = xsh::frontend::check::record_schemas();
    let mut valid = vec![false; files.len()];
    let mut candidate = vec![false; files.len()];
    let mut kept = vec![false; files.len()];
    for (index, file) in files.iter().enumerate() {
        let path = file.to_string_lossy();
        let Some(entry) = workspace.entries.get(path.as_ref()) else {
            kept[index] = true;
            continue;
        };
        if !entry.diagnostics.is_empty() {
            kept[index] = true;
            continue;
        }
        valid[index] = true;
        let source = workspace
            .sources
            .get(entry.source_id)
            .map(|source| source.text())
            .unwrap_or("");
        if defines_entry(workspace.program.as_ref(), entry.statements, &standard_records)
            || !xsh::frontend::syntax::grouping::grouping_diagnostics_in_range(
                workspace.program.as_ref(),
                entry.statements,
                source,
            )
            .is_empty()
        {
            kept[index] = true;
        } else {
            candidate[index] = true;
        }
    }
    let mut covered = vec![false; files.len()];
    for index in 0..files.len() {
        if kept[index] && valid[index] {
            for &imported in &imports[index] {
                covered[imported] = true;
            }
        }
    }
    loop {
        let uncovered = (0..files.len())
            .filter(|&index| candidate[index] && !kept[index] && !covered[index])
            .collect::<Vec<_>>();
        if uncovered.is_empty() {
            break;
        }
        let mut upstream = uncovered
            .iter()
            .copied()
            .filter(|&index| {
                !uncovered
                    .iter()
                    .any(|&other| other != index && imports[other].contains(&index))
            })
            .collect::<Vec<_>>();
        if upstream.is_empty() {
            upstream.push(uncovered[0]);
        }
        for index in upstream {
            kept[index] = true;
            for &imported in &imports[index] {
                covered[imported] = true;
            }
        }
    }
    (0..files.len())
        .map(|index| candidate[index] && !kept[index])
        .collect()
}

fn report_has_diagnostics(report: &EntryReport) -> bool {
    report.status.is_some()
        || !report.lowering_diagnostics.is_empty()
        || report.output.iter().any(|part| match part {
            EntryOutput::Text(text) => !text.is_empty(),
            EntryOutput::Diagnostics(diagnostics) => !diagnostics.is_empty(),
        })
}

fn defines_entry(
    program: &ArenaProgram,
    statements: ArenaRange,
    standard_records: &BTreeMap<&'static str, xsh::frontend::check::Type>,
) -> bool {
    program.arena.stmt_ids(statements).any(|statement| {
        let mut inner = statement;
        while let ArenaStmtKind::Export(next) = program.arena.stmt_kind(inner) {
            inner = next;
        }
        match program.arena.stmt_kind(inner) {
            ArenaStmtKind::CliMain(_) => true,
            ArenaStmtKind::ProcDef(definition) => {
                let definition = program.arena.function_def(definition);
                (!definition.test_declaration && definition.name.as_str() == "main")
                    || xsh::frontend::syntax::node::CoreCommand::from_name(
                        &definition.name.as_str(),
                    )
                    .is_some()
            }
            ArenaStmtKind::ErrorDef(definition) => {
                let name = program.arena.error_def(definition).name.as_str();
                xsh::frontend::check::Type::from_name(&name) != xsh::frontend::check::Type::Unknown
                    || standard_records.contains_key(name.as_str())
            }
            _ => false,
        }
    })
}

fn load_check_workspace(files: &[std::path::PathBuf]) -> Option<CheckWorkspace> {
    let mut inputs = Vec::new();
    for file in files {
        let path = file.to_string_lossy().into_owned();
        let Ok(config) = config_for_file(&path) else {
            continue;
        };
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        inputs.push(loader::ArenaEntryInput {
            file: path,
            bytes,
            module_roots: config.module_roots(),
        });
    }
    if inputs.is_empty() {
        return None;
    }
    let loaded = loader::parse_load_entries_shared_arena_only(inputs);
    let session = CheckSession::new(Arc::clone(&loaded.program), Arc::clone(&loaded.sources));
    Some(CheckWorkspace {
        sources: loaded.sources,
        program: loaded.program,
        session,
        entries: loaded
            .entries
            .into_iter()
            .map(|entry| (entry.file.clone(), entry))
            .collect(),
    })
}

/// What checking one entry file contributes to `xsht check`. Its spans index
/// `sources`, which holds only this entry and the modules it loads.
struct EntryReport {
    output: Vec<EntryOutput>,
    /// Reported after every entry's own output.
    lowering_diagnostics: Vec<Diagnostic>,
    /// The exit status this entry asks for; a later entry's request replaces it.
    status: Option<u8>,
    sources: Arc<SourceMap>,
}

impl EntryReport {
    fn failed(mut self, status: u8, output: EntryOutput) -> Self {
        self.output.push(output);
        self.status = Some(status);
        self
    }
}

/// Load, check, and lower one entry file. With an annotation selection, also
/// write the inferred annotations back to the file; a selection that defers
/// to configuration reads `[check] annotate` from the file's own config.
fn check_entry(
    path_str: &str,
    annotation_selection: Option<AnnotationSelection>,
    timings: &StageTimings,
    workspace: Option<&CheckWorkspace>,
) -> EntryReport {
    let report_sources = workspace
        .map(|workspace| Arc::clone(&workspace.sources))
        .unwrap_or_else(|| Arc::new(SourceMap::new()));
    let mut report = EntryReport {
        output: Vec::new(),
        lowering_diagnostics: Vec::new(),
        status: None,
        sources: report_sources,
    };
    let file_config = match config_for_file(path_str) {
        Ok(file_config) => file_config,
        Err(message) => {
            return report.failed(2, EntryOutput::Text(format!("xsht: {message}\n")));
        }
    };
    let annotation_policy = match annotation_selection {
        None => None,
        Some(AnnotationSelection::Policy(policy)) => Some(policy),
        Some(AnnotationSelection::Configured) => {
            match configured_annotation_policy(&file_config.config) {
                Ok(policy) => Some(policy),
                Err(message) => {
                    return report.failed(2, EntryOutput::Text(format!("xsht: {message}\n")));
                }
            }
        }
    };
    let line_width = file_config.line_width();
    let module_roots = file_config.module_roots();

    let load_started = Instant::now();
    let loaded_entry = workspace.and_then(|workspace| workspace.entries.get(path_str));
    let (arena, source_id, statements) = if let Some(entry) = loaded_entry {
        if !entry.diagnostics.is_empty() {
            return report.failed(2, EntryOutput::Diagnostics(entry.diagnostics.clone()));
        }
        (
            Arc::clone(&workspace.expect("loaded entry has a workspace").program),
            entry.source_id,
            entry.statements,
        )
    } else {
        let bytes = match fs::read(path_str) {
            Ok(bytes) => bytes,
            Err(err) => {
                return report.failed(
                    2,
                    EntryOutput::Text(format!("xsh: failed to read '{path_str}': {err}\n")),
                );
            }
        };
        let mut sources = SourceMap::new();
        let (source_id, source_diagnostics) =
            loader::add_source_bytes(&mut sources, path_str, bytes);
        if !source_diagnostics.is_empty() {
            let rendered = DiagnosticRenderer::new().render(&source_diagnostics, &sources);
            report.sources = Arc::new(sources);
            return report.failed(2, EntryOutput::Text(rendered));
        }
        let parsed = loader::parse_load_entry_source_shared_arena_only(
            path_str,
            source_id,
            &mut sources,
            module_roots.clone(),
        );
        report.sources = Arc::new(sources);
        if !parsed.diagnostics.is_empty() {
            return report.failed(2, EntryOutput::Diagnostics(parsed.diagnostics));
        }
        let arena = Arc::new(parsed.arena);
        let statements = arena.statements;
        (arena, source_id, statements)
    };
    if loaded_entry.is_none() {
        timings.record(Stage::Load, load_started.elapsed());
    }

    // This one check renders the diagnostics and supplies the lowering facts.
    let local_session = (workspace.is_none() || loaded_entry.is_none())
        .then(|| CheckSession::new(Arc::clone(&arena), Arc::clone(&report.sources)));
    let session = local_session
        .as_ref()
        .or_else(|| workspace.map(|workspace| &workspace.session))
        .expect("a check session is available for the entry");
    let view = session.view_for_root(statements, source_id);
    let mut checked = timings.time(Stage::Check, || {
        let checked = session.check_view(&view, CheckOptions::for_check_cli());
        session.release_root_record(source_id);
        checked
    });
    checked.diagnostics.extend(view.program().symbol_owner().with_current(|| {
        Checker::check_public_module_docs_for(view.program(), view.root_statements())
    }));
    if !checked.diagnostics.is_empty() {
        return report.failed(2, EntryOutput::Diagnostics(checked.diagnostics));
    }

    let mut type_stderr = DiagnosticRenderer::new().render(&checked.reveal_types, &report.sources);
    let annotation_facts = std::mem::take(&mut checked.annotation_facts);
    let annotation_plan = annotation_policy.map(|policy| {
        report.sources.get(source_id).map(|source| {
            let original = source.text().to_string();
            let edits = annotation_edits(
                &checked,
                &annotation_facts,
                policy,
                source_id,
                &original,
            );
            (original, edits)
        })
    });
    let lowering_diagnostics = timings.time(Stage::Lower, || {
        Evaluator::compact_lowerability_diagnostics_with_view(
            &view,
            source_id,
            Arc::clone(&report.sources),
            Checker::compact_declarations(view.program(), checked),
            Vec::new(),
            xsh::execution::script::script_command_name(path_str),
        )
    });

    if annotation_policy.is_some() {
        if !lowering_diagnostics.is_empty() {
            return report.failed(2, EntryOutput::Diagnostics(lowering_diagnostics));
        }
        let Some((original, edits)) = annotation_plan.flatten() else {
            return report.failed(2, EntryOutput::Text("xsht: missing script source\n".into()));
        };
        if !edits.is_empty() {
            let mut annotated = original.clone();
            for (start, end, replacement) in edits {
                annotated.replace_range(start..end, &replacement);
            }

            let mut fmt_sources = SourceMap::new();
            let fmt_id = fmt_sources.add_file(path_str, annotated.clone());
            let reformatted = Formatter::new()
                .with_line_width(line_width)
                .format_source(fmt_id, &annotated);
            if !reformatted.diagnostics.is_empty() {
                let rendered =
                    DiagnosticRenderer::new().render(&reformatted.diagnostics, &fmt_sources);
                return report.failed(2, EntryOutput::Text(rendered));
            }
            if reformatted.formatted != original {
                if let Err(diagnostics) = validate_annotation_candidate(
                    path_str,
                    reformatted.formatted.clone(),
                    module_roots,
                ) {
                    return report.failed(2, EntryOutput::Text(diagnostics));
                }
                if let Err(err) = fs::write(path_str, &reformatted.formatted) {
                    return report.failed(
                        4,
                        EntryOutput::Text(format!("xsht: failed to write '{path_str}': {err}\n")),
                    );
                }
            }
        }
    } else {
        report.lowering_diagnostics = lowering_diagnostics;
    }

    if !type_stderr.is_empty() && !type_stderr.ends_with('\n') {
        type_stderr.push('\n');
    }
    report.output.push(EntryOutput::Text(type_stderr));
    report
}

#[derive(Clone, Debug, Default)]
struct CheckSummary {
    by_code: BTreeMap<String, CheckSummaryEntry>,
}

#[derive(Clone, Debug)]
struct CheckSummaryEntry {
    count: usize,
    first: String,
}

impl CheckSummary {
    fn observe_diagnostics(&mut self, diagnostics: &[Diagnostic], sources: &SourceMap) {
        for diagnostic in diagnostics {
            let code = diagnostic
                .code
                .map_or("diagnostic.uncoded", DiagnosticCode::name)
                .to_string();
            let first = diagnostic_summary_location(diagnostic, sources);
            self.by_code
                .entry(code)
                .and_modify(|entry| entry.count += 1)
                .or_insert(CheckSummaryEntry { count: 1, first });
        }
    }

    fn write_to(&self, stderr: &mut String) {
        if !stderr.is_empty() && !stderr.ends_with('\n') {
            stderr.push('\n');
        }
        stderr.push_str("xsht check summary:\n");
        if self.by_code.is_empty() {
            stderr.push_str("  no diagnostics\n");
            return;
        }
        for (code, entry) in &self.by_code {
            stderr.push_str(&format!(
                "  {code}: {} (first: {})\n",
                entry.count, entry.first
            ));
        }
    }
}

fn diagnostic_summary_location(diagnostic: &Diagnostic, sources: &SourceMap) -> String {
    let span = diagnostic
        .labels
        .iter()
        .find(|label| matches!(label.style, LabelStyle::Primary))
        .map(|label| label.span)
        .or_else(|| diagnostic.labels.first().map(|label| label.span))
        .or(diagnostic.span);
    let Some(span) = span else {
        return diagnostic.message.clone();
    };
    let Some(location) = sources.location(span.source_id, span.start()) else {
        return diagnostic.message.clone();
    };
    format!(
        "{}:{}:{} {}",
        location.file, location.line, location.column, diagnostic.message
    )
}

fn diagnostic_key(diagnostic: &Diagnostic, sources: &SourceMap) -> String {
    let span = diagnostic
        .labels
        .first()
        .map(|label| label.span)
        .or(diagnostic.span);
    let location = span.and_then(|span| {
        sources
            .location(span.source_id, span.start())
            .map(|loc| (span, loc))
    });
    match location {
        Some((span, loc)) => format!(
            "{:?}:{}:{}:{}:{}:{}",
            diagnostic.severity,
            diagnostic.code.map_or("", DiagnosticCode::name),
            diagnostic.message,
            loc.file,
            span.start(),
            span.end()
        ),
        None => format!(
            "{:?}:{}:{}",
            diagnostic.severity,
            diagnostic.code.map_or("", DiagnosticCode::name),
            diagnostic.message
        ),
    }
}

fn configured_annotation_policy(
    config: &crate::xsht::cli::XshConfig,
) -> Result<AnnotationPolicy, String> {
    let Some(classes) = &config.check.annotate else {
        return Ok(AnnotationPolicy::defaults());
    };
    AnnotationPolicy::from_names(classes.iter().map(String::as_str))
        .map_err(|message| format!("invalid xsht-config.ini check.annotate: {message}"))
}

fn annotation_source_for_fact(fact: &AnnotationFact) -> Option<String> {
    if matches!(
        &fact.kind,
        AnnotationFactKind::ExportedProcReturn { .. }
    ) && let xsh::frontend::check::Type::Result(ok, error) = &fact.ty
    {
        return Some(format!(
            "Result[{}, {}]",
            ok.annotation_source()?,
            error.annotation_source()?
        ));
    }
    fact.ty.annotation_source()
}

#[allow(clippy::single_call_fn)]
fn annotation_edits(
    checked: &CheckOutput,
    facts: &[AnnotationFact],
    policy: AnnotationPolicy,
    target_source: SourceId,
    source: &str,
) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    for fact in facts {
        if matches!(
            fact.kind,
            AnnotationFactKind::Binding { .. } | AnnotationFactKind::DefaultedParam { .. }
        ) && matches!(fact.ty, xsh::frontend::check::Type::Unit)
        {
            continue;
        }
        let annotation_span = match &fact.kind {
            AnnotationFactKind::Binding { initializer, .. } => Some(*initializer),
            AnnotationFactKind::DefaultedParam { default, .. } => Some(*default),
            AnnotationFactKind::InferredPureReturn { .. }
            | AnnotationFactKind::ExportedProcReturn { .. } => None,
        };
        let ty = if let Some(span) = annotation_span {
            if let Some(contract) = checked.callable_value_contract_at(span) {
                let Some(annotation) = contract.source_annotation() else {
                    continue;
                };
                annotation
            } else {
                let Some(annotation) = annotation_source_for_fact(fact) else {
                    continue;
                };
                annotation
            }
        } else {
            let Some(annotation) = annotation_source_for_fact(fact) else {
                continue;
            };
            annotation
        };
        match &fact.kind {
            AnnotationFactKind::Binding {
                span,
                initializer,
                exported,
            } => {
                if (*exported && !policy.exports) || (!*exported && !policy.locals) {
                    continue;
                }
                if span.source_id != target_source || initializer.source_id != target_source {
                    continue;
                }
                let end = initializer.start().min(source.len());
                let start = span.start().min(end);
                if let Some(offset) = source[start..end].rfind('=').map(|offset| start + offset) {
                    edits.push((offset, offset, format!(": {ty} ")));
                }
            }
            AnnotationFactKind::DefaultedParam { span, default } => {
                if !policy.params {
                    continue;
                }
                if span.source_id != target_source || default.source_id != target_source {
                    continue;
                }
                let end = default.start().min(source.len());
                let start = span.start().min(end);
                if let Some(offset) = source[start..end].rfind('=').map(|offset| start + offset) {
                    edits.push((offset, offset, format!(": {ty} ")));
                }
            }
            AnnotationFactKind::InferredPureReturn { body }
            | AnnotationFactKind::ExportedProcReturn { body } => {
                if policy.returns && body.source_id == target_source {
                    edits.push((body.start(), body.start(), format!(" -> {ty} ")));
                }
            }
        }
    }
    edits.sort_unstable_by_key(|(start, end, _)| Reverse((*start, *end)));
    edits.dedup_by_key(|(start, end, _)| (*start, *end));
    edits
}

#[allow(clippy::single_call_fn)]
fn validate_annotation_candidate(
    path: &str,
    source: String,
    module_roots: Vec<PathBuf>,
) -> Result<(), String> {
    let entry_source = loader::entry_source_from_text(path, source);
    let source_id = entry_source.source_id;
    let (sources, parsed) =
        loader::parse_load_entry_source_arena_only(path, entry_source, module_roots);
    if !parsed.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&parsed.diagnostics, &sources));
    }

    let arena = Arc::new(parsed.arena);
    let statements = arena.statements;
    let sources = Arc::new(sources);
    let session = CheckSession::new(Arc::clone(&arena), Arc::clone(&sources));
    let view = session.view_for_root(statements, source_id);
    let checked = session.check_view(&view, CheckOptions::for_check_cli());
    if !checked.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&checked.diagnostics, &sources));
    }

    let diagnostics = Evaluator::compact_lowerability_diagnostics_with_view(
        &view,
        source_id,
        Arc::clone(&sources),
        Checker::compact_declarations(view.program(), checked),
        Vec::new(),
        xsh::execution::script::script_command_name(path),
    );
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(DiagnosticRenderer::new().render(&diagnostics, &sources))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        entry_imports, load_check_workspace, skipped_roots, validate_annotation_candidate,
    };
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn rejects_invalid_annotation_candidate_with_import_context() {
        let root = TempDir::new().expect("create project root");
        let module_path = root.path().join("identity.xsh");
        let entry_path = root.path().join("main.xsh");
        let module_source = "##! Generic identity module.\n## Returns its input unchanged.\nexport pure identity(value) {\n  value\n}\n";
        let original_source =
            "use identity as shared\nlet generic = shared.identity\nlet value = generic(42)\n";
        let candidate_source =
            "use identity as shared\nlet generic = shared.identity\nlet value: Str = generic(42)\n";
        fs::write(&module_path, module_source).expect("write imported module");
        fs::write(&entry_path, original_source).expect("write original entry source");

        let diagnostic = validate_annotation_candidate(
            &entry_path.to_string_lossy(),
            candidate_source.to_string(),
            vec![root.path().to_path_buf()],
        )
        .expect_err("reject mismatched candidate annotation");

        assert!(diagnostic.contains("err[check.type-mismatch]"), "{diagnostic}");
        assert!(diagnostic.contains("expected Str, found Int"), "{diagnostic}");
        assert_eq!(
            fs::read_to_string(&entry_path).expect("read original entry source"),
            original_source
        );
        assert_eq!(
            fs::read_to_string(&module_path).expect("read imported module"),
            module_source
        );
    }

    #[test]
    fn imported_roots_skip_modules_but_keep_entries_and_error_files() {
        let root = TempDir::new().expect("create project root");
        let files = [
            ("lib.xsh", "##! Library.\n## Return one.\nexport pure value() -> Int { 1 }\n"),
            (
                "entry.xsh",
                "##! Entry.\nuse lib\n## Return one.\nexport pure value() -> Int { 1 }\n## Run.\nproc main(...argv: List[Str]) { print f\"{lib.value()}\" }\n",
            ),
            ("broken.xsh", "let =\n"),
            ("orphan_lib.xsh", "##! Orphan.\n## Return one.\nexport pure orphan() -> Int { 2 }\n"),
            ("core_lib.xsh", "proc print() -> Result[Unit] { return Ok() }\n"),
            ("importer_core.xsh", "use core_lib\n"),
            ("builtin_error_lib.xsh", "error Path = Broken\n"),
            ("importer_builtin.xsh", "use builtin_error_lib\n"),
            (
                "consumer.xsh",
                "use lib\nuse entry\nuse broken\nuse orphan_lib\nprint f\"{lib.value()}{entry.value()}\"\n",
            ),
            ("plain.xsh", "print \"plain\"\n"),
        ];
        let paths = files
            .iter()
            .map(|(name, source)| {
                let path = root.path().join(name);
                fs::write(&path, source).expect("write fixture");
                path
            })
            .collect::<Vec<_>>();
        let workspace = load_check_workspace(&paths).expect("load workspace");
        let skipped = skipped_roots(&paths, &workspace);
        let skips = |name: &str| {
            let index = files
                .iter()
                .position(|(candidate, _)| *candidate == name)
                .expect("fixture exists");
            skipped[index]
        };
        assert!(skips("lib.xsh"));
        assert!(!skips("entry.xsh"));
        assert!(!skips("broken.xsh"));
        assert!(!skips("orphan_lib.xsh"));
        assert!(!skips("core_lib.xsh"));
        assert!(!skips("builtin_error_lib.xsh"));
        assert!(!skips("consumer.xsh"));
        assert!(!skips("plain.xsh"));
        let imports = entry_imports(&paths, &workspace);
        for (index, &is_skipped) in skipped.iter().enumerate() {
            if is_skipped {
                assert!(
                    (0..paths.len())
                        .any(|root_index| !skipped[root_index]
                            && imports[root_index].contains(&index)),
                    "a skipped root is reached by an unskipped root"
                );
            }
        }
    }

    #[test]
    fn import_cycles_keep_a_root_that_reaches_every_skipped_cycle_file() {
        let root = TempDir::new().expect("create project root");
        let files = [
            ("a.xsh", "use b\n"),
            ("b.xsh", "use a\n"),
            ("c.xsh", "use d\n"),
            ("d.xsh", "use e\n"),
            ("e.xsh", "use c\n"),
        ];
        let paths = files
            .iter()
            .map(|(name, source)| {
                let path = root.path().join(name);
                fs::write(&path, source).expect("write fixture");
                path
            })
            .collect::<Vec<_>>();
        let workspace = load_check_workspace(&paths).expect("load workspace");
        let skipped = skipped_roots(&paths, &workspace);
        assert!(!(skipped[0] && skipped[1]), "a two-file cycle keeps a root");
        assert!(
            !(skipped[2] && skipped[3] && skipped[4]),
            "a three-file cycle keeps a root"
        );
        let imports = entry_imports(&paths, &workspace);
        for (index, &is_skipped) in skipped.iter().enumerate() {
            if is_skipped {
                assert!(
                    (0..paths.len())
                        .any(|root_index| !skipped[root_index]
                            && imports[root_index].contains(&index)),
                    "a skipped cycle root is reached by an unskipped root"
                );
            }
        }
    }
}
