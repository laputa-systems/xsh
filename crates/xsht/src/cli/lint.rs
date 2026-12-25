use crate::xsht::cli::timing::{Stage, StageTimings};
use crate::xsht::cli::{
    CliOutput, ConfigCache, DiscoveryFor, XshConfig, cancellation_output, discover_scripts,
    is_path_excluded, load_config, repository_root, text_bytes,
};
use crate::xsht::config::FileToolConfig;
use crate::xsht::edit::{
    SourceEdit, apply_cst_guarded_edits, migration_lint_code,
    repair_rejected_spelling, selected_diagnostic, selected_fix_hint,
};
use crate::xsht::export_analysis::{self, ExportModule};
use crate::xsht::lint::{
    CallableEdgeFacts, LintOptions, LintProbeTransport, Linter, finalize_callable_reachability,
    lint_code_selected, lint_requires_check_output, lint_unused_callable_enabled, range_source_id,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use xsh::diagnostic::{
    Diagnostic, DiagnosticCode, DiagnosticFamily, DiagnosticRenderer, Severity,
};
use xsh::frontend::check::{CheckBundleView, CheckOptions};
use xsh::frontend::load::{
    LoadedImport as WorkspaceImport, LoadedModule, ModuleLoader, module_key, offer_missing_imports,
};
use xsh::frontend::source::{SourceId, SourceMap};
use xsh::frontend::symbols::SymbolOwner;
use xsh::frontend::syntax::arena::{
    ArenaProgram, ArenaProgramBuilder, ArenaRange,
};
use xsh::frontend::syntax::grouping::grouping_errors;
use xsh::frontend::syntax::parser::Parser;
pub fn lint_files(
    files: &[String],
    fix: bool,
    runless: bool,
    only: Option<Vec<DiagnosticCode>>,
) -> CliOutput {
    lint_files_timed(files, fix, runless, only, false, &StageTimings::start())
}

/// `xsht lint` over files or directories, recording stage times in `timings`.
///
/// A note is advice without a safe rewrite: it is printed and counted but
/// leaves the status at 0, unless `deny_notes` asks for a run that fails on
/// any finding.
pub fn lint_files_timed(
    files: &[String],
    fix: bool,
    runless: bool,
    only: Option<Vec<DiagnosticCode>>,
    deny_notes: bool,
    timings: &StageTimings,
) -> CliOutput {
    lint_files_selected_timed(files, fix, runless, only, false, deny_notes, timings)
}

pub(crate) fn lint_files_selected_timed(
    files: &[String],
    fix: bool,
    runless: bool,
    only: Option<Vec<DiagnosticCode>>,
    exact: bool,
    deny_notes: bool,
    timings: &StageTimings,
) -> CliOutput {
    if let Some(output) = cancellation_output() {
        return output;
    }

    let mut stderr = String::new();
    let mut status = 0;

    let cwd_config = match load_config() {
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

    let discovery = timings.time(Stage::Discover, || discover_lint_files(files, &cwd_config));
    let mut discovered = match discovery {
        Ok(discovered) => discovered,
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

    discovered.only = only;
    discovered.exact = exact;
    let config_cache = ConfigCache::default();
    if fix
        && let Err(message) = timings.time(Stage::Fix, || {
            repair_rejected_files(&discovered, &config_cache)
        })
    {
        return CliOutput {
            status: 4,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xsht: {message}\n")),
            trace_text: String::new(),
            syscall_summary: None,
        };
    }
    if let Some(output) = cancellation_output() {
        return output;
    }
    let mut results = lint_workspace(&discovered, fix, runless, &config_cache, timings);
    if let Some(output) = cancellation_output() {
        return output;
    }
    timings.set_files(discovered.files.len());
    results.sort_unstable_by_key(|result| result.index);
    let mut seen_diagnostics = FxHashSet::default();
    let mut written_files = FxHashSet::default();
    let mut counts = FindingCounts::default();
    for result in results {
        match result.kind {
            LintResultKind::Clean => {}
            LintResultKind::Skipped(message) => stderr.push_str(&message),
            LintResultKind::ReadError(message) => {
                status = status.max(2);
                stderr.push_str(&message);
            }
            LintResultKind::FixDiagnostics {
                status: result_status,
                diagnostics,
                stderr: result_stderr,
            } => {
                status = status.max(result_status);
                for diagnostic in diagnostics {
                    if seen_diagnostics.insert(diagnostic.key) {
                        counts.add(diagnostic.severity);
                        stderr.push_str(&diagnostic.text);
                    }
                }
                stderr.push_str(&result_stderr);
            }
            LintResultKind::Diagnostics {
                status: result_status,
                diagnostics,
            } => {
                status = status.max(result_status);
                for diagnostic in diagnostics {
                    if seen_diagnostics.insert(diagnostic.key) {
                        counts.add(diagnostic.severity);
                        stderr.push_str(&diagnostic.text);
                    }
                }
            }
            LintResultKind::Write {
                file,
                text,
                status: result_status,
                diagnostics,
                stderr: result_stderr,
            } => {
                status = status.max(result_status);
                for diagnostic in diagnostics {
                    if seen_diagnostics.insert(diagnostic.key) {
                        counts.add(diagnostic.severity);
                        stderr.push_str(&diagnostic.text);
                    }
                }
                stderr.push_str(&result_stderr);
                if !written_files.insert(file.clone()) {
                    continue;
                }
                if let Err(err) = fs::write(&file, &text) {
                    status = 4;
                    stderr.push_str(&format!("xsht: failed to write '{file}': {err}\n"));
                }
            }
        }
    }

    if counts.notes > 0 {
        if deny_notes && status == 0 {
            status = 1;
        }
        stderr.push_str(&counts.summary());
    }

    CliOutput {
        status,
        stdout: Vec::new(),
        stderr: stderr.into_bytes(),
        trace_text: String::new(),
        syscall_summary: None,
    }
}

/// Repairs rejected spellings on disk before the workspace is loaded. A file
/// with other errors keeps its repairs, and the run then reports the rest. A
/// file under an invalid config is not repaired.
fn repair_rejected_files(
    discovered: &LintDiscovery,
    config_cache: &ConfigCache,
) -> Result<(), String> {
    for file in &discovered.files {
        // An invalid config or an unreadable file is reported when the
        // workspace loads the file, which then stays as it was. An applet a
        // command signature names is source, which this run may repair.
        if config_cache.nearest_config_for_file(Path::new(file)).is_err() {
            continue;
        }
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let repaired = repair_rejected_spelling(&text, discovered.only.as_deref(), discovered.exact);
        // A pending signal ends the command, which then writes no file.
        if cancellation_output().is_some() {
            return Ok(());
        }
        if let Some(repaired) = repaired {
            fs::write(file, repaired).map_err(|err| format!("failed to write '{file}': {err}"))?;
        }
    }
    Ok(())
}

/// The printed findings of one run, with notes apart from the findings that
/// fail it.
#[derive(Default)]
struct FindingCounts {
    notes: usize,
    failing: usize,
}

impl FindingCounts {
    fn add(&mut self, severity: Severity) {
        if severity == Severity::Note {
            self.notes += 1;
        } else {
            self.failing += 1;
        }
    }

    /// The closing line of a run that printed a note, so a reader of a long
    /// report sees how much of it is advice.
    fn summary(&self) -> String {
        let plural = |count: usize, noun: &str| {
            format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
        };
        format!(
            "xsht lint: {}, {}\n",
            plural(self.failing, "finding"),
            plural(self.notes, "note")
        )
    }
}

struct LintDiscovery {
    files: Vec<String>,
    explicit_roots: FxHashSet<String>,
    only: Option<Vec<DiagnosticCode>>,
    exact: bool,
}

fn discover_lint_files(files: &[String], cwd_config: &XshConfig) -> Result<LintDiscovery, String> {
    let paths = discover_scripts(
        files,
        cwd_config,
        &ConfigCache::default(),
        DiscoveryFor::Scripts,
    )?;
    let explicit_roots = files
        .iter()
        .map(Path::new)
        .filter(|path| !path.is_dir())
        .map(module_key)
        .collect();
    let files = paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    Ok(LintDiscovery {
        files,
        explicit_roots,
        only: None,
        exact: false,
    })
}

struct LintResult {
    index: usize,
    kind: LintResultKind,
}

enum LintResultKind {
    Clean,
    /// Names the modules this run checked without linting. Not a finding.
    Skipped(String),
    ReadError(String),
    Diagnostics {
        status: u8,
        diagnostics: Vec<RenderedDiagnostic>,
    },
    FixDiagnostics {
        status: u8,
        diagnostics: Vec<RenderedDiagnostic>,
        stderr: String,
    },
    Write {
        file: String,
        text: String,
        status: u8,
        diagnostics: Vec<RenderedDiagnostic>,
        stderr: String,
    },
}

enum LintWorkspaceRootWork {
    Complete(Vec<LintResult>),
    Pending(LintWorkspaceRootPending),
}

enum LintWorkspaceRootCheckWork {
    Complete(Vec<LintResult>),
    Ready(Box<LintWorkspaceRootReady>),
}

struct LintWorkspaceRootReady {
    reachable: FxHashSet<String>,
    relevant_diagnostics: Vec<Diagnostic>,
    checked: xsh::frontend::check::CheckOutput,
}

struct LintWorkspaceRootPending {
    source_ids: Vec<SourceId>,
    checked_diagnostics: Vec<Diagnostic>,
    modules: Vec<(String, crate::xsht::lint::LintOutput)>,
}

/// A library XSH ships, such as `stdlib.git`, or a module of another
/// repository, such as a pinned dependency. The program that imports it cannot
/// edit it, so its own findings are not that program's.
fn is_foreign(key: &str, module: &WorkspaceModule) -> bool {
    module.config.foreign || xsh::frontend::load::library_by_key(key).is_some()
}

/// Marks the imported modules that lie in another repository than every
/// selected file. When a repository cannot be determined the module stays the
/// importer's, so its findings are reported.
fn mark_foreign_modules(modules: &mut FxHashMap<String, WorkspaceModule>, selected: &[String]) {
    let mut repositories = FxHashMap::<PathBuf, Option<Option<PathBuf>>>::default();
    let mut repository = |path: &Path| {
        let directory = path.parent()?;
        repositories
            .entry(directory.to_path_buf())
            .or_insert_with(|| repository_root(directory).ok())
            .clone()
    };
    let Some(own) = selected
        .iter()
        .map(|key| repository(&modules.get(key)?.path))
        .collect::<Option<FxHashSet<_>>>()
    else {
        return;
    };
    for (key, module) in modules {
        module.config.foreign = selected.binary_search(key).is_err()
            && repository(&module.path).is_some_and(|root| !own.contains(&root));
    }
}

/// The line that names the modules `mark_foreign_modules` marked, if any.
fn skipped_modules_line(modules: &FxHashMap<String, WorkspaceModule>) -> Option<String> {
    const NAMED: usize = 5;
    let mut paths = modules
        .values()
        .filter(|module| module.config.foreign)
        .map(|module| module.path.display().to_string())
        .collect::<Vec<_>>();
    paths.sort_unstable();
    let count = paths.len();
    let plural = if count == 1 { "" } else { "s" };
    let more = count.saturating_sub(NAMED);
    paths.truncate(NAMED);
    if more > 0 {
        paths.push(format!("{more} more"));
    }
    (count > 0).then(|| {
        format!(
            "xsht lint: did not lint {count} imported module{plural} of another repository: {}\n",
            paths.join(", ")
        )
    })
}

enum ImportedModuleOwnership<'a> {
    Claimed(&'a Mutex<FxHashSet<String>>),
    Planned(&'a FxHashSet<String>),
}

impl ImportedModuleOwnership<'_> {
    fn includes(&self, key: &str) -> bool {
        match self {
            Self::Claimed(claimed) => claimed
                .lock()
                .expect("linted module set mutex poisoned")
                .insert(key.to_string()),
            Self::Planned(owned) => owned.contains(key),
        }
    }
}

struct RenderedDiagnostic {
    key: String,
    severity: Severity,
    text: String,
}

// The final convergence round has already checked the complete import graph.
// Keep its diagnostics with that exact source so publishing it needs no second check.
struct ValidatedFixedText {
    text: String,
    diagnostics: Vec<RenderedDiagnostic>,
}

// Fix-mode validation can revisit imported modules; keep these failures keyed so the
// command-level aggregation emits one diagnostic per source location.
enum FixedTextValidationError {
    Diagnostics(Vec<RenderedDiagnostic>),
}

#[derive(Clone)]
struct ResolvedLintConfig {
    lint_options: LintOptions,
    exact: bool,
    line_width: usize,
    module_roots: Vec<PathBuf>,
    /// `[dead-code] public-api`: this module's exports are a published
    /// interface, so the workspace unused-export rule reports nothing in it.
    public_api: bool,
    /// The file is not selected and lies in another repository than every
    /// selected file.
    foreign: bool,
}

struct WorkspaceModule {
    path: PathBuf,
    source_id: SourceId,
    text: String,
    statements: ArenaRange,
    imports: Vec<WorkspaceImport>,
    diagnostics: Vec<Diagnostic>,
    module_roots: Vec<PathBuf>,
    config: ResolvedLintConfig,
}

struct CallableEdgeFactStore {
    needed: FxHashSet<SourceId>,
    state: Mutex<FxHashMap<SourceId, Option<CallableEdgeFacts>>>,
}

impl CallableEdgeFactStore {
    fn new(needed: FxHashSet<SourceId>) -> Self {
        Self {
            needed,
            state: Mutex::new(FxHashMap::default()),
        }
    }

    fn claim(&self, source_id: SourceId) -> bool {
        if !self.needed.contains(&source_id) {
            return false;
        }
        let mut state = self.state.lock().expect("callable fact store poisoned");
        match state.entry(source_id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(None);
                true
            }
            std::collections::hash_map::Entry::Occupied(_) => false,
        }
    }

    fn publish(&self, source_id: SourceId, facts: CallableEdgeFacts) {
        let mut state = self.state.lock().expect("callable fact store poisoned");
        assert!(state
            .get_mut(&source_id)
            .expect("callable facts published without a claim")
            .replace(facts)
            .is_none());
    }

    fn facts_for(&self, source_ids: impl IntoIterator<Item = SourceId>) -> FxHashMap<SourceId, CallableEdgeFacts> {
        let state = self.state.lock().expect("callable fact store poisoned");
        let mut facts = FxHashMap::default();
        for source_id in source_ids {
            let source_facts = state
                .get(&source_id)
                .and_then(Option::as_ref)
                .expect("callable source facts requested before worker completion");
            facts.insert(source_id, source_facts.clone());
        }
        facts
    }
}

/// Parsed source files and their resolved imports for one lint command.
///
/// The arena is shared by every entry view. Root ranges and reachable module
/// lists are borrowed from it, so imports are parsed and resolved once even
/// when several roots reach the same module.
struct LintWorkspace {
    sources: Arc<SourceMap>,
    program: Arc<ArenaProgram>,
    type_program: std::sync::OnceLock<Arc<ArenaProgram>>,
    check_session: std::sync::OnceLock<xsh::frontend::check::CheckSession>,
    modules: FxHashMap<String, WorkspaceModule>,
    roots: Vec<String>,
    input_errors: Vec<String>,
}

/// Resolve each file's nearest tool configuration before it becomes lint work.
/// A module with an invalid config is reported through the command's read-error
/// path instead of reaching the linter with incomplete settings.
fn workspace_modules(
    loaded: FxHashMap<String, LoadedModule>,
    mut resolve_config: impl FnMut(&str, &LoadedModule) -> Result<ResolvedLintConfig, String>,
) -> (
    FxHashMap<String, WorkspaceModule>,
    Vec<String>,
    FxHashSet<String>,
) {
    let mut modules = FxHashMap::default();
    let mut config_errors = Vec::<(String, String)>::new();
    let mut invalid_config_keys = FxHashSet::default();
    for (key, module) in loaded {
        let config = match resolve_config(&key, &module) {
            Ok(config) => config,
            Err(message) => {
                invalid_config_keys.insert(key.clone());
                config_errors.push((
                    key,
                    format!("xsht: {message} for '{}'\n", module.path.display()),
                ));
                continue;
            }
        };
        let mut diagnostics = module.diagnostics;
        diagnostics.extend(
            module.imports.iter().filter_map(|import| import.diagnostic.clone()),
        );
        modules.insert(
            key,
            WorkspaceModule {
                path: module.path,
                source_id: module.source_id,
                text: module.text,
                statements: module.statements,
                imports: module.imports,
                diagnostics,
                module_roots: module.module_roots,
                config,
            },
        );
    }
    config_errors.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    (
        modules,
        config_errors
            .into_iter()
            .map(|(_, message)| message)
            .collect(),
        invalid_config_keys,
    )
}

fn lint_workspace(
    discovery: &LintDiscovery,
    fix: bool,
    runless: bool,
    config_cache: &ConfigCache,
    timings: &StageTimings,
) -> Vec<LintResult> {
    let available = thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    lint_workspace_with_parallelism(discovery, fix, runless, config_cache, available, timings)
}

fn lint_workspace_with_parallelism(
    discovery: &LintDiscovery,
    fix: bool,
    runless: bool,
    config_cache: &ConfigCache,
    available: usize,
    timings: &StageTimings,
) -> Vec<LintResult> {
    let load_started = Instant::now();
    let mut sources = SourceMap::new();
    let mut builder = ArenaProgramBuilder::with_token_capacity(4096);
    let mut loader = ModuleLoader::new(&mut sources, &mut builder);
    let mut input_errors = Vec::new();
    let mut candidate_keys = Vec::new();
    for file in &discovery.files {
        // A pending signal ends the command; its caller reports the signal
        // and discards whatever was loaded.
        if cancellation_output().is_some() {
            break;
        }
        let path = PathBuf::from(file);
        let config = match lint_config_for_file(file, runless, config_cache) {
            Ok(config) => config,
            Err(message) => {
                input_errors.push(format!("xsht: {message}\n"));
                continue;
            }
        };
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                input_errors.push(format!("xsht: failed to read '{file}': {error}\n"));
                continue;
            }
        };
        candidate_keys.push(loader.load(path, bytes, config.module_roots.clone()));
    }
    candidate_keys.sort_unstable();
    candidate_keys.dedup();

    let (mut modules, module_config_errors, invalid_config_keys) =
        workspace_modules(loader.finish(), |_, module| {
            lint_config_for_file(&module.path.to_string_lossy(), runless, config_cache)
        });
    input_errors.extend(module_config_errors);
    let mut program = builder.finish();
    for module in modules.values_mut() {
        module.config.lint_options.only.clone_from(&discovery.only);
        module.config.exact = discovery.exact;
    }
    mark_foreign_modules(&mut modules, &candidate_keys);
    let explicit_roots = discovery
        .explicit_roots
        .iter()
        .filter(|key| modules.contains_key(*key))
        .cloned()
        .collect::<FxHashSet<_>>();
    let roots = select_lint_roots(&candidate_keys, &modules, &explicit_roots);
    let roots = if invalid_config_keys.is_empty() {
        roots
    } else {
        roots
            .into_iter()
            .filter(|root| {
                let reachable = reachable_keys(&[root.clone()].into_iter().collect(), &modules);
                !reachable
                    .iter()
                    .any(|key| invalid_config_keys.contains(key))
            })
            .collect()
    };
    program.modules.shrink_to_fit();
    let mut workspace = LintWorkspace::new(sources, program, modules, roots, input_errors);
    let callable_edge_facts =
        CallableEdgeFactStore::new(callable_reachability_sources(&workspace));
    // A fix round can change the reference graph, for example by rewriting a
    // schema literal into a named type. Reporting the workspace analysis from
    // the pre-fix text would then be stale, so a fix run leaves it to the next
    // ordinary lint.
    let export_diagnostics = if fix {
        FxHashMap::default()
    } else {
        workspace_export_diagnostics(&workspace, discovery.only.as_deref())
    };
    timings.record(Stage::Load, load_started.elapsed());

    let mut results = Vec::new();
    let mut index = 0usize;
    for error in workspace.input_errors.drain(..) {
        results.push(LintResult {
            index,
            kind: LintResultKind::ReadError(error),
        });
        index += 1;
    }
    if let Some(line) = skipped_modules_line(&workspace.modules) {
        results.push(LintResult {
            index: usize::MAX,
            kind: LintResultKind::Skipped(line),
        });
    }
    let linted_modules = Mutex::new(FxHashSet::default());
    let workers = worker_count_for_parallelism(workspace.roots.len(), available);
    let type_program = timings.time(Stage::Load, || workspace.type_program());
    let (job_tx, job_rx) = crossbeam_channel::bounded(workspace.roots.len());
    // Only the claim set travels in root order. Forward it after checking,
    // before linting, so each worker holds at most one checked program.
    let (first, mut previous) = crossbeam_channel::bounded(1);
    first.send(FxHashSet::default()).expect("first root owns the receiver");
    for (root_index, root) in workspace.roots.iter().enumerate() {
        let ownership = if fix || workspace.modules[root].imports.is_empty() {
            None
        } else {
            let (next, receiver) = crossbeam_channel::bounded(1);
            Some((std::mem::replace(&mut previous, receiver), next))
        };
        job_tx.send((root_index, ownership)).expect("one job per root");
    }
    drop(job_tx);
    let (tx, rx) = crossbeam_channel::bounded(workspace.roots.len());
    thread::scope(|scope| {
        for _ in 0..workers {
            let workspace = &workspace;
            let callable_edge_facts = &callable_edge_facts;
            let linted_modules = &linted_modules;
            let jobs = job_rx.clone();
            let tx = tx.clone();
            let type_program = &type_program;
            thread::Builder::new()
                .name("xsht-lint".to_string())
                .stack_size(super::FRONTEND_WORKER_STACK_BYTES)
                .spawn_scoped(scope, move || {
                    for (root_index, ownership) in jobs {
                        if cancellation_output().is_some() {
                            break;
                        }
                        let root = &workspace.roots[root_index];
                        if fix {
                            let work = lint_workspace_root(
                                workspace, root, linted_modules, callable_edge_facts, type_program, timings,
                            );
                            tx.send((root_index, work)).expect("one result per root");
                            continue;
                        }
                        let check = check_lint_workspace_root(
                            workspace, root, false, type_program, timings,
                        );
                        let mut owned = FxHashSet::default();
                        if let Some((previous, next)) = ownership {
                            let Ok(mut claimed) = previous.recv() else {
                                break;
                            };
                            if let LintWorkspaceRootCheckWork::Ready(ready) = &check {
                                owned = plan_imported_module_owners(
                                    &workspace.roots,
                                    [(root_index, &ready.reachable)],
                                    &mut claimed,
                                ).remove(&root_index).unwrap_or_default();
                            }
                            drop(next.send(claimed));
                        }
                        let work = match check {
                            LintWorkspaceRootCheckWork::Complete(results) => {
                                LintWorkspaceRootWork::Complete(results)
                            }
                            LintWorkspaceRootCheckWork::Ready(ready) => lint_checked_workspace_root(
                                workspace, root, ready, ImportedModuleOwnership::Planned(&owned),
                                callable_edge_facts, timings,
                            ),
                        };
                        tx.send((root_index, work)).expect("one result per root");
                    }
                })
                .expect("spawn lint worker");
        }
    });
    drop(tx);
    let mut grouped = rx.into_iter().collect::<Vec<_>>();
    grouped.sort_unstable_by_key(|(root_index, _)| *root_index);
    for (root_index, root_work) in grouped {
        append_lint_workspace_root_work(
            &workspace, root_index, root_work, fix, &callable_edge_facts,
            &export_diagnostics, timings, &mut results, &mut index,
        );
    }
    results
}

fn plan_imported_module_owners<'a>(
    roots: &[String],
    eligible_roots: impl IntoIterator<Item = (usize, &'a FxHashSet<String>)>,
    previously_owned: &mut FxHashSet<String>,
) -> FxHashMap<usize, FxHashSet<String>> {
    let mut eligible_roots = eligible_roots.into_iter().collect::<Vec<_>>();
    eligible_roots.sort_unstable_by_key(|(root_index, _)| *root_index);
    let mut owners = FxHashMap::<usize, FxHashSet<String>>::default();
    for (root_index, reachable) in eligible_roots {
        let root = &roots[root_index];
        for key in reachable {
            if key != root && previously_owned.insert(key.clone()) {
                owners.entry(root_index).or_default().insert(key.clone());
            }
        }
    }
    owners
}

fn append_lint_workspace_root_work(
    workspace: &LintWorkspace,
    root_index: usize,
    root_work: LintWorkspaceRootWork,
    fix: bool,
    callable_edge_facts: &CallableEdgeFactStore,
    export_diagnostics: &FxHashMap<String, Vec<Diagnostic>>,
    timings: &StageTimings,
    results: &mut Vec<LintResult>,
    index: &mut usize,
) {
    let root = &workspace.roots[root_index];
    let root_results = match root_work {
        LintWorkspaceRootWork::Complete(root_results) => root_results,
        LintWorkspaceRootWork::Pending(mut pending) => {
            if lint_unused_callable_enabled(&workspace.modules[root].config.lint_options)
                && cancellation_output().is_none()
            {
                let view = workspace.root_view(root);
                let source_facts =
                    callable_edge_facts.facts_for(std::mem::take(&mut pending.source_ids));
                pending.modules[0]
                    .1
                    .diagnostics
                    .extend(finalize_callable_reachability(&view, &source_facts));
            }
            finish_lint_workspace_root(
                workspace,
                root,
                pending,
                fix,
                export_diagnostics,
                timings,
            )
        }
    };
    for mut result in root_results {
        result.index += *index;
        results.push(result);
        *index += 1;
    }
}

fn lint_workspace_root(
    workspace: &LintWorkspace,
    root: &str,
    linted_modules: &Mutex<FxHashSet<String>>,
    callable_edge_facts: &CallableEdgeFactStore,
    type_program: &Arc<ArenaProgram>,
    timings: &StageTimings,
) -> LintWorkspaceRootWork {
    let ready = match check_lint_workspace_root(workspace, root, true, type_program, timings) {
        LintWorkspaceRootCheckWork::Complete(results) => {
            return LintWorkspaceRootWork::Complete(results);
        }
        LintWorkspaceRootCheckWork::Ready(ready) => ready,
    };
    if ready
        .relevant_diagnostics
        .iter()
        .chain(&ready.checked.diagnostics)
        .filter(|diagnostic| {
            !ready.reachable.iter().filter_map(|key| workspace.modules.get(key)).any(|module| {
                module.config.foreign && diagnostic_mentions_source(diagnostic, module.source_id)
            })
        })
        .any(|diagnostic| {
            migration_lint_code(diagnostic.code).is_some_and(|code| {
                lint_code_selected(
                    workspace.modules[root].config.lint_options.only.as_deref(),
                    Some(code),
                )
            })
        })
    {
        return LintWorkspaceRootWork::Complete(timings.time(Stage::Fix, || {
            migrate_workspace_syntax(
                workspace,
                root,
                &ready.reachable,
                linted_modules,
                &ready.checked.diagnostics,
            )
        }));
    }
    lint_checked_workspace_root(
        workspace,
        root,
        ready,
        ImportedModuleOwnership::Claimed(linted_modules),
        callable_edge_facts,
        timings,
    )
}

fn check_lint_workspace_root(
    workspace: &LintWorkspace,
    root: &str,
    fix: bool,
    type_program: &Arc<ArenaProgram>,
    timings: &StageTimings,
) -> LintWorkspaceRootCheckWork {
    let reachable = workspace.reachable_modules(root);
    let Some(root_module) = workspace.modules.get(root) else {
        return LintWorkspaceRootCheckWork::Complete(Vec::new());
    };
    let mut relevant_diagnostics = Vec::new();
    for key in &reachable {
        if let Some(module) = workspace.modules.get(key) {
            relevant_diagnostics.extend(module.diagnostics.iter().cloned());
        }
    }
    if relevant_diagnostics
        .iter()
        .any(|diagnostic| migration_lint_code(diagnostic.code).is_none())
    {
        return LintWorkspaceRootCheckWork::Complete(vec![LintResult {
            index: 0,
            kind: LintResultKind::Diagnostics {
                status: 2,
                diagnostics: render_diagnostics_with_keys(
                    &relevant_diagnostics,
                    &workspace.sources,
                ),
            },
        }]);
    }

    let mut checked = timings.time(Stage::Check, || {
        SymbolOwner::new().with_current(|| {
            workspace.check_session(type_program.clone()).check(
                root_module.statements,
                root_module.source_id,
                CheckOptions::default(),
            )
        })
    });
    offer_module_record_require_fixes(&mut checked, &workspace.sources);
    offer_missing_imports(&mut checked.diagnostics, &workspace.sources, &root_module.config.module_roots);
    // A check error leaves the checked facts incomplete, so the file is not
    // linted. A check warning does not: it is reported beside the lints.
    let unrelated_check_error = checked.diagnostics.iter().any(|diagnostic| {
        diagnostic.severity == Severity::Error && reported_check_finding(diagnostic)
    });
    if !checked.diagnostics.is_empty()
        && unrelated_check_error
        && (!fix || !relevant_diagnostics.is_empty())
    {
        relevant_diagnostics.extend(checked.diagnostics.iter().cloned());
        return LintWorkspaceRootCheckWork::Complete(vec![LintResult {
            index: 0,
            kind: LintResultKind::Diagnostics {
                status: 2,
                diagnostics: render_diagnostics_with_keys(
                    &relevant_diagnostics,
                    &workspace.sources,
                ),
            },
        }]);
    }

    LintWorkspaceRootCheckWork::Ready(Box::new(LintWorkspaceRootReady {
        reachable,
        relevant_diagnostics,
        checked,
    }))
}

fn lint_checked_workspace_root(
    workspace: &LintWorkspace,
    root: &str,
    ready: Box<LintWorkspaceRootReady>,
    imported_module_ownership: ImportedModuleOwnership<'_>,
    callable_edge_facts: &CallableEdgeFactStore,
    timings: &StageTimings,
) -> LintWorkspaceRootWork {
    let LintWorkspaceRootReady {
        reachable,
        checked,
        ..
    } = *ready;
    let Some(root_module) = workspace.modules.get(root) else {
        return LintWorkspaceRootWork::Complete(Vec::new());
    };
    let checked = Arc::new(checked);
    let mut keys = reachable
        .iter()
        .filter(|key| key.as_str() != root)
        .cloned()
        .collect::<Vec<_>>();
    keys.sort_unstable();
    let mut ordered = vec![root.to_string()];
    ordered.extend(keys);
    let mut pending = Vec::new();
    for key in ordered {
        // A pending signal ends the command, which then writes no file.
        if cancellation_output().is_some() {
            break;
        }
        let Some(module) = workspace.modules.get(&key) else {
            continue;
        };
        let collect_callable_edges = callable_edge_facts.claim(module.source_id);
        if key != root && (is_foreign(&key, module) || !imported_module_ownership.includes(&key)) {
            if collect_callable_edges {
                let view = workspace.module_view(&key);
                let facts = collect_workspace_module_callable_edges(
                    &view,
                    &module.text,
                );
                callable_edge_facts.publish(module.source_id, facts);
            }
            continue;
        }
        let view = if key == root {
            workspace.root_view(&key)
        } else {
            workspace.module_view(&key)
        };
        let mut options = module.config.lint_options.clone();
        options.checked_output = lint_requires_check_output(&options).then(|| Arc::clone(&checked));
        let lint_started = Instant::now();
        let run = if key == root {
            Linter::lint_view_with_callable_edges(
                &view,
                &module.text,
                options,
                collect_callable_edges,
                module.config.line_width,
            )
        } else {
            Linter::lint_module_view_with_callable_edges(
                &view,
                &module.text,
                options,
                collect_callable_edges,
                module.config.line_width,
            )
        };
        timings.record(Stage::Lint, lint_started.elapsed());
        if collect_callable_edges {
            callable_edge_facts.publish(
                module.source_id,
                run.callable_edges
                    .expect("a claimed source walk returns callable edge facts"),
            );
        }
        let mut linted = run.output;
        if !module.diagnostics.is_empty() {
            linted.diagnostics.clear();
        }
        for diagnostic in &module.diagnostics {
            if let Some(code) = migration_lint_code(diagnostic.code) {
                let mut diagnostic = diagnostic.clone();
                diagnostic.severity = Severity::Warning;
                diagnostic.code = Some(code);
                linted.diagnostics.push(diagnostic);
            }
        }
        pending.push((key, linted));
    }

    let mut source_ids = if lint_unused_callable_enabled(&root_module.config.lint_options) {
        reachable
            .iter()
            .filter_map(|key| workspace.modules.get(key).map(|module| module.source_id))
            .collect()
    } else {
        Vec::new()
    };
    if cancellation_output().is_none() {
        let view = workspace.root_view(root);
        for module in view.modules().filter(|module| module.internal) {
            if let Some(source_id) = range_source_id(&workspace.program, module.statements) {
                source_ids.push(source_id);
                let collect = callable_edge_facts.claim(source_id);
                if collect {
                    let module_view = CheckBundleView::for_module(
                        &workspace.program,
                        module.statements,
                        Some(&workspace.sources),
                        Some(source_id),
                    );
                    let source = workspace
                        .sources
                        .get(source_id)
                        .expect("loaded internal module source has source text")
                        .text();
                    callable_edge_facts.publish(
                        source_id,
                        collect_workspace_module_callable_edges(
                            &module_view,
                            source,
                        ),
                    );
                }
            }
        }
    }

    LintWorkspaceRootWork::Pending(LintWorkspaceRootPending {
        source_ids,
        checked_diagnostics: checked.diagnostics.clone(),
        modules: pending,
    })
}

fn collect_workspace_module_callable_edges<'a>(
    view: &CheckBundleView<'a>,
    source: &'a str,
) -> CallableEdgeFacts {
    let options = LintOptions {
        only: Some(vec![DiagnosticCode::LintUnusedCallable]),
        #[cfg(test)]
        function_effect_facts_checked: true,
        ..LintOptions::default()
    };
    Linter::lint_module_view_with_callable_edges(
        view,
        source,
        options,
        true,
        crate::xsht::format::DEFAULT_LINE_WIDTH,
    )
        .callable_edges
        .expect("a claimed source walk returns callable edge facts")
}

fn finish_lint_workspace_root(
    workspace: &LintWorkspace,
    root: &str,
    pending: LintWorkspaceRootPending,
    fix: bool,
    export_diagnostics: &FxHashMap<String, Vec<Diagnostic>>,
    timings: &StageTimings,
) -> Vec<LintResult> {
    let checked_diagnostics = pending.checked_diagnostics;
    let only = workspace.modules[root].config.lint_options.only.as_deref();
    let exact = workspace.modules[root].config.exact;
    let mut results = Vec::new();
    for (key, mut linted) in pending.modules {
        if cancellation_output().is_some() {
            break;
        }
        let Some(module) = workspace.modules.get(&key) else {
            continue;
        };
        if let Some(found) = export_diagnostics.get(&key) {
            linted.diagnostics.extend(found.iter().cloned());
        }
        for diagnostic in checked_diagnostics
            .iter()
            .filter(|diagnostic| diagnostic_mentions_source(diagnostic, module.source_id))
        {
            if let Some(code) = migration_lint_code(diagnostic.code) {
                let mut diagnostic = diagnostic.clone();
                diagnostic.severity = Severity::Warning;
                diagnostic.code = Some(code);
                linted.diagnostics.push(diagnostic);
            }
        }
        // The bundle check judges only the root's spelling; an imported
        // module's grouping is judged against its own text.
        let module_grouping = if key == root {
            Vec::new()
        } else {
            grouping_errors(&workspace.program, module.statements, &module.text)
        };
        if !fix {
            linted.diagnostics.extend(
                checked_diagnostics
                    .iter()
                    .filter(|diagnostic| {
                        reported_check_finding(diagnostic)
                            && diagnostic_mentions_source(diagnostic, module.source_id)
                    })
                    .cloned(),
            );
            linted.diagnostics.extend(module_grouping.iter().cloned());
        }
        let excluded_rules = &module.config.lint_options.excluded_rules;
        linted.diagnostics.retain(|diagnostic| {
            selected_diagnostic(only, exact, diagnostic)
                && !diagnostic
                    .code
                    .is_some_and(|code| excluded_rules.contains(&code))
        });
        // A fix round is judged against every check diagnostic the file had,
        // selected or not: a rewrite may not add one, and one it leaves in
        // place is not new.
        let file_check_diagnostics = checked_diagnostics
            .iter()
            .filter(|diagnostic| diagnostic_mentions_source(diagnostic, module.source_id))
            .chain(&module_grouping)
            .cloned()
            .collect::<Vec<_>>();
        let check_diagnostics = file_check_diagnostics
            .iter()
            .filter(|diagnostic| selected_diagnostic(only, exact, diagnostic))
            .cloned()
            .collect::<Vec<_>>();
        let result = if fix {
            timings.time(Stage::Fix, || {
                lint_workspace_node_with_fixes(
                    results.len(),
                    module,
                    &linted.diagnostics,
                    &check_diagnostics,
                    &file_check_diagnostics,
                    &workspace.sources,
                    key != root,
                )
            })
        } else if linted.diagnostics.is_empty() {
            LintResult {
                index: results.len(),
                kind: LintResultKind::Clean,
            }
        } else {
            LintResult {
                index: results.len(),
                kind: LintResultKind::Diagnostics {
                    status: if linted.diagnostics.iter().any(|diagnostic| {
                        diagnostic.severity == Severity::Error
                            && diagnostic
                                .code
                                .is_some_and(|code| code.family() == DiagnosticFamily::Check)
                    }) {
                        2
                    } else {
                        lint_diagnostics_status(&linted.diagnostics)
                    },
                    diagnostics: render_diagnostics_with_keys(
                        &linted.diagnostics,
                        &workspace.sources,
                    ),
                },
            }
        };
        results.push(result);
    }
    results
}

/// The checker builds a `record.require` migration edit only for the root
/// file, whose text it holds. The workspace holds every imported module's
/// text, so the edit for a call in one of them is built here, from the
/// decision the checker published for that call.
fn offer_module_record_require_fixes(
    checked: &mut xsh::frontend::check::CheckOutput,
    sources: &SourceMap,
) {
    if checked.record_require_migrations.is_empty() {
        return;
    }
    for diagnostic in &mut checked.diagnostics {
        if diagnostic.code != Some(DiagnosticCode::CheckRemovedRecordRequire)
            || !diagnostic.fix_hints.is_empty()
        {
            continue;
        }
        // The diagnostic's one label is the call.
        let Some(call) = diagnostic.labels.first().map(|label| label.span) else {
            continue;
        };
        let fix = checked
            .record_require_migrations
            .get(&call)
            .zip(sources.get(call.source_id))
            .and_then(|(migration, file)| migration.fix(call, file.text()));
        diagnostic.fix_hints.extend(fix);
    }
}

/// Validate the complete rewritten import graph before publishing any migration
/// edit. Multiple entries may share a module; each source is emitted once.
fn migrate_workspace_syntax(
    workspace: &LintWorkspace,
    root: &str,
    reachable: &FxHashSet<String>,
    linted_modules: &Mutex<FxHashSet<String>>,
    checked_diagnostics: &[Diagnostic],
) -> Vec<LintResult> {
    let failure = |diagnostics: Vec<RenderedDiagnostic>, stderr: String, status| {
        vec![LintResult {
            index: 0,
            kind: LintResultKind::FixDiagnostics {
                status,
                diagnostics,
                stderr,
            },
        }]
    };
    let mut rewritten = FxHashMap::default();
    let mut sources = SourceMap::new();
    let mut builder = ArenaProgramBuilder::with_token_capacity(4096);
    let mut loader = ModuleLoader::new(&mut sources, &mut builder);
    for key in reachable {
        let module = &workspace.modules[key];
        let mut migration_diagnostics = module.diagnostics.clone();
        migration_diagnostics.extend(
            checked_diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic_mentions_source(diagnostic, module.source_id)
                        && migration_lint_code(diagnostic.code).is_some()
                })
                .cloned(),
        );
        let text = if migration_diagnostics.is_empty() || module.config.foreign {
            module.text.clone()
        } else {
            let fixes = collect_fix_spans_for_source(&migration_diagnostics, module.source_id);
            let edits = fixes
                .into_iter()
                .map(|(start, end, replacement)| SourceEdit {
                    start,
                    end,
                    replacement,
                })
                .collect::<Vec<_>>();
            match apply_cst_guarded_edits(
                &module.path.to_string_lossy(),
                &module.text,
                &edits,
            ) {
                Ok(Some(text)) => text,
                Ok(None) | Err(_) => {
                    let mut diagnostics = migration_diagnostics;
                    for diagnostic in &mut diagnostics {
                        diagnostic.severity = Severity::Warning;
                        diagnostic.code = migration_lint_code(diagnostic.code);
                    }
                    return failure(
                        render_diagnostics_with_keys(&diagnostics, &workspace.sources),
                        String::new(),
                        1,
                    );
                }
            }
        };
        if text != module.text {
            rewritten.insert(key.clone(), text.clone());
        }
        loader.set_source_override(key.clone(), text.into_bytes());
    }
    let root_module = &workspace.modules[root];
    loader.load(
        root_module.path.clone(),
        root_module.text.as_bytes().to_vec(),
        root_module.module_roots.clone(),
    );
    let configs_by_key = workspace
        .modules
        .iter()
        .map(|(key, module)| (key.clone(), module.config.clone()))
        .collect::<FxHashMap<_, _>>();
    let (modules, config_errors, _) = workspace_modules(loader.finish(), |key, module| {
        configs_by_key.get(key).cloned().ok_or_else(|| {
            format!(
                "no resolved lint configuration for '{}'",
                module.path.display()
            )
        })
    });
    if !config_errors.is_empty() {
        return failure(Vec::new(), config_errors.concat(), 2);
    }
    let program = builder.finish();
    let candidate = LintWorkspace::new(
        sources,
        program,
        modules,
        vec![root.to_string()],
        Vec::new(),
    );
    let diagnostics = candidate
        .modules
        .values()
        .filter(|module| !module.config.foreign)
        .flat_map(|module| module.diagnostics.iter().cloned())
        .collect::<Vec<_>>();
    if !diagnostics.is_empty() {
        return failure(
            render_diagnostics_with_keys(&diagnostics, &candidate.sources),
            String::new(),
            2,
        );
    }
    let checked = candidate
        .check_session(candidate.type_program())
        .check(
            candidate.modules[root].statements,
            candidate.modules[root].source_id,
            CheckOptions::default(),
        );
    if !checked.diagnostics.is_empty() {
        return failure(
            render_diagnostics_with_keys(&checked.diagnostics, &candidate.sources),
            String::new(),
            2,
        );
    }
    let mut keys = rewritten.keys().cloned().collect::<Vec<_>>();
    keys.sort_unstable();
    let mut emitted = linted_modules
        .lock()
        .expect("linted module set mutex poisoned");
    keys.into_iter()
        .filter_map(|key| {
            if !emitted.insert(key.clone()) {
                return None;
            }
            Some(LintResult {
                index: 0,
                kind: LintResultKind::Write {
                    file: workspace.modules[&key].path.to_string_lossy().into_owned(),
                    text: rewritten.remove(&key).unwrap(),
                    status: 0,
                    diagnostics: Vec::new(),
                    stderr: String::new(),
                },
            })
        })
        .collect()
}

fn worker_count_for_parallelism(file_count: usize, available: usize) -> usize {
    if file_count == 0 {
        return 0;
    }
    available.clamp(1, file_count.min(4))
}

/// Select entry roots from the candidate-file graph. Explicit file arguments
/// are always roots; directory discovery starts at files with no inbound edge,
/// then chooses one stable representative for each otherwise-unreachable
/// source component in the uncovered import graph.
fn select_lint_roots(
    candidates: &[String],
    modules: &FxHashMap<String, WorkspaceModule>,
    explicit: &FxHashSet<String>,
) -> Vec<String> {
    let candidate_set = candidates.iter().cloned().collect::<FxHashSet<_>>();
    let mut roots = explicit.iter().cloned().collect::<FxHashSet<_>>();
    let mut incoming = FxHashMap::<String, usize>::default();
    for key in candidates {
        incoming.entry(key.clone()).or_insert(0);
        if let Some(module) = modules.get(key) {
            for target in module
                .imports
                .iter()
                .filter_map(|import| import.target.as_ref())
            {
                if candidate_set.contains(target) {
                    *incoming.entry(target.clone()).or_insert(0) += 1;
                }
            }
        }
    }
    roots.extend(
        candidates
            .iter()
            .filter(|key| incoming.get(*key).copied().unwrap_or(0) == 0)
            .cloned(),
    );

    let reachable = reachable_keys(&roots, modules);
    let remaining = candidates
        .iter()
        .map(String::as_str)
        .filter(|key| !reachable.contains(*key))
        .collect::<FxHashSet<_>>();
    let edges = remaining
        .iter()
        .map(|&key| {
            let targets = modules
                .get(key)
                .into_iter()
                .flat_map(|module| &module.imports)
                .filter_map(|import| import.target.as_deref())
                .filter(|target| remaining.contains(*target))
                .collect();
            (key, targets)
        })
        .collect();
    roots.extend(uncovered_lint_roots(&edges).into_iter().map(str::to_owned));
    let mut roots = roots.into_iter().collect::<Vec<_>>();
    roots.sort_unstable();
    roots
}

// Reverse DFS finish order visits source SCCs before their dependencies.
// An outgoing traversal then covers each source SCC and everything below it.
fn uncovered_lint_roots<'a>(edges: &FxHashMap<&'a str, Vec<&'a str>>) -> Vec<&'a str> {
    let mut keys = edges.keys().copied().collect::<Vec<_>>();
    keys.sort_unstable();
    let mut seen = FxHashSet::default();
    let mut finished = Vec::new();
    for key in keys {
        let mut pending = vec![(key, false)];
        while let Some((key, exiting)) = pending.pop() {
            if exiting {
                finished.push(key);
            } else if seen.insert(key) {
                pending.push((key, true));
                pending.extend(edges[key].iter().rev().map(|&target| (target, false)));
            }
        }
    }

    seen.clear();
    let mut roots = Vec::new();
    for key in finished.into_iter().rev() {
        if seen.contains(key) {
            continue;
        }
        roots.push(key);
        let mut pending = vec![key];
        while let Some(key) = pending.pop() {
            if seen.insert(key) {
                pending.extend(edges[key].iter().copied());
            }
        }
    }
    roots
}

#[cfg(test)]
mod root_selection_tests {
    use super::*;

    #[test]
    fn uncovered_lint_roots_cover_shared_dependencies_without_extra_roots() {
        let edges = [
            ("leaf", vec![]),
            ("left", vec!["left_peer", "leaf"]),
            ("left_peer", vec!["left"]),
            ("right", vec!["right", "leaf"]),
        ]
        .into_iter()
        .collect();
        let mut roots = uncovered_lint_roots(&edges);
        roots.sort_unstable();
        assert_eq!(roots, ["left", "right"]);
        assert!(uncovered_lint_roots(&FxHashMap::default()).is_empty());
    }
}

fn reachable_keys(
    roots: &FxHashSet<String>,
    modules: &FxHashMap<String, WorkspaceModule>,
) -> FxHashSet<String> {
    let mut reachable = FxHashSet::default();
    let mut pending = roots.iter().cloned().collect::<Vec<_>>();
    while let Some(key) = pending.pop() {
        if !reachable.insert(key.clone()) {
            continue;
        }
        if let Some(module) = modules.get(&key) {
            pending.extend(
                module
                    .imports
                    .iter()
                    .filter_map(|import| import.target.clone()),
            );
        }
    }
    reachable
}

impl LintWorkspace {
    fn new(
        sources: SourceMap,
        program: ArenaProgram,
        modules: FxHashMap<String, WorkspaceModule>,
        roots: Vec<String>,
        input_errors: Vec<String>,
    ) -> Self {
        Self {
            sources: Arc::new(sources),
            program: Arc::new(program),
            type_program: std::sync::OnceLock::new(),
            check_session: std::sync::OnceLock::new(),
            modules,
            roots,
            input_errors,
        }
    }

    fn type_program(&self) -> Arc<ArenaProgram> {
        self.type_program
            .get_or_init(|| {
                let mut program = self.program.as_ref().clone();
                // Type references share the arena; entry bundles own module membership.
                // Keeping every root as a module would qualify its local enum constructors.
                program.modules.clear();
                Arc::new(program)
            })
            .clone()
    }

    fn check_session(
        &self,
        type_program: Arc<ArenaProgram>,
    ) -> &xsh::frontend::check::CheckSession {
        self.check_session.get_or_init(|| {
            xsh::frontend::check::CheckSession::new_with_type_program(
                self.program.clone(),
                self.sources.clone(),
                type_program,
            )
        })
    }

    fn reachable_modules(&self, root: &str) -> FxHashSet<String> {
        reachable_keys(&[root.to_string()].into_iter().collect(), &self.modules)
    }

    fn root_view(&self, root: &str) -> CheckBundleView<'_> {
        let module = &self.modules[root];
        CheckBundleView::for_root(
            &self.program,
            module.statements,
            Some(&self.sources),
            Some(module.source_id),
        )
    }

    fn module_view(&self, key: &str) -> CheckBundleView<'_> {
        let module = &self.modules[key];
        CheckBundleView::for_module(
            &self.program,
            module.statements,
            Some(&self.sources),
            Some(module.source_id),
        )
    }

    fn export_modules(&self) -> Vec<ExportModule<'_>> {
        self.modules
            .iter()
            .map(|(key, module)| {
                let options = &module.config.lint_options;
                ExportModule {
                    key: key.as_str(),
                    path: &module.path,
                    source_id: module.source_id,
                    text: &module.text,
                    statements: module.statements,
                    imports: &module.imports,
                    test_file: options.native_test_file,
                    public_api: module.config.public_api,
                    enabled: options.dead_code
                        && !is_foreign(key, module)
                        && !options
                            .excluded_rules
                            .contains(&DiagnosticCode::LintUnusedExport),
                }
            })
            .collect()
    }
}

/// Analyze exports across every loaded module. The rule is off in a module
/// whose configuration excludes `[dead-code]` or names `lint.unused-export`,
/// but that module's own references still keep other modules' exports live.
fn workspace_export_diagnostics(
    workspace: &LintWorkspace,
    only: Option<&[DiagnosticCode]>,
) -> FxHashMap<String, Vec<Diagnostic>> {
    let modules = workspace.export_modules();
    if !modules.iter().any(|module| module.enabled) {
        return FxHashMap::default();
    }
    let include_reduced_use =
        only.is_some_and(|only| only.contains(&DiagnosticCode::LintUnusedExport));
    export_analysis::unused_export_diagnostics(&workspace.program, &modules, include_reduced_use)
}

fn callable_reachability_sources(workspace: &LintWorkspace) -> FxHashSet<SourceId> {
    let mut sources = FxHashSet::default();
    for root in &workspace.roots {
        let Some(root_module) = workspace.modules.get(root) else {
            continue;
        };
        if !lint_unused_callable_enabled(&root_module.config.lint_options) {
            continue;
        }
        for key in workspace.reachable_modules(root) {
            if let Some(module) = workspace.modules.get(&key) {
                sources.insert(module.source_id);
            }
        }
        let view = workspace.root_view(root);
        for module in view.modules().filter(|module| module.internal) {
            if let Some(source_id) = range_source_id(&workspace.program, module.statements) {
                sources.insert(source_id);
            }
        }
    }
    sources
}

/// A check diagnostic `xsht lint` reports as the checker's own finding: not
/// one a lint code stands for.
fn reported_check_finding(diagnostic: &Diagnostic) -> bool {
    migration_lint_code(diagnostic.code).is_none()
        && diagnostic.code != Some(DiagnosticCode::CheckRemovedMembership)
}

fn diagnostic_mentions_source(diagnostic: &Diagnostic, source_id: SourceId) -> bool {
    diagnostic
        .span
        .is_some_and(|span| span.source_id == source_id)
        || diagnostic
            .labels
            .iter()
            .any(|label| label.span.source_id == source_id)
        || diagnostic
            .fix_hints
            .iter()
            .any(|hint| hint.span.is_some_and(|span| span.source_id == source_id))
}

fn lint_workspace_node_with_fixes(
    index: usize,
    module: &WorkspaceModule,
    lint_diagnostics: &[Diagnostic],
    check_diagnostics: &[Diagnostic],
    file_check_diagnostics: &[Diagnostic],
    sources: &SourceMap,
    is_module: bool,
) -> LintResult {
    let mut fixes = collect_selected_fix_spans_for_source(lint_diagnostics, module.source_id, &module.config);
    fixes.extend(collect_selected_fix_spans_for_source(
        check_diagnostics,
        module.source_id,
        &module.config,
    ));
    if fixes.is_empty() {
        let mut diagnostics = render_diagnostics_with_keys(check_diagnostics, sources);
        diagnostics.extend(render_diagnostics_with_keys(lint_diagnostics, sources));
        if diagnostics.is_empty() {
            return LintResult {
                index,
                kind: LintResultKind::Clean,
            };
        }
        let status = if check_diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == Severity::Error && reported_check_finding(diagnostic)
        }) {
            2
        } else {
            lint_diagnostics_status(check_diagnostics.iter().chain(lint_diagnostics.iter()))
        };
        return LintResult {
            index,
            kind: LintResultKind::FixDiagnostics {
                status,
                diagnostics,
                stderr: String::new(),
            },
        };
    }

    let config = &module.config;
    let fixed = match apply_cst_fixes(
        &module.path.to_string_lossy(),
        &module.text,
        &fixes,
        config,
        file_check_diagnostics,
        is_module,
    ) {
        Ok(Some(fixed)) => fixed,
        Ok(None) => {
            return LintResult {
                index,
                kind: LintResultKind::FixDiagnostics {
                    status: 1,
                    diagnostics: render_diagnostics_with_keys(lint_diagnostics, sources),
                    stderr: unapplied_fixes_reason(&module.path.to_string_lossy()),
                },
            };
        }
        Err(stderr) => {
            return LintResult {
                index,
                kind: LintResultKind::FixDiagnostics {
                    status: 2,
                    diagnostics: Vec::new(),
                    stderr,
                },
            };
        }
    };
    let final_text = fixed.text;
    let remaining = fixed.diagnostics;
    if final_text == module.text {
        return LintResult {
            index,
            kind: LintResultKind::FixDiagnostics {
                status: if remaining.is_empty() { 0 } else { 2 },
                diagnostics: remaining,
                stderr: String::new(),
            },
        };
    }
    LintResult {
        index,
        kind: LintResultKind::Write {
            file: module.path.to_string_lossy().into_owned(),
            text: final_text,
            status: if remaining.is_empty() { 0 } else { 2 },
            diagnostics: remaining,
            stderr: String::new(),
        },
    }
}

fn resolve_command_signatures(
    tool_config: &FileToolConfig,
    config_cache: &ConfigCache,
) -> Result<Vec<crate::xsht::lint::CommandSignature>, String> {
    use crate::xsht::lint::{CommandSignature, SignatureShape};
    tool_config
        .config
        .command_signatures
        .iter()
        .map(|configured| {
            let shape = match &configured.applet {
                Some(applet) => {
                    let path = tool_config.config_dir.join(applet);
                    let contract = config_cache
                        .applet_contract(&path, &tool_config.module_roots())
                        .map_err(|error| format!("[command-signature.{}] applet: {error}", configured.name))?;
                    SignatureShape::Applet(contract)
                }
                None => SignatureShape::Flags {
                    flags: configured.flags.clone(),
                    value_flags: configured.value_flags.clone(),
                },
            };
            Ok(CommandSignature {
                name: configured.name.clone(),
                reviewed_version: configured.reviewed_version.clone(),
                pinned_version: configured.pinned_version.clone(),
                complete: configured.complete,
                shape,
            })
        })
        .collect()
}

fn lint_config_for_file(
    file: &str,
    runless: bool,
    config_cache: &ConfigCache,
) -> Result<ResolvedLintConfig, String> {
    let tool_config = FileToolConfig::new(config_cache.nearest_config_for_file(Path::new(file))?);
    let line_width = tool_config.line_width();
    let module_roots = tool_config.module_roots();
    let configured_return_annotations = tool_config
        .config
        .check
        .annotate
        .as_ref()
        .and_then(|classes| {
            super::check::AnnotationPolicy::from_names(classes.iter().map(String::as_str)).ok()
        })
        .is_some_and(super::check::AnnotationPolicy::annotates_returns);
    let native_test_file = Path::new(file).canonicalize().ok().is_some_and(|file| {
        let roots = if tool_config.config.test_roots.is_empty() {
            vec!["tests".to_owned()]
        } else {
            tool_config.config.test_roots.clone()
        };
        roots.iter().any(|root| {
            tool_config
                .config_dir
                .join(root)
                .canonicalize()
                .ok()
                .is_some_and(|root| file.starts_with(root))
        })
    });
    let command_signatures = resolve_command_signatures(&tool_config, config_cache)?;
    let lint_options = LintOptions {
        native_test_file,
        prefer_inferred_pure_returns: tool_config.config.lint.prefer_inferred_pure_returns,
        prefer_inferred_private_effects: tool_config.config.lint.prefer_inferred_private_effects,
        prefer_env_string: tool_config.config.lint.prefer_env_string,
        prefer_item_shorthand: tool_config.config.lint.prefer_item_shorthand,
        prefer_tempdir_scope: tool_config.config.lint.prefer_tempdir_scope,
        #[cfg(test)]
        message_payload_constructors: None,
        prefer_text_pattern: tool_config.config.lint.prefer_text_pattern,
        prefer_inferred_proc_returns: tool_config.config.lint.prefer_inferred_proc_returns,
        annotation_policy_writes_returns: configured_return_annotations,
        prefer_set: tool_config.config.lint.prefer_set,
        return_proof: Some(crate::xsht::lint::ReturnProofContext {
            file: file.to_string(),
            module_roots: module_roots.clone(),
        }),
        runless,
        runless_except: tool_config.config.lint.runless_except,
        command_signatures,
        interactive_command_replacement: None,
        checked_output: None,
        #[cfg(test)]
        function_return_types: Default::default(),
        #[cfg(test)]
        expr_types: Default::default(),
        #[cfg(test)]
        proven_nonnull_fallback_receivers: Default::default(),
        #[cfg(test)]
        requirement_targets: Default::default(),
        #[cfg(test)]
        requirement_expected_targets: Default::default(),
        #[cfg(test)]
        statement_positions: Default::default(),
        #[cfg(test)]
        callable_effects: Default::default(),
        #[cfg(test)]
        function_effect_facts: Default::default(),
        #[cfg(test)]
        function_effect_facts_checked: false,
        #[cfg(test)]
        assertion_effect_spans: Default::default(),
        #[cfg(test)]
        statement_expression_spans: Default::default(),
        #[cfg(test)]
        propagating_statements: Default::default(),
        #[cfg(test)]
        discardable_bindings: Default::default(),
        #[cfg(test)]
        redundant_condition_propagations: Default::default(),
        #[cfg(test)]
        unvalidated_command_vectors: Default::default(),
        #[cfg(test)]
        membership_migration_spans: Default::default(),
        #[cfg(test)]
        standard_call_spans: Default::default(),
        #[cfg(test)]
        statically_resolved_call_spans: Default::default(),
        #[cfg(test)]
        definitely_exiting_block_spans: Default::default(),
        #[cfg(test)]
        redundant_variant_qualifiers: Default::default(),
        dead_code: !is_path_excluded(
            &tool_config.config_dir,
            Path::new(file),
            &tool_config.config.dead_code.exclude,
        ),
        only: None,
        excluded_rules: tool_config
            .config
            .lint_rule_excludes
            .iter()
            .filter(|rule| {
                is_path_excluded(&tool_config.config_dir, Path::new(file), &rule.exclude)
            })
            .map(|rule| rule.rule)
            .collect(),
    };
    Ok(ResolvedLintConfig {
        lint_options,
        exact: false,
        line_width,
        module_roots,
        public_api: is_path_excluded(
            &tool_config.config_dir,
            Path::new(file),
            &tool_config.config.dead_code.public_api,
        ),
        foreign: false,
    })
}

#[cfg(test)]
#[allow(clippy::single_call_fn)]
fn lint_one_file_with_fixes(
    index: usize,
    file: &str,
    text: String,
    config: &ResolvedLintConfig,
) -> LintResult {
    let symbols = SymbolOwner::new();
    let mut checked_program = symbols.with_current(|| {
        xsh::frontend::load::parse_load_check_text(
            file,
            text.clone(),
            config.module_roots.clone(),
            CheckOptions::default(),
        )
    });
    if !checked_program.parsed.diagnostics.is_empty() {
        return LintResult {
            index,
            kind: LintResultKind::FixDiagnostics {
                status: 2,
                diagnostics: render_diagnostics_with_keys(
                    &checked_program.parsed.diagnostics,
                    &checked_program.sources,
                ),
                stderr: String::new(),
            },
        };
    }
    let checked = std::sync::Arc::new(
        checked_program
            .checked
            .take()
            .expect("checked program after clean parse"),
    );
    let mut lint_options = config.lint_options.clone();
    lint_options.checked_output = lint_requires_check_output(&lint_options)
        .then(|| std::sync::Arc::clone(&checked));
    let linted = Linter::lint_with_line_width(
        &checked_program.parsed.arena,
        &text,
        lint_options,
        config.line_width,
    );

    let mut ast_fixes = collect_fix_spans(&linted.diagnostics);
    ast_fixes.extend(collect_fix_spans(&checked.diagnostics));
    if ast_fixes.is_empty() {
        if linted.diagnostics.is_empty() {
            return LintResult {
                index,
                kind: if checked.diagnostics.is_empty() {
                    LintResultKind::Clean
                } else {
                    LintResultKind::FixDiagnostics {
                        status: 2,
                        diagnostics: render_diagnostics_with_keys(
                            &checked.diagnostics,
                            &checked_program.sources,
                        ),
                        stderr: String::new(),
                    }
                },
            };
        }
        let status = if checked.diagnostics.is_empty() {
            lint_diagnostics_status(&linted.diagnostics)
        } else {
            2
        };
        let mut diagnostics =
            render_diagnostics_with_keys(&checked.diagnostics, &checked_program.sources);
        diagnostics.extend(render_diagnostics_with_keys(
            &linted.diagnostics,
            &checked_program.sources,
        ));
        return LintResult {
            index,
            kind: LintResultKind::FixDiagnostics {
                status,
                diagnostics,
                stderr: String::new(),
            },
        };
    }

    let fixed = match apply_cst_fixes(file, &text, &ast_fixes, config, &checked.diagnostics, false)
    {
        Ok(Some(fixed)) => fixed,
        Ok(None) => {
            return LintResult {
                index,
                kind: LintResultKind::FixDiagnostics {
                    status: 1,
                    diagnostics: render_diagnostics_with_keys(
                        &linted.diagnostics,
                        &checked_program.sources,
                    ),
                    stderr: unapplied_fixes_reason(file),
                },
            };
        }
        Err(stderr) => {
            return LintResult {
                index,
                kind: LintResultKind::FixDiagnostics {
                    status: 2,
                    diagnostics: Vec::new(),
                    stderr,
                },
            };
        }
    };
    let final_text = fixed.text;
    let remaining_check_diagnostics = fixed.diagnostics;

    if final_text == text {
        if remaining_check_diagnostics.is_empty() {
            LintResult {
                index,
                kind: LintResultKind::Clean,
            }
        } else {
            LintResult {
                index,
                kind: LintResultKind::FixDiagnostics {
                    status: 2,
                    diagnostics: remaining_check_diagnostics,
                    stderr: String::new(),
                },
            }
        }
    } else {
        LintResult {
            index,
            kind: LintResultKind::Write {
                file: file.to_string(),
                text: final_text,
                status: if remaining_check_diagnostics.is_empty() {
                    0
                } else {
                    2
                },
                diagnostics: remaining_check_diagnostics,
                stderr: String::new(),
            },
        }
    }
}

/// Why a file's shown fixes were all left unapplied. The one cause besides
/// a pending signal, which ends the command with its own output, is that each
/// replaced text holds a comment its replacement would not keep.
fn unapplied_fixes_reason(file: &str) -> String {
    if cancellation_output().is_some() {
        return String::new();
    }
    format!(
        "xsht: no fix was applied to {file}: each fix replaces text holding a comment that it would not keep\n"
    )
}

fn validate_fixed_text(
    file: &str,
    text: &str,
    config: &ResolvedLintConfig,
    original_check_diagnostics: &[Diagnostic],
) -> Result<Vec<RenderedDiagnostic>, FixedTextValidationError> {
    let context = fixed_text_proof_context(file, config);
    let snapshot = LintProbeTransport::loaded(&context, text, CheckOptions::default())
        .expect("single-entry fixed-text checks always return the entry");
    if !snapshot.parse_diagnostics.is_empty() {
        let sources = snapshot.sources.as_ref().expect("loaded probe has source map");
        return Err(FixedTextValidationError::Diagnostics(
            render_diagnostics_with_keys(
                &snapshot.parse_diagnostics,
                sources,
            ),
        ));
    }
    let checked = snapshot
        .checked
        .as_ref()
        .expect("checked program after clean parse");
    if !check_diagnostics_are_preserved(original_check_diagnostics, &checked.diagnostics) {
        let diagnostics = if checked.diagnostics.is_empty() {
            original_check_diagnostics
        } else {
            &checked.diagnostics
        };
        let sources = snapshot.sources.as_ref().expect("loaded probe has source map");
        return Err(FixedTextValidationError::Diagnostics(
            render_diagnostics_with_keys(diagnostics, sources),
        ));
    }
    let only = config.lint_options.only.as_deref();
    let selected = checked
        .diagnostics
        .iter()
        .filter(|diagnostic| selected_diagnostic(only, config.exact, diagnostic))
        .cloned()
        .collect::<Vec<_>>();
    Ok(render_diagnostics_with_keys(
        &selected,
        snapshot.sources.as_ref().expect("loaded probe has source map"),
    ))
}

fn fixed_text_proof_context(
    file: &str,
    config: &ResolvedLintConfig,
) -> crate::xsht::lint::ReturnProofContext {
    config
        .lint_options
        .return_proof
        .clone()
        .unwrap_or_else(|| crate::xsht::lint::ReturnProofContext {
            file: file.to_owned(),
            module_roots: config.module_roots.clone(),
        })
}

fn apply_cst_fixes(
    file: &str,
    text: &str,
    fixes: &[(usize, usize, String)],
    config: &ResolvedLintConfig,
    original_check_diagnostics: &[Diagnostic],
    is_module: bool,
) -> Result<Option<ValidatedFixedText>, String> {
    let migrating_syntax = Parser::parse_source_arena_only(SourceId::new(0), text)
        .diagnostics
        .iter()
        .any(|diagnostic| migration_lint_code(diagnostic.code).is_some());
    let only = config.lint_options.only.as_deref();
    let mut candidate = text.to_owned();
    let mut original_check_diagnostics = original_check_diagnostics.to_vec();
    // The checker cannot judge the uses of a module the file does not import.
    // The import is added alone, and the later rounds answer to what the
    // checker then finds.
    let imports = original_check_diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckMissingImport))
        .flat_map(|diagnostic| &diagnostic.fix_hints)
        .filter_map(|hint| Some((hint.span?.start(), hint.span?.end(), hint.replacement.clone()?)))
        .filter(|import| fixes.contains(import))
        .collect::<Vec<_>>();
    let mut importing = !imports.is_empty();
    let before_import = importing.then(|| original_check_diagnostics.clone());
    let mut fixes = if importing { imports } else { fixes.to_vec() };
    let mut seen = FxHashSet::default();
    seen.insert(candidate.clone());
    let mut remaining_diagnostics = None;
    // Outer edits can expose safe inner edits. Every round uses fresh checked
    // facts and source spans; a rejected round never reaches the filesystem.
    for _ in 0..64 {
        // A pending signal ends the command, which then writes no file.
        if cancellation_output().is_some() {
            return Ok(None);
        }
        let edits = fixes
            .iter()
            .map(|(start, end, replacement)| SourceEdit {
                start: *start,
                end: *end,
                replacement: replacement.clone(),
            })
            .collect::<Vec<_>>();
        let next = apply_cst_guarded_edits(file, &candidate, &edits)?;
        let Some(next) = next else {
            return Ok(None);
        };
        if next == candidate {
            let diagnostics = match remaining_diagnostics {
                Some(diagnostics) => diagnostics,
                None => {
                    match validate_fixed_text(file, &candidate, config, &original_check_diagnostics)
                    {
                        Ok(diagnostics) => diagnostics,
                        Err(FixedTextValidationError::Diagnostics(diagnostics)) => {
                            return Err(diagnostics
                                .into_iter()
                                .map(|diagnostic| diagnostic.text)
                                .collect());
                        }
                    }
                }
            };
            return Ok(Some(ValidatedFixedText {
                text: candidate,
                diagnostics,
            }));
        }
        if !seen.insert(next.clone()) {
            return Err(format!("xsht: safe fixes for {file} do not converge\n"));
        }
        candidate = next;
        let context = fixed_text_proof_context(file, config);
        let mut snapshot = LintProbeTransport::loaded(
            &context,
            &candidate,
            CheckOptions::default(),
        )
        .expect("single-entry fixed-text checks always return the entry");
        let sources = snapshot
            .sources
            .as_ref()
            .expect("loaded probe has source map")
            .clone();
        if !snapshot.parse_diagnostics.is_empty() {
            return Err(DiagnosticRenderer::new().render(&snapshot.parse_diagnostics, &sources));
        }
        let checked = std::sync::Arc::new(
            snapshot
                .checked
                .take()
                .expect("checked program after clean parse"),
        );
        if std::mem::take(&mut importing) {
            original_check_diagnostics.clone_from(&checked.diagnostics);
        } else if !check_diagnostics_are_preserved(&original_check_diagnostics, &checked.diagnostics) {
            return Err(DiagnosticRenderer::new().render(&checked.diagnostics, &sources));
        }
        // Only the selected codes are reported, and what an added import let the
        // checker find; the rest of the file's check diagnostics were there
        // before and are not this run's subject.
        let mut known = before_import.as_deref().map(check_diagnostic_counts);
        let mut selected_checks = checked.diagnostics.clone();
        selected_checks.retain(|diagnostic| {
            let revealed = known.as_mut().is_some_and(|known| !take_known_check_diagnostic(known, diagnostic));
            revealed || selected_diagnostic(only, config.exact, diagnostic)
        });
        remaining_diagnostics = Some(render_diagnostics_with_keys(&selected_checks, &sources));
        selected_checks.retain(|diagnostic| selected_diagnostic(only, config.exact, diagnostic));
        if migrating_syntax {
            return Ok(Some(ValidatedFixedText {
                text: candidate,
                diagnostics: remaining_diagnostics.unwrap(),
            }));
        }
        let mut options = config.lint_options.clone();
        options.checked_output = lint_requires_check_output(&options)
            .then(|| std::sync::Arc::clone(&checked));
        options.return_proof = Some(context);
        let linted = if is_module {
            Linter::lint_module_with_line_width(
                &snapshot.program,
                &candidate,
                options,
                config.line_width,
            )
        } else {
            Linter::lint_with_line_width(
                &snapshot.program,
                &candidate,
                options,
                config.line_width,
            )
        };
        fixes = collect_selected_fix_spans_for_source(&linted.diagnostics, snapshot.source_id, config);
        fixes.extend(collect_selected_fix_spans_for_source(
            &selected_checks,
            snapshot.source_id,
            config,
        ));
        if fixes.is_empty() {
            return Ok(Some(ValidatedFixedText {
                text: candidate,
                diagnostics: remaining_diagnostics.unwrap(),
            }));
        }
    }
    Err(format!(
        "xsht: safe fixes for {file} exceeded the convergence limit\n"
    ))
}

fn render_diagnostics_with_keys(
    diagnostics: &[Diagnostic],
    sources: &SourceMap,
) -> Vec<RenderedDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| RenderedDiagnostic {
            key: diagnostic_key(diagnostic, sources),
            severity: diagnostic.severity,
            text: DiagnosticRenderer::new().render(std::slice::from_ref(diagnostic), sources),
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::single_call_fn)]
fn collect_fix_spans(diagnostics: &[Diagnostic]) -> Vec<(usize, usize, String)> {
    collect_fix_spans_by_code(diagnostics, |_| true)
}

fn collect_fix_spans_for_source(
    diagnostics: &[Diagnostic],
    source_id: SourceId,
) -> Vec<(usize, usize, String)> {
    collect_fix_spans_filtered(
        diagnostics,
        |_| true,
        |_, hint| hint.span.is_some_and(|span| span.source_id == source_id),
    )
}

fn collect_selected_fix_spans_for_source(
    diagnostics: &[Diagnostic],
    source_id: SourceId,
    config: &ResolvedLintConfig,
) -> Vec<(usize, usize, String)> {
    collect_fix_spans_filtered(
        diagnostics,
        |_| true,
        |diagnostic, hint| hint.span.is_some_and(|span| span.source_id == source_id)
            && selected_fix_hint(config.lint_options.only.as_deref(), config.exact, diagnostic, hint),
    )
}

#[cfg(test)]
fn collect_fix_spans_by_code(
    diagnostics: &[Diagnostic],
    include: impl Fn(&Diagnostic) -> bool,
) -> Vec<(usize, usize, String)> {
    collect_fix_spans_filtered(diagnostics, include, |_, _| true)
}

fn collect_fix_spans_filtered(
    diagnostics: &[Diagnostic],
    include: impl Fn(&Diagnostic) -> bool,
    include_hint: impl Fn(&Diagnostic, &xsh::diagnostic::FixHint) -> bool,
) -> Vec<(usize, usize, String)> {
    let mut fixes: Vec<_> = diagnostics
        .iter()
        .filter(|d| include(d))
        .flat_map(|d| {
            let include_hint = &include_hint;
            d.fix_hints.iter().filter(move |hint| include_hint(d, hint))
        })
        .filter(|h| !h.dangerous)
        .filter_map(|h| {
            let span = h.span?;
            let repl = h.replacement.as_ref()?.clone();
            Some((span.start(), span.end(), repl))
        })
        .collect();
    fixes.sort_unstable_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| left.2.cmp(&right.2))
    });

    let mut non_overlapping: Vec<(usize, usize, String)> = Vec::with_capacity(fixes.len());
    for fix in fixes {
        if non_overlapping
            .last()
            .is_some_and(|(_, end, _)| fix.0 < *end)
        {
            continue;
        }
        non_overlapping.push(fix);
    }
    non_overlapping
}

fn lint_diagnostics_status<'a>(diagnostics: impl IntoIterator<Item = &'a Diagnostic>) -> u8 {
    if diagnostics.into_iter().all(|diagnostic| {
        diagnostic.severity == Severity::Note
            || (diagnostic.severity == Severity::Warning
                && diagnostic.code == Some(DiagnosticCode::LintPathConstructor))
    }) {
        0
    } else {
        1
    }
}

fn check_diagnostic_signature(diagnostic: &Diagnostic) -> String {
    format!(
        "{:?}:{}:{}",
        diagnostic.severity,
        diagnostic.code.map_or("", DiagnosticCode::name),
        diagnostic.message
    )
}

fn check_diagnostics_are_preserved(original: &[Diagnostic], current: &[Diagnostic]) -> bool {
    let mut known = check_diagnostic_counts(original);
    current
        .iter()
        .all(|diagnostic| take_known_check_diagnostic(&mut known, diagnostic))
}

fn check_diagnostic_counts(diagnostics: &[Diagnostic]) -> FxHashMap<String, usize> {
    let mut counts = FxHashMap::default();
    for diagnostic in diagnostics {
        *counts.entry(check_diagnostic_signature(diagnostic)).or_insert(0) += 1;
    }
    counts
}

/// Uses up one counted diagnostic like this one, if any is left.
fn take_known_check_diagnostic(known: &mut FxHashMap<String, usize>, diagnostic: &Diagnostic) -> bool {
    match known.get_mut(&check_diagnostic_signature(diagnostic)) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

#[allow(clippy::single_call_fn)]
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

#[cfg(test)]
mod tests {
    use crate::xsht::cli::lint::{
        CallableEdgeFactStore, ConfigCache, LintResultKind, LintWorkspace, ResolvedLintConfig,
        workspace_modules, apply_cst_fixes, collect_fix_spans, collect_selected_fix_spans_for_source, discover_lint_files,
        lint_config_for_file, lint_one_file_with_fixes, lint_workspace, unapplied_fixes_reason,
    };
    use crate::xsht::cli::timing::StageTimings;
    use crate::xsht::cli::XshConfig;
    use crate::xsht::format::DEFAULT_LINE_WIDTH;
    use crate::xsht::lint::{CallableEdgeFacts, LintOptions};
    use std::fs;
    use std::path::PathBuf;
    use std::thread;
    use tempfile::TempDir;
    use xsh::diagnostic::{Diagnostic, DiagnosticCode, FixHint, Severity};
    use xsh::frontend::load::ModuleLoader;
    use xsh::frontend::source::{SourceId, SourceMap, Span};
    use xsh::frontend::syntax::arena::ArenaProgramBuilder;
    use xsh::frontend::symbols::SymbolOwner;

    fn config() -> ResolvedLintConfig {
        ResolvedLintConfig {
            lint_options: LintOptions::default(),
            exact: false,
            line_width: DEFAULT_LINE_WIDTH,
            module_roots: Vec::<PathBuf>::new(),
            public_api: false,
            foreign: false,
        }
    }

    #[test]
    fn exact_admission_is_per_edit_and_explicit_codes_widen_it() {
        let id = SourceId::new(0);
        let span = |start| Span::new(id, start, start + 1);
        let diagnostic = Diagnostic::error("mixed repair")
            .with_code(DiagnosticCode::CheckUnresolvedName)
            .with_fix_hint(FixHint::replacement(span(0), "exact", "x").exact())
            .with_fix_hint(FixHint::replacement(span(2), "inexact", "y"))
            .with_fix_hint(FixHint::replacement(span(4), "dangerous", "z").exact().dangerous());
        let mut config = config();
        config.exact = true;
        config.lint_options.only = Some(Vec::new());
        assert_eq!(
            collect_selected_fix_spans_for_source(std::slice::from_ref(&diagnostic), id, &config),
            vec![(0, 1, "x".to_owned())],
        );
        config.lint_options.only = Some(vec![DiagnosticCode::CheckUnresolvedName]);
        assert_eq!(
            collect_selected_fix_spans_for_source(&[diagnostic], id, &config),
            vec![(0, 1, "x".to_owned()), (2, 3, "y".to_owned())],
        );
    }

    /// A repaired private clause names exactly its inferred effects, so the
    /// default configuration would go on to delete it. Repair tests stop at
    /// the repaired clause.
    fn repair_config() -> ResolvedLintConfig {
        let mut config = config();
        config.lint_options.prefer_inferred_private_effects = false;
        config
    }

    fn configless_fixture() -> TempDir {
        let fixture = TempDir::new().unwrap();
        fs::write(fixture.path().join("xsht-config.ini"), "").unwrap();
        fixture
    }

    #[test]
    fn explicit_directory_discovery_does_not_expand_parent_includes() {
        let root = TempDir::new().expect("create temp root");
        let project = root.path().join("project");
        fs::create_dir(&project).expect("create project directory");
        fs::write(root.path().join("xsht-config.ini"), "include = extra\n")
            .expect("write parent config");
        let script = project.join("main.xsh");
        fs::write(&script, "let value = 1\n").expect("write script");

        let discovered = discover_lint_files(
            &[project.to_string_lossy().into_owned()],
            &crate::xsht::cli::XshConfig::default(),
        )
        .expect("discover explicit directory");
        assert_eq!(discovered.files, vec![script.to_string_lossy()]);
    }

    #[test]
    fn lint_config_disables_only_dead_code_for_matching_paths() {
        let root = TempDir::new().expect("create config root");
        let snippet = root.path().join("docs/snippets/api/example.xsh");
        fs::create_dir_all(snippet.parent().expect("snippet parent")).expect("create snippet");
        fs::write(
            root.path().join("xsht-config.ini"),
            "[dead-code]\nexclude = docs/snippets/**/*.xsh\n",
        )
        .expect("write config");

        let config = lint_config_for_file(
            snippet.to_str().expect("utf-8 snippet path"),
            false,
            &ConfigCache::default(),
        )
        .expect("resolve lint config");

        assert!(!config.lint_options.dead_code);
        assert!(!config.lint_options.runless);
    }

    #[test]
    fn lint_config_excludes_a_named_rule_for_matching_paths_only() {
        let root = TempDir::new().expect("create config root");
        let snippet = root.path().join("docs/snippets/api/example.xsh");
        let script = root.path().join("main.xsh");
        fs::create_dir_all(snippet.parent().expect("snippet parent")).expect("create snippet");
        fs::write(
            root.path().join("xsht-config.ini"),
            "[lint.prefer-implicit-message]\nexclude = docs/snippets/**/*.xsh\n",
        )
        .expect("write config");
        let excluded_rules = |file: &std::path::Path| {
            lint_config_for_file(
                file.to_str().expect("utf-8 path"),
                false,
                &ConfigCache::default(),
            )
            .expect("resolve lint config")
            .lint_options
            .excluded_rules
        };

        assert_eq!(
            excluded_rules(&snippet),
            vec![DiagnosticCode::LintPreferImplicitMessage]
        );
        assert_eq!(excluded_rules(&script), Vec::new());
    }

    #[test]
    fn lint_worker_count_respects_available_cpus_roots_and_four_worker_bound() {
        for (roots, available, expected) in [
            (0, 8, 0),
            (1, 8, 1),
            (16, 1, 1),
            (16, 2, 2),
            (16, 4, 4),
            (16, 64, 4),
            (3, 8, 3),
        ] {
            assert_eq!(
                super::worker_count_for_parallelism(roots, available),
                expected,
                "{roots} roots with {available} available CPUs"
            );
        }
    }

    #[test]
    fn lint_module_owner_planning_skips_failed_roots_and_retains_prior_owners() {
        let roots = ["a_entry.xsh", "b_entry.xsh", "c_entry.xsh"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let later_reachable = ["b_entry.xsh", "helper.xsh"]
            .into_iter()
            .map(str::to_string)
            .collect::<rustc_hash::FxHashSet<_>>();
        let last_reachable = ["c_entry.xsh", "helper.xsh"]
            .into_iter()
            .map(str::to_string)
            .collect::<rustc_hash::FxHashSet<_>>();
        let mut previously_owned = rustc_hash::FxHashSet::default();

        let owners = super::plan_imported_module_owners(
            &roots,
            [(1, &later_reachable), (2, &last_reachable)],
            &mut previously_owned,
        );
        assert_eq!(
            owners[&1],
            ["helper.xsh".to_string()]
                .into_iter()
                .collect::<rustc_hash::FxHashSet<_>>()
        );
        assert!(!owners.contains_key(&2));

        let later_batch = super::plan_imported_module_owners(
            &roots,
            [(2, &last_reachable)],
            &mut previously_owned,
        );
        assert!(!later_batch.contains_key(&2));
    }

    #[test]
    fn callable_edge_fact_store_claims_each_source_walk_once() {
        let source_id = SourceId::new(7);
        let needed = [source_id].into_iter().collect();
        let store = CallableEdgeFactStore::new(needed);

        assert!(store.claim(source_id));
        assert!(!store.claim(source_id));
        store.publish(source_id, CallableEdgeFacts::default());
        assert!(!store.claim(source_id));
        assert_eq!(store.facts_for([source_id]).len(), 1);
    }

    #[test]
    fn lint_four_workers_preserve_shared_import_diagnostics_and_source_bytes() {
        let fixture = configless_fixture();
        let module = fixture.path().join("helper.xsh");
        let module_source =
            "##! Helper.\n## Returns one.\nexport pure value() -> Int { return 1 }\n";
        fs::write(&module, module_source).unwrap();
        let mut paths = Vec::new();
        let source = "use helper\nprint (helper.value())\n";
        for index in 0..8 {
            let path = fixture.path().join(format!("entry{index}.xsh"));
            fs::write(&path, source).unwrap();
            paths.push(path.to_string_lossy().into_owned());
        }
        let config = crate::xsht::cli::XshConfig::default();
        let discovery = discover_lint_files(&paths, &config).unwrap();
        let run = |available| {
            let results = super::lint_workspace_with_parallelism(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                available,
                &StageTimings::start(),
            );
            let mut output = Vec::new();
            for result in results {
                match result.kind {
                    LintResultKind::Clean => {}
                    LintResultKind::Diagnostics {
                        status,
                        diagnostics,
                    } => {
                        assert_eq!(status, 1);
                        for diagnostic in diagnostics {
                            output.push((diagnostic.key, diagnostic.text));
                        }
                    }
                    _ => panic!("read-only valid workspace must only return lint diagnostics"),
                }
            }
            output
        };
        let serial = run(1);
        let parallel = run(4);
        assert_eq!(serial.len(), 1, "{serial:?}");
        assert!(serial[0].1.contains("lint.redundant-tail-return"));
        assert_eq!(parallel, serial);
        assert_eq!(fs::read_to_string(&module).unwrap(), module_source);
        for path in paths {
            assert_eq!(fs::read_to_string(path).unwrap(), source);
        }
    }

    #[test]
    fn lint_reports_a_module_of_another_repository_only_when_it_is_selected() {
        let fixture = TempDir::new().unwrap();
        let app = fixture.path().join("app");
        let library = fixture.path().join("library");
        fs::create_dir_all(app.join(".git")).unwrap();
        fs::create_dir(app.join("nested")).unwrap();
        fs::create_dir_all(library.join(".git")).unwrap();
        let config = format!("module_path = .\n  {}\n", library.display());
        fs::write(app.join("xsht-config.ini"), config).unwrap();
        fs::write(app.join("nested/xsht-config.ini"), "").unwrap();
        let pinned = library.join("pinned.xsh");
        let pinned_source = "##! Pinned.\n## One.\nexport pure one() -> Int { return 1 }\n## Two.\nexport pure two() -> Int { return 2 }\n";
        fs::write(&pinned, pinned_source).unwrap();
        let own = app.join("own.xsh");
        fs::write(&own, "##! Own.\n## Three.\nexport pure three() -> Int { return 3 }\n").unwrap();
        let nested = app.join("nested/part.xsh");
        fs::write(&nested, "##! Part.\n## Four.\nexport pure four() -> Int { return 4 }\n").unwrap();
        let entry = app.join("entry.xsh");
        fs::write(
            &entry,
            "use nested.part\nuse own\nuse pinned\nprint own.three()\nprint part.four()\nprint pinned.one()\n",
        )
        .unwrap();
        let run = |paths: &[&PathBuf], fix| {
            let paths = paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            let discovery =
                discover_lint_files(&paths, &crate::xsht::cli::XshConfig::default()).unwrap();
            super::lint_workspace(&discovery, fix, false, &ConfigCache::default(), &StageTimings::start())
        };
        let findings = |paths: &[&PathBuf]| {
            run(paths, false)
                .into_iter()
                .flat_map(|result| match result.kind {
                    LintResultKind::Clean | LintResultKind::Skipped(_) => Vec::new(),
                    LintResultKind::Diagnostics { status, diagnostics } => {
                        assert_eq!(status, 1);
                        diagnostics
                            .into_iter()
                            .map(|diagnostic| (diagnostic.key, diagnostic.text))
                            .collect()
                    }
                    _ => panic!("read-only valid workspace must only return lint diagnostics"),
                })
                .collect::<std::collections::BTreeMap<_, _>>()
                .into_values()
                .collect::<Vec<_>>()
        };
        let skipped = |paths: &[&PathBuf]| {
            run(paths, false)
                .into_iter()
                .filter_map(|result| match result.kind {
                    LintResultKind::Skipped(line) => Some(line),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            skipped(&[&entry]),
            [format!(
                "xsht lint: did not lint 1 imported module of another repository: {}\n",
                pinned.canonicalize().unwrap().display()
            )]
        );
        assert!(skipped(&[&entry, &pinned]).is_empty());

        let importer = findings(&[&entry]);
        assert_eq!(importer.len(), 2, "{importer:?}");
        assert!(importer.iter().any(|text| text.contains("own.xsh")), "{importer:?}");
        assert!(importer.iter().any(|text| text.contains("part.xsh")), "{importer:?}");

        let both = findings(&[&entry, &pinned]);
        assert_eq!(both.iter().filter(|text| text.contains("pinned.xsh")).count(), 3, "{both:?}");
        assert!(both.iter().any(|text| text.contains("lint.unused-export")), "{both:?}");

        let mut written = run(&[&entry], true)
            .into_iter()
            .filter_map(|result| match result.kind {
                LintResultKind::Write { file, .. } => Some(file),
                _ => None,
            })
            .collect::<Vec<_>>();
        written.sort_unstable();
        assert_eq!(written, [nested.to_string_lossy(), own.to_string_lossy()]);
    }

    #[test]
    fn lint_workspace_reports_shared_import_diagnostics_under_stable_root() {
        let fixture = configless_fixture();
        let module = fixture.path().join("helper.xsh");
        let module_source =
            "##! Helper.\n## Returns one.\nexport pure value() -> Int { return 1 }\n";
        fs::write(&module, module_source).unwrap();

        let first = fixture.path().join("a_entry.xsh");
        let mut first_source = String::from("use helper\n");
        for _ in 0..256 {
            first_source.push_str("print 1\n");
        }
        first_source.push_str("pure first() -> Int { return 1 }\nprint first()\nprint helper.value()\n");
        fs::write(&first, &first_source).unwrap();

        let second = fixture.path().join("b_entry.xsh");
        let second_source = "use helper\npure second() -> Int { return 2 }\nprint second()\nprint helper.value()\n";
        fs::write(&second, second_source).unwrap();

        let paths = [
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ];
        let discovery = discover_lint_files(
            &paths,
            &crate::xsht::cli::XshConfig::default(),
        )
        .unwrap();
        let run = |available| {
            let results = super::lint_workspace_with_parallelism(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                available,
                &StageTimings::start(),
            );
            results
                .into_iter()
                .flat_map(|result| match result.kind {
                    LintResultKind::Clean => Vec::new(),
                    LintResultKind::Diagnostics { status, diagnostics } => {
                        assert_eq!(status, 1);
                        diagnostics
                            .into_iter()
                            .map(|diagnostic| (diagnostic.key, diagnostic.text))
                            .collect()
                    }
                    _ => panic!("read-only valid workspace must only return lint diagnostics"),
                })
                .collect::<Vec<_>>()
        };

        let serial = run(1);
        let parallel = run(4);
        let source_keys = serial
            .iter()
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(serial.len(), 3, "{serial:?}");
        assert!(serial
            .iter()
            .all(|(_, text)| text.contains("lint.redundant-tail-return")));
        assert!(source_keys[0].contains("a_entry.xsh"), "{source_keys:?}");
        assert!(source_keys[1].contains("helper.xsh"), "{source_keys:?}");
        assert!(source_keys[2].contains("b_entry.xsh"), "{source_keys:?}");
        assert_eq!(parallel, serial);
        assert_eq!(fs::read_to_string(&module).unwrap(), module_source);
        assert_eq!(fs::read_to_string(first).unwrap(), first_source);
        assert_eq!(fs::read_to_string(second).unwrap(), second_source);
    }

    #[test]
    fn lint_workspace_falls_back_after_earlier_root_check_error() {
        let fixture = configless_fixture();
        let module = fixture.path().join("helper.xsh");
        let module_source =
            "##! Helper.\n## Returns one.\nexport pure value() -> Int { return 1 }\n";
        fs::write(&module, module_source).unwrap();

        let first = fixture.path().join("a_entry.xsh");
        let first_source = "use helper\nlet invalid: Int = \"not an integer\"\n";
        fs::write(&first, first_source).unwrap();
        let second = fixture.path().join("b_entry.xsh");
        let second_source =
            "use helper\npure second() -> Int { return 2 }\nprint second()\nprint helper.value()\n";
        fs::write(&second, second_source).unwrap();

        let paths = [
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ];
        let discovery = discover_lint_files(
            &paths,
            &crate::xsht::cli::XshConfig::default(),
        )
        .unwrap();
        let run = |available| {
            super::lint_workspace_with_parallelism(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                available,
                &StageTimings::start(),
            )
            .into_iter()
            .flat_map(|result| match result.kind {
                LintResultKind::Clean => Vec::new(),
                LintResultKind::Diagnostics { status, diagnostics } => diagnostics
                    .into_iter()
                    .map(|diagnostic| (status, diagnostic.key, diagnostic.text))
                    .collect(),
                _ => panic!("read-only valid workspace must only return lint diagnostics"),
            })
            .collect::<Vec<_>>()
        };

        let serial = run(1);
        let parallel = run(4);
        assert_eq!(serial, parallel);
        assert!(serial.iter().any(|(status, key, _)| {
            *status == 2 && key.contains("a_entry.xsh")
        }), "{serial:?}");
        let helper_findings = serial
            .iter()
            .filter(|(_, key, text)| {
                key.contains("helper.xsh") && text.contains("lint.redundant-tail-return")
            })
            .collect::<Vec<_>>();
        assert_eq!(helper_findings.len(), 1, "{serial:?}");
        assert_eq!(helper_findings[0].0, 1, "{serial:?}");
        assert!(serial.iter().any(|(status, key, text)| {
            *status == 1
                && key.contains("b_entry.xsh")
                && text.contains("lint.redundant-tail-return")
        }), "{serial:?}");
        assert_eq!(fs::read_to_string(&module).unwrap(), module_source);
        assert_eq!(fs::read_to_string(first).unwrap(), first_source);
        assert_eq!(fs::read_to_string(second).unwrap(), second_source);
    }

    #[test]
    fn lint_workspace_falls_back_after_earlier_root_source_diagnostic() {
        let fixture = configless_fixture();
        let module = fixture.path().join("helper.xsh");
        let module_source =
            "##! Helper.\n## Returns one.\nexport pure value() -> Int { return 1 }\n";
        fs::write(&module, module_source).unwrap();

        let first = fixture.path().join("a_entry.xsh");
        let first_source = "use helper\nlet value = (\n";
        fs::write(&first, first_source).unwrap();
        let second = fixture.path().join("b_entry.xsh");
        let second_source =
            "use helper\npure second() -> Int { return 2 }\nprint second()\nprint helper.value()\n";
        fs::write(&second, second_source).unwrap();

        let paths = [
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ];
        let discovery = discover_lint_files(
            &paths,
            &crate::xsht::cli::XshConfig::default(),
        )
        .unwrap();
        let run = |available| {
            super::lint_workspace_with_parallelism(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                available,
                &StageTimings::start(),
            )
            .into_iter()
            .flat_map(|result| match result.kind {
                LintResultKind::Clean => Vec::new(),
                LintResultKind::Diagnostics { status, diagnostics } => diagnostics
                    .into_iter()
                    .map(|diagnostic| (status, diagnostic.key, diagnostic.text))
                    .collect(),
                _ => panic!("read-only valid workspace must only return lint diagnostics"),
            })
            .collect::<Vec<_>>()
        };

        let serial = run(1);
        let parallel = run(4);
        assert_eq!(serial, parallel);
        let source_keys = serial
            .iter()
            .map(|(_, key, _)| key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(source_keys.len(), 3, "{serial:?}");
        assert!(source_keys[0].contains("a_entry.xsh"), "{source_keys:?}");
        assert!(source_keys[1].contains("b_entry.xsh"), "{source_keys:?}");
        assert!(source_keys[2].contains("helper.xsh"), "{source_keys:?}");
        assert!(serial.iter().any(|(status, key, _)| {
            *status == 2 && key.contains("a_entry.xsh") && key.contains("parse")
        }), "{serial:?}");
        let helper_findings = serial
            .iter()
            .filter(|(_, key, text)| {
                key.contains("helper.xsh") && text.contains("lint.redundant-tail-return")
            })
            .collect::<Vec<_>>();
        assert_eq!(helper_findings.len(), 1, "{serial:?}");
        assert_eq!(helper_findings[0].0, 1, "{serial:?}");
        assert!(serial.iter().any(|(status, key, text)| {
            *status == 1
                && key.contains("b_entry.xsh")
                && text.contains("lint.redundant-tail-return")
        }), "{serial:?}");
        assert_eq!(fs::read_to_string(&module).unwrap(), module_source);
        assert_eq!(fs::read_to_string(first).unwrap(), first_source);
        assert_eq!(fs::read_to_string(second).unwrap(), second_source);
    }

    #[test]
    fn lint_selected_root_reuses_imported_source_facts_without_waiting_for_its_root_walk() {
        let fixture = TempDir::new().unwrap();
        let entry = fixture.path().join("entry.xsh");
        let imported = fixture.path().join("imported.xsh");
        fs::write(&entry, "use imported as shared\npure unused_entry() -> Int { return 1 }\n")
            .unwrap();
        fs::write(
            &imported,
            "##! Imported source.\n## API.\nexport pure api() -> Int { return 1 }\npure initialized() -> Int { return 2 }\nlet value = initialized()\npure unused_imported() -> Int { return 3 }\n",
        )
        .unwrap();
        let paths = [
            entry.to_string_lossy().into_owned(),
            imported.to_string_lossy().into_owned(),
        ];
        let config = XshConfig::default();
        let mut discovery = discover_lint_files(&paths, &config).unwrap();
        discovery.only = Some(vec![DiagnosticCode::LintUnusedCallable]);

        let (sender, receiver) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let results = super::lint_workspace_with_parallelism(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                2,
                &StageTimings::start(),
            );
            sender.send(results).unwrap();
        });
        let results = receiver
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("a root that imports a selected root must finish bounded parallel linting");

        let mut diagnostics = Vec::new();
        for result in results {
            match result.kind {
                LintResultKind::Clean => {}
                LintResultKind::Diagnostics { status, diagnostics: found } => {
                    let errors = found.iter().map(|diagnostic| diagnostic.text.as_str()).collect::<Vec<_>>();
                    assert_ne!(status, 2, "unexpected checker failure: {errors:?}");
                    diagnostics.extend(found);
                }
                _ => panic!("read-only valid workspace must only return lint diagnostics"),
            }
        }
        let signal_findings = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.text.contains("unused callable `unused_imported`"))
            .map(|diagnostic| diagnostic.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(signal_findings.len(), 2, "{signal_findings:?}");
        assert_eq!(signal_findings[0], signal_findings[1]);
    }

    #[test]
    fn lint_selected_root_collects_module_facts_when_that_modules_rule_is_disabled() {
        let fixture = TempDir::new().unwrap();
        let entry = fixture.path().join("entry.xsh");
        let imported = fixture.path().join("imported.xsh");
        fs::write(
            fixture.path().join("xsht-config.ini"),
            "[dead-code]\nexclude = imported.xsh\n",
        )
        .unwrap();
        fs::write(
            &entry,
            "use imported\nproc main() { print imported.api() }\n",
        )
        .unwrap();
        fs::write(
            &imported,
            "##! Imported source.\n## API.\nexport pure api() -> Int { return 1 }\npure initialized() -> Int { return 2 }\nlet value = initialized()\npure unused_imported() -> Int { return 3 }\n",
        )
        .unwrap();
        let paths = [entry.to_string_lossy().into_owned()];
        let config = XshConfig::default();
        let mut discovery = discover_lint_files(&paths, &config).unwrap();
        discovery.only = Some(vec![DiagnosticCode::LintUnusedCallable]);
        let results = super::lint_workspace_with_parallelism(
            &discovery,
            false,
            false,
            &ConfigCache::default(),
            1,
            &StageTimings::start(),
        );

        let mut diagnostics = Vec::new();
        for result in results {
            match result.kind {
                LintResultKind::Clean => {}
                LintResultKind::Diagnostics { status, diagnostics: found } => {
                    let errors = found.iter().map(|diagnostic| diagnostic.text.as_str()).collect::<Vec<_>>();
                    assert_ne!(status, 2, "unexpected checker failure: {errors:?}");
                    diagnostics.extend(found);
                }
                _ => panic!("read-only valid workspace must only return lint diagnostics"),
            }
        }
        let callable_findings = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.text.contains("warn[lint.unused-callable]"))
            .map(|diagnostic| diagnostic.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(callable_findings.len(), 1, "{callable_findings:?}");
        assert!(
            callable_findings[0].contains("unused callable `unused_imported`"),
            "{callable_findings:?}"
        );
    }

    #[test]
    fn lint_workspace_shares_the_unfiltered_checked_output() {
        let local = SourceId::new(1);
        let foreign = SourceId::new(2);
        let local_span = Span::new(local, 10, 12);
        let mut checked = xsh::frontend::check::CheckOutput::default();
        checked
            .expr_types
            .insert(local_span, xsh::frontend::check::Type::Int);
        checked.statement_positions.insert(
            local_span,
            xsh::frontend::check::StatementPosition::Statement,
        );
        checked.proven_nonnull_fallback_receivers.insert(local_span);
        checked.propagating_statements.insert(local_span);
        for offset in 0..100 {
            let span = Span::new(foreign, offset, offset + 1);
            checked
                .expr_types
                .insert(span, xsh::frontend::check::Type::Str);
            checked
                .statement_positions
                .insert(span, xsh::frontend::check::StatementPosition::Value);
            checked.proven_nonnull_fallback_receivers.insert(span);
            checked.propagating_statements.insert(span);
        }
        let checked = std::sync::Arc::new(checked);
        let options = LintOptions {
            checked_output: Some(std::sync::Arc::clone(&checked)),
            ..LintOptions::default()
        };
        let shared = options.checked_output.as_ref().unwrap();
        assert!(std::sync::Arc::ptr_eq(shared, &checked));
        assert_eq!(shared.expr_types.len(), 101);
        assert_eq!(
            shared.expr_types.get(&local_span),
            Some(&xsh::frontend::check::Type::Int)
        );
        assert_eq!(shared.statement_positions.len(), 101);
        assert_eq!(shared.proven_nonnull_fallback_receivers.len(), 101);
        assert!(shared.propagating_statements.contains(&local_span));
        assert_eq!(shared.propagating_statements.len(), 101);
    }

    #[test]
    fn lint_checker_warnings_use_lint_failure_status() {
        let fixture = TempDir::new().expect("create checker warning fixture");
        let entry = fixture.path().join("entry.xsh");
        fs::write(
            &entry,
            "error Input = Failed(message: Str)\n\
error Output = Failed(message: Str)\n\
proc translate(input: Result[Int, Input]) -> Result[Int, Output] {\n\
  match input {\n\
    Ok(value) => return value\n\
    Err(failure) => return Err(Output.Failed(message: failure.message))\n\
  }\n\
}\n\
proc legacy_process_error() { let _error = ProcessError(\"legacy\") }\n",
        )
        .expect("write checker warning fixture");
        let mut discovery = discover_lint_files(
            &[entry.to_string_lossy().into_owned()],
            &XshConfig::default(),
        )
        .expect("discover checker warning fixture");
        discovery.only = Some(vec![
            DiagnosticCode::CheckErrorCause,
            DiagnosticCode::CheckMigrationError,
        ]);
        for fix in [false, true] {
            let results = lint_workspace(
                &discovery,
                fix,
                false,
                &ConfigCache::default(),
                &StageTimings::start(),
            );
            let output = results
                .iter()
                .filter_map(|result| match &result.kind {
                    LintResultKind::Diagnostics { diagnostics, .. }
                    | LintResultKind::FixDiagnostics { diagnostics, .. } => Some(
                        diagnostics
                            .iter()
                            .map(|diagnostic| diagnostic.text.as_str())
                            .collect::<String>(),
                    ),
                    _ => None,
                })
                .collect::<String>();

            assert!(results.iter().any(|result| match &result.kind {
                LintResultKind::Diagnostics { status: 1, diagnostics }
                | LintResultKind::FixDiagnostics {
                    status: 1,
                    diagnostics,
                    ..
                } => {
                    diagnostics
                        .iter()
                        .any(|diagnostic| diagnostic.text.contains("warn[check.error-cause]"))
                        && diagnostics
                            .iter()
                            .any(|diagnostic| diagnostic.text.contains("warn[check.migration-error]"))
                }
                _ => false,
            }), "{output}");
        }
    }

    #[test]
    fn collect_fix_spans_drops_nested_replacements() {
        let source_id = SourceId::new(0);
        let outer = Diagnostic::new(Severity::Warning, "outer").with_fix_hint(
            FixHint::replacement(Span::new(source_id, 10, 50), "outer", "large"),
        );
        let inner = Diagnostic::new(Severity::Warning, "inner").with_fix_hint(
            FixHint::replacement(Span::new(source_id, 20, 31), "inner", "small"),
        );

        let fixes = collect_fix_spans(&[inner, outer]);

        assert_eq!(fixes, vec![(10, 50, "large".to_string())]);
    }

    #[test]
    fn lint_fix_handles_nested_map_fixes_without_corrupting_source() {
        let source = "\
##! Lint fixture module.
type EtcSum = {path: Str, sha256: Str}

## Builds a map from etcsum records.
export proc map_etcsums(etcsums: List[EtcSum]) [error] -> Result[Map[Str], Error] {
  var mapped: Map[Str] = map.empty()

  for entry in etcsums {
    mapped[entry.path] = entry.sha256
  }

  mapped
}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("var mapped = {entry.path: entry.sha256 for entry in etcsums}"));
        assert!(text.contains("\n  mapped\n"));
        assert!(!text.contains("}d"));
        assert!(!text.contains("map.empty()"));
    }

    #[test]
    fn lint_fix_half_open_slices_converges_for_nested_calls() {
        let source = "let part = b\"abcdef\".slice(0, 5).slice(0, 2)\nprint part.base64()\n";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed slices");
        };
        assert!(text.contains("b\"abcdef\"[..5][..2]"), "{text}");
        let second = lint_one_file_with_fixes(0, "fixture.xsh", text, &config);
        assert!(matches!(second.kind, LintResultKind::Clean));
    }

    #[test]
    fn lint_fix_declines_comment_bearing_spans() {
        let source = "\
let value = 1
# keep this attached to the next statement
print ${value}
";
        let config = config();
        let result = apply_cst_fixes(
            "fixture.xsh",
            source,
            &[(
                0,
                source.len(),
                "let value = 2\nprint ${value}\n".to_string(),
            )],
            &config,
            &[],
            false,
        )
        .expect("apply fixes");

        assert!(result.is_none());
    }

    /// A replacement that carries the comments of the text it replaces is
    /// applied; when every fix is declined, the caller is told why.
    #[test]
    fn lint_fix_applies_a_replacement_that_keeps_its_comments() {
        let source = "\
const value = 1
# keep this attached to the next statement
print ${value} # and this
";
        let fixed = "\
const value = 1
# keep this attached to the next statement
print $value # and this
";
        let config = config();
        let apply = |replacement: &str| {
            apply_cst_fixes(
                "fixture.xsh",
                source,
                &[(0, source.len(), replacement.to_string())],
                &config,
                &[],
                false,
            )
            .expect("apply fixes")
            .map(|fixed| fixed.text)
        };
        assert_eq!(apply(fixed).as_deref(), Some(fixed));
        // A reworded, reordered, or dropped comment declines the fix.
        assert_eq!(apply(&fixed.replace("keep this", "keep it")), None);
        assert_eq!(apply(&fixed.replace(" # and this", "")), None);
        assert_eq!(
            apply(
                "const value = 1\n# and this\nprint $value # keep this attached to the next statement\n"
            ),
            None
        );
        assert!(unapplied_fixes_reason("fixture.xsh").contains("holding a comment"));
    }

    #[test]
    fn lint_fix_rewrites_empty_map_initializer_through_ast() {
        for (map_type, key) in [("Map[Int]", "\"x\""), ("Map[Int, Str]", "1")] {
            let source = format!("let counts: {map_type} = map.empty()\nprint ({key} in counts)\n");
            let config = config();
            let result = lint_one_file_with_fixes(0, "fixture.xsh", source, &config);
            let LintResultKind::Write { text, .. } = result.kind else {
                panic!("expected fixed source to be written");
            };

            assert!(
                text.contains(&format!("counts: {map_type} = {{}}")),
                "{text}"
            );
            assert!(text.contains(&format!("print ({key} in counts)")), "{text}");
            assert!(!text.contains("map.empty()"));
            let second = lint_one_file_with_fixes(0, "fixture.xsh", text, &config);
            assert!(matches!(second.kind, LintResultKind::Clean));
        }
    }

    #[test]
    fn lint_fix_rewrites_needless_annotation_through_ast() {
        let source = "\
let name: Str = \"pkg\"
print ${name}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("const name = \"pkg\""), "{text}");
        assert!(!text.contains(": Str"));
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn lint_fix_checks_the_converged_source_once() {
        xsh::frontend::stdlib_preparation::reset();
        let source = "print tui.red()\nlet target_path = Path(\"/srv/xsh\")\nprint target_path\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        let LintResultKind::Write {
            text,
            status,
            diagnostics,
            ..
        } = result.kind
        else {
            panic!("expected the path constructor to be fixed");
        };
        assert_eq!(
            status,
            0,
            "{}",
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.text.as_str())
                .collect::<String>()
        );
        assert!(!text.contains("Path("), "{text}");
        assert!(text.contains("const target_path = p\"/srv/xsh\""), "{text}");
        assert_eq!(
            xsh::frontend::stdlib_preparation::parsed_modules(),
            3,
            "prepare each changed source once: constructor, Path literal, then prepared constant"
        );
    }

    #[test]
    fn lint_workspace_migrates_imported_enums_and_refuses_unrelated_import_errors() {
        for (source, expected_error) in [
            (
                "##! Choices.\n## An option.\nexport type Choice = One | Two\n",
                None,
            ),
            (
                "##! Choices.\nuse missing\n## An option.\nexport type Choice = One | Two\n",
                Some("check.unknown-module"),
            ),
            (
                "##! Choices.\n## An option.\nexport type Choice = One | Two\nlet broken: Int = \"wrong\"\n",
                Some("check.type-mismatch"),
            ),
        ] {
            let root = TempDir::new().expect("create import migration fixture");
            let module = root.path().join("choice.xsh");
            fs::write(&module, source).expect("write imported enum");
            let entry = root.path().join("entry.xsh");
            fs::write(
                &entry,
                "use choice\nlet selected: choice.Choice = choice.One\n",
            )
            .expect("write entry");
            let config = crate::xsht::cli::XshConfig::default();
            let discovery = discover_lint_files(&[entry.to_string_lossy().into_owned()], &config)
                .expect("discover entry");
            let results = lint_workspace(
                &discovery,
                true,
                false,
                &ConfigCache::default(),
                &StageTimings::start(),
            );
            if let Some(expected_error) = expected_error {
                assert!(
                    results
                        .iter()
                        .all(|result| !matches!(result.kind, LintResultKind::Write { .. }))
                );
                assert!(results.iter().any(|result| matches!(&result.kind,
                    LintResultKind::Diagnostics { status: 2, diagnostics }
                    | LintResultKind::FixDiagnostics { status: 2, diagnostics, .. }
                    if diagnostics.iter().any(|diagnostic| diagnostic.text.contains(expected_error)))));
            } else {
                assert!(
                    results.iter().any(|result| matches!(&result.kind,
                    LintResultKind::Write { file, text, status: 0, .. }
                    if file == &module.to_string_lossy() && text.contains("export enum Choice {"))),
                    "{}",
                    results
                        .iter()
                        .map(|result| match &result.kind {
                            LintResultKind::Diagnostics { diagnostics, .. }
                            | LintResultKind::FixDiagnostics { diagnostics, .. } => diagnostics
                                .iter()
                                .map(|diagnostic| diagnostic.text.as_str())
                                .collect::<String>(),
                            LintResultKind::Write { text, .. } => text.clone(),
                            _ => String::new(),
                        })
                        .collect::<String>()
                );
            }
            assert_eq!(
                fs::read_to_string(&module).expect("read imported enum"),
                source
            );
        }
    }

    #[test]
    fn lint_workspace_source_facts_preserve_bundle_diagnostics() {
        let fixture = TempDir::new().expect("create checked fact fixture");
        let module = fixture.path().join("helper.xsh");
        fs::write(&module, "##! Helpers.\n## Echoes an integer.\nexport pure echo(value: Int) -> Int { return value }\n").unwrap();
        let entry = fixture.path().join("entry.xsh");
        fs::write(
            &entry,
            "use helper\nlet value: Int = helper.echo(1)\nprint $value\n",
        )
        .unwrap();
        let mut sources = SourceMap::new();
        let mut builder = ArenaProgramBuilder::with_token_capacity(4096);
        let mut loader = ModuleLoader::new(&mut sources, &mut builder);
        let root = loader.load(entry.clone(), fs::read(&entry).unwrap(), Vec::new());
        let config_cache = ConfigCache::default();
        let (modules, config_errors, invalid_config_keys) =
            workspace_modules(loader.finish(), |_, module| {
                lint_config_for_file(&module.path.to_string_lossy(), false, &config_cache)
            });
        assert!(config_errors.is_empty(), "{config_errors:?}");
        assert!(invalid_config_keys.is_empty(), "{invalid_config_keys:?}");
        let program = builder.finish();
        let workspace =
            LintWorkspace::new(sources, program, modules, vec![root.clone()], Vec::new());
        let reachable = workspace.reachable_modules(&root);
        let view = workspace.root_view(&root);
        let checked = xsh::frontend::check::Checker::check_bundle_view_with_type_program(
            &view,
            &workspace.modules[&root].text,
            xsh::frontend::check::CheckOptions::default(),
            workspace.type_program(),
        );
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let checked = std::sync::Arc::new(checked);
        for key in reachable {
            let module = &workspace.modules[&key];
            assert!(checked
                .expr_types
                .keys()
                .any(|span| span.source_id != module.source_id));
            let shared = LintOptions {
                checked_output: Some(std::sync::Arc::clone(&checked)),
                ..LintOptions::default()
            };
            let view = if key == root {
                workspace.root_view(&root)
            } else {
                workspace.module_view(&key)
            };
            let output = if key == root {
                crate::xsht::lint::Linter::lint_view(&view, &module.text, shared)
            } else {
                crate::xsht::lint::Linter::lint_module_view(&view, &module.text, shared)
            };
            assert!(output.diagnostics.iter().all(|diagnostic| diagnostic
                .labels
                .iter()
                .all(|label| label.span.source_id == module.source_id)));
        }
    }

    #[test]
    fn lint_workspace_root_configuration_keeps_shared_module_identity_and_docs() {
        let root = TempDir::new().expect("create workspace fixture");
        let sources = [
            (
                "shared.xsh",
                "##! Shared.\n## Shared value.\nexport const value = 1\n",
            ),
            (
                "branch.xsh",
                "##! Branch.\nuse shared\n## Branch value.\nexport const value = shared.value\n",
            ),
            ("left.xsh", "##! Left.\nuse branch\nprint branch.value\n"),
            ("right.xsh", "##! Right.\nuse shared\nprint shared.value\n"),
        ];
        for (name, text) in sources {
            fs::write(root.path().join(name), text).expect("write workspace source");
        }
        let mut sources = SourceMap::new();
        let mut builder = ArenaProgramBuilder::with_token_capacity(4096);
        let mut loader = ModuleLoader::new(&mut sources, &mut builder);
        let mut roots = Vec::new();
        for name in ["left.xsh", "right.xsh"] {
            let file = root.path().join(name);
            roots.push(
                loader.load(file.clone(), fs::read(file).unwrap(), Vec::new()),
            );
        }
        let config_cache = ConfigCache::default();
        let (modules, config_errors, invalid_config_keys) =
            workspace_modules(loader.finish(), |_, module| {
                lint_config_for_file(&module.path.to_string_lossy(), false, &config_cache)
            });
        assert!(config_errors.is_empty(), "{config_errors:?}");
        assert!(invalid_config_keys.is_empty(), "{invalid_config_keys:?}");
        let program = builder.finish();
        let workspace = LintWorkspace::new(sources, program, modules, roots, Vec::new());
        let type_program = workspace.type_program();
        assert!(type_program.modules.is_empty());
        assert!(
            std::sync::Arc::ptr_eq(&type_program, &workspace.type_program()),
            "workers share the same immutable arena for type references"
        );
        for (root_index, expected_modules) in [
            (0, vec!["shared", "branch"]),
            (1, vec!["shared"]),
            (0, vec!["shared", "branch"]),
        ] {
            let key = &workspace.roots[root_index];
            let reachable = workspace.reachable_modules(key);
            let view = workspace.root_view(key);
            assert_eq!(view.root_statements(), workspace.modules[key].statements);
            let viewed_modules = view.modules().collect::<Vec<_>>();
            assert_eq!(
                viewed_modules
                    .iter()
                    .map(|module| module.key.clone())
                    .collect::<Vec<_>>(),
                expected_modules
                    .iter()
                    .map(|name| xsh::frontend::load::module_key(
                        &root.path().join(format!("{name}.xsh"))
                    ))
                    .collect::<Vec<_>>()
            );
            for module in &viewed_modules {
                assert_eq!(module.statements, workspace.modules[&module.key].statements);
                assert_eq!(module.name.as_str(), module.key.as_str());
                assert!(workspace.program.module_doc_for(module.statements).is_some());
            }
            let allowed_sources = reachable
                .iter()
                .map(|key| workspace.modules[key].source_id)
                .collect::<rustc_hash::FxHashSet<_>>();
            assert_eq!(viewed_modules.len(), expected_modules.len());
            assert!(
                viewed_modules.iter().all(|module| workspace
                    .program
                    .module_doc_for(module.statements)
                    .is_some_and(|span| allowed_sources.contains(&span.source_id)))
            );
            assert!(
                workspace.program.docs.exports.iter().filter(|(_, span)| allowed_sources.contains(&span.source_id)).count()
                    >= expected_modules.len()
            );
        }
    }

    #[test]
    fn lint_workspace_root_enum_contract_matches_entry_checker() {
        for invalid_assignment in [false, true] {
            let root = TempDir::new().expect("create nominal root fixture");
            let file = root.path().join("choice.xsh");
            let mut source = "##! Choices.\n## A selection.\nexport enum Choice { One, Other(Int) }\n## A holder.\nexport type Holder = {choice: Choice}\n## Keep a selection.\nexport pure select(selected: Choice) -> Choice { selected }\nvar selected: Choice = One\nselected = Other(7)\nlet holder = Holder(choice: selected)\nlet _ = select(holder.choice)\nmatch selected { One => print \"one\"; Other(number) => print $number }\n".to_owned();
            if invalid_assignment {
                source.push_str("selected = 1\n");
            }
            fs::write(&file, &source).expect("write nominal root fixture");
            let checked = xsh::frontend::load::parse_load_check_text(
                file.to_str().unwrap(),
                source,
                Vec::new(),
                xsh::frontend::check::CheckOptions::default(),
            );
            assert!(checked.parsed.diagnostics.is_empty());
            let expected = &checked.checked.unwrap().diagnostics;
            assert_eq!(expected.is_empty(), !invalid_assignment, "{expected:?}");
            let config = crate::xsht::cli::XshConfig::default();
            let discovery =
                discover_lint_files(&[file.to_string_lossy().into_owned()], &config).unwrap();
            let results = lint_workspace(
                &discovery,
                false,
                false,
                &ConfigCache::default(),
                &StageTimings::start(),
            );
            let errors = results
                .iter()
                .filter_map(|result| match &result.kind {
                    LintResultKind::Diagnostics {
                        status: 2,
                        diagnostics,
                    } => Some(diagnostics),
                    _ => None,
                })
                .flatten()
                .map(|diagnostic| diagnostic.text.as_str())
                .collect::<String>();
            if invalid_assignment {
                assert!(errors.contains("check.type-mismatch"), "{errors}");
            } else {
                assert!(errors.is_empty(), "{errors}");
            }
        }
    }

    #[test]
    fn lint_workspace_legacy_root_enum_helper_migration_rechecks() {
        let root = TempDir::new().expect("create root enum migration fixture");
        let file = root.path().join("target.xsh");
        let source = "##! Targets.\n## A target.\nexport type Target = A | B\n## The selected target.\nexport pure target() -> Target { return A }\n";
        fs::write(&file, source).unwrap();
        let config = crate::xsht::cli::XshConfig::default();
        let discovery =
            discover_lint_files(&[file.to_string_lossy().into_owned()], &config).unwrap();
        let results = lint_workspace(
            &discovery,
            true,
            false,
            &ConfigCache::default(),
            &StageTimings::start(),
        );
        let fixed = results
            .into_iter()
            .find_map(|result| match result.kind {
                LintResultKind::Write {
                    text, status: 0, ..
                } => Some(text),
                _ => None,
            })
            .expect("migrate the root enum without false nominal mismatches");
        assert!(fixed.contains("export enum Target {"), "{fixed}");
        let checked = xsh::frontend::load::parse_load_check_text(
            file.to_str().unwrap(),
            fixed,
            Vec::new(),
            xsh::frontend::check::CheckOptions::default(),
        );
        assert!(checked.parsed.diagnostics.is_empty());
        assert!(checked.checked.unwrap().diagnostics.is_empty());
        assert_eq!(fs::read_to_string(file).unwrap(), source);
    }

    #[test]
    fn lint_workspace_preserves_distinct_imported_enum_identities_with_same_file_name() {
        let root = TempDir::new().expect("create distinct nominal import fixture");
        let module = "##! Choices.\n## A choice.\nexport enum Choice { Selected }\n## Consume a choice.\nexport pure consume(selected: Choice) -> Int { 1 }\n";
        for directory in ["left", "right"] {
            fs::create_dir(root.path().join(directory)).unwrap();
            fs::write(root.path().join(directory).join("choice.xsh"), module).unwrap();
        }
        let file = root.path().join("entry.xsh");
        let source = "use left.choice as first\nuse right.choice as second\nlet selected: first.Choice = first.Selected\nlet _ = second.consume(selected)\n";
        fs::write(&file, source).unwrap();
        let checked = xsh::frontend::load::parse_load_check_text(
            file.to_str().unwrap(),
            source.to_owned(),
            Vec::new(),
            xsh::frontend::check::CheckOptions::default(),
        );
        assert!(checked.parsed.diagnostics.is_empty());
        assert!(
            checked
                .checked
                .unwrap()
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch))
        );
        let config = crate::xsht::cli::XshConfig::default();
        let discovery =
            discover_lint_files(&[file.to_string_lossy().into_owned()], &config).unwrap();
        let results = lint_workspace(
            &discovery,
            false,
            false,
            &ConfigCache::default(),
            &StageTimings::start(),
        );
        assert!(results.iter().any(|result| matches!(&result.kind,
            LintResultKind::Diagnostics { status: 2, diagnostics }
            if diagnostics.iter().any(|diagnostic| diagnostic.text.contains("check.type-mismatch")))));
    }

    #[test]
    fn lint_fix_keeps_var_annotation_when_reassigned() {
        let source = "\
var build_env: Record = {A: \"1\"}
build_env = {A: \"1\", B: \"2\"}
let _ = \"B\" in build_env
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);

        assert!(matches!(result.kind, LintResultKind::Clean));
    }

    #[test]
    fn lint_fix_removes_run_status_propagation_through_ast() {
        let source = "\
run test -f p\"missing\" ?
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert_eq!(text, "run test -f p\"missing\"\n");
    }

    #[test]
    fn lint_fix_rewrites_tail_return_binding_through_ast() {
        let source = "\
proc overlap(left: List[Str], right: List[Str]) -> List[Str] {
  var values = [item for item in left if right.contains(item)]
  return values
}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(
            text.contains("  [item for item in left if item in right]"),
            "{text}"
        );
        assert!(!text.contains("var values"));
        assert!(!text.contains("return values"));
    }

    #[test]
    fn lint_fix_preserves_context_for_optional_conditional() {
        let source = "pure choose(flag: Bool, value: Int?) -> Int? {\n  let selected: Int? = if flag { null } else { value }\n  return selected\n}\nprint ${choose(true, 1)}\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        if let LintResultKind::FixDiagnostics {
            diagnostics,
            stderr,
            ..
        } = &result.kind
        {
            panic!(
                "{stderr}: {}",
                diagnostics
                    .iter()
                    .map(|d| d.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        assert!(
            matches!(
                result.kind,
                LintResultKind::Write { .. } | LintResultKind::Clean
            ),
            "fixes must preserve the contextual optional type"
        );
    }

    #[test]
    fn lint_fix_preserves_grouped_pipeline_condition() {
        // A one-line condition becomes a guard that keeps the pipeline grouped.
        let source = "proc choose(values: List[Str]) {\n  for value in values {\n    if value == \"\" or (value.split(\"\") |> any { |part| part == \"x\" }) { continue }\n    print ${value}\n  }\n}\nchoose([\"ok\"])\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected the guard fix to be written");
        };
        assert!(text.contains("    continue when value == \"\" or (value.split(\"\") |> any { |part| part == \"x\" })\n"), "{text}");
        // The formatter keeps the author's broken pipeline, so the guard would
        // not be a one-liner and the block stays.
        let source = "proc choose(values: List[Str]) {\n  for value in values {\n    if value == \"\" or (value.split(\"\")\n      |> any { |part|\n        part == \"x\"\n      }) {\n      continue\n    }\n    print ${value}\n  }\n}\nchoose([\"ok\"])\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        assert!(
            matches!(result.kind, LintResultKind::Clean),
            "grouped pipeline guard must keep its block: {source}"
        );
    }

    #[test]
    fn lint_fix_preserves_conditional_membership_receiver() {
        let source = "pure choose(flag: Bool, value: Str) -> Bool {\n  return !(if flag { \"abc\" } else { \"def\" }).contains(value)\n}\nprint ${choose(true, \"a\")}\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        assert!(
            matches!(
                result.kind,
                LintResultKind::Write { .. } | LintResultKind::Clean
            ),
            "conditional receiver grouping must stay parseable"
        );
    }

    #[test]
    fn lint_fix_retains_record_schema_validation() {
        let source = "type Item = { value: Str? }\nproc emit(raw: Record) [error] {\n  let item = raw.require(Item)?\n  print ${item.value ?? \"none\"}\n}\nemit({value: null})?\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        match result.kind {
            LintResultKind::Clean => {}
            LintResultKind::Write { text, status, .. } => {
                assert_eq!(status, 0);
                assert!(text.contains("raw.require(Item)"));
            }
            _ => panic!("schema validation must remain valid after fixing"),
        }
    }

    #[test]
    fn lint_fix_retains_record_collection_element_type() {
        let source = "type Item = { parent: Str? }\nproc emit() {\n  var items: List[Item] = []\n  for name in [\"one\"] {\n    items = items.push({parent: null})\n  }\n  items = items.push({parent: \"two\"})\n  print ${items.len()}\n}\nemit()\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        let LintResultKind::Write { text, status, .. } = result.kind else {
            panic!("record collection rewrite must remain valid");
        };
        assert_eq!(status, 0);
        assert!(text.contains("items: List[Item]"));
    }

    #[test]
    fn lint_fix_preserves_fallback_return() {
        let source = "pure pick(value: Int?) -> Result[Int] {\n  return Ok(value ?? 1)\n}\nprint ${pick(null)?}\n";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        assert!(matches!(
            result.kind,
            LintResultKind::Clean | LintResultKind::Write { status: 0, .. }
        ));
    }

    #[test]
    fn lint_fix_rewrites_tail_ok_return_through_ast() {
        let source = "\
proc parsed(value: Int) -> Result[Int] {
  return Ok(value + 1)
}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("  value + 1"));
        assert!(!text.contains("return Ok"));
    }

    #[test]
    fn lint_fix_rewrites_typed_empty_list_return_binding_through_ast() {
        let source = "\
pure empty() -> List[Str] {
  let values: List[Str] = []
  return values
}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("  []"));
        assert!(!text.contains("let values"));
        assert!(!text.contains("return values"));
    }

    #[test]
    fn lint_fix_repairs_missing_effect_annotations_after_check_error() {
        let source = "\
proc load() [fs] {
  let _ = Path(\"x\").read_text()?
}
";
        let config = repair_config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("proc load() [fs, error]"));
    }

    #[test]
    fn lint_fix_converges_a_too_narrow_private_clause_to_inference() {
        let source = "\
proc load() [fs] {
  let _ = Path(\"x\").read_text()?
}
";
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config());
        let LintResultKind::Write { text, status, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert_eq!(status, 0);
        assert!(text.starts_with("proc load() {\n"), "{text}");
    }

    #[test]
    fn lint_fix_applies_safe_lints_with_unrelated_check_errors() {
        let source = "\
proc main(names: List[Str]) {
  let path = Path(\"/srv/xsh\")
  if ! names.contains(\"factory/tools\") {
    print $path
  }
}

let unresolved = missing
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected safe lint fixes to be written");
        };

        assert!(!text.contains("Path(\"/srv/xsh\")"));
        assert!(text.contains("not in"));
        assert!(text.contains("let unresolved = missing"));
    }

    #[test]
    fn lint_fix_does_not_create_orphan_docs_from_multiline_strings() {
        let source = "\
proc main() {
  let target = Path(\"/srv/xsh\")
  let report = \"# Manager\\n\\n## North-star impact\\n\\nfixture\\n\\n## task-tags\\n\"
  print $target
}
";
        let config = config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write {
            text,
            status,
            stderr,
            ..
        } = result.kind
        else {
            panic!("expected safe lint fix to be written");
        };

        assert_eq!(status, 0, "unexpected diagnostics: {stderr}");
        assert!(stderr.is_empty());
        assert!(text.contains("## North-star impact"));
        assert!(text.contains("## task-tags"));
    }

    #[test]
    fn lint_fix_repairs_missing_effects_from_called_restricted_proc() {
        let source = "\
proc timestamp() [time] -> Int {
  time.now()
}

proc stamp() [] -> Int {
  timestamp() + 1
}
";
        let config = repair_config();
        let result = lint_one_file_with_fixes(0, "fixture.xsh", source.to_string(), &config);
        let LintResultKind::Write { text, .. } = result.kind else {
            panic!("expected fixed source to be written");
        };

        assert!(text.contains("proc stamp() [time] -> Int"), "{text}");
    }

    #[test]
    fn lint_fix_repairs_missing_effects_from_imported_module_proc() {
        SymbolOwner::new().with_current(|| {
            let temp = TempDir::new().expect("tempdir");
            let module_path = temp.path().join("ARGV.xsh");
            fs::write(
                &module_path,
                "\
##! Kbuild fixture module.
## Returns a task status with an environment effect.
export proc image_task() [env] -> Int {
  1
}
",
            )
            .expect("write module");
            let entry_path = temp.path().join("main.xsh");
            let source = "\
use ARGV

proc build() [] -> Int {
  ARGV.image_task()
}
";
            let config = repair_config();
            let result = lint_one_file_with_fixes(
                0,
                &entry_path.to_string_lossy(),
                source.to_string(),
                &config,
            );
            let LintResultKind::Write { text, .. } = result.kind else {
                panic!("expected fixed source to be written");
            };

            assert!(text.contains("proc build() [env] -> Int"));
        });
    }

    #[test]
    fn lint_fix_repairs_entry_effects_with_unrelated_module_check_error() {
        SymbolOwner::new().with_current(|| {
            let temp = TempDir::new().expect("tempdir");
            let module_path = temp.path().join("ARGV.xsh");
            fs::write(
                &module_path,
                "\
##! Kbuild fixture module.
## Returns a task status with an environment effect.
export proc image_task() [env] -> Int {
  1
}

## Deliberately contains an unrelated module error.
export proc unrelated_bad() {
  1()
}
",
            )
            .expect("write module");
            let entry_path = temp.path().join("main.xsh");
            let source = "\
use ARGV

proc build() [] -> Int {
  ARGV.image_task()
}
";
            let config = repair_config();
            let result = lint_one_file_with_fixes(
                0,
                &entry_path.to_string_lossy(),
                source.to_string(),
                &config,
            );
            let LintResultKind::Write { text, .. } = result.kind else {
                panic!("expected fixed source to be written");
            };

            assert!(text.contains("proc build() [env] -> Int"));
        });
    }
}
