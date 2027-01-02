use crate::diagnostic::{Diagnostic, DiagnosticCode, DiagnosticRenderer, FixHint, Label};
use crate::modules::api_spec;
use crate::sema::check::{
    CheckOptions, CheckOutput, Checker, CompactDeclOutput, CompactFunctionSig, CompactTypeDefInfo,
    ErrorFamilyInfo, UndeclaredNamespace,
};
use crate::source::{SourceFile, SourceId, SourceMap, Span};
use crate::symbol::{Name, QualifiedName, SymbolOwner};
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaProgram, ArenaProgramBuilder, ArenaRange, ArenaStmtKind, CliEntryProjection, StmtId, UseStmtId,
};
use crate::syntax::cst::{LazyCst, SyntaxTree};

use crate::syntax::parser::{ArenaParseOutput, Parser};
use crate::syntax::token::TokenTable;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod module_graph;
pub use module_graph::{ModuleGraph, ModuleGraphImport, ModuleGraphNode, ModuleGraphTarget, resolve_module_graph};

#[derive(Clone, Debug)]
pub struct EntrySource {
    pub sources: SourceMap,
    pub source_id: SourceId,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug)]
pub struct CheckedEntry {
    pub sources: SourceMap,
    pub entry_source_id: SourceId,
    pub parsed: ArenaParseOutput,
    pub checked: Option<CheckOutput>,
}

#[derive(Clone, Debug)]
pub struct CompactFileUnit {
    source_id: SourceId,
    display_path: String,
    parsed: ArenaParseOutput,
    imports: Vec<CompactFileImport>,
    exports: Vec<CompactFileExport>,
    declaration_summary: CompactFileDeclarationSummary,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompactFileImport {
    pub statement: StmtId,
    pub path: Vec<Name>,
    pub alias: Option<Name>,
    pub resolved: Option<Arc<str>>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompactFileExport {
    pub statement: StmtId,
    pub exported: StmtId,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CompactFileDeclarationSummary {
    pub type_defs: usize,
    pub error_defs: usize,
    pub proc_defs: usize,
    pub pure_defs: usize,
    pub stream_defs: usize,
    pub module_contract_entries: usize,
}

#[derive(Clone, Debug)]
pub struct CompactModuleGraph {
    import_edges: Vec<CompactModuleImportEdge>,
    module_aliases: BTreeMap<Name, String>,
    qualified_procs: BTreeMap<QualifiedName, CompactFunctionSig>,
    qualified_pures: BTreeMap<QualifiedName, CompactFunctionSig>,
    qualified_streams: BTreeMap<QualifiedName, CompactFunctionSig>,
    qualified_schemes:
        BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>>,
    qualified_error_families: BTreeMap<QualifiedName, ErrorFamilyInfo>,
    type_defs: BTreeMap<Name, CompactTypeDefInfo>,
    exported_top_level_bindings: BTreeSet<Name>,
    diagnostics: Vec<Diagnostic>,
    source_order: Vec<(SourceId, String)>,
}

/// Either checked declarations or their published module graph can supply the
/// immutable schemes that lowering uses for qualified calls.
pub(crate) trait QualifiedFunctionSchemes {
    fn qualified_schemes(&self) -> &BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>>;
}

impl QualifiedFunctionSchemes for CompactModuleGraph {
    fn qualified_schemes(&self) -> &BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>> {
        &self.qualified_schemes
    }
}

impl QualifiedFunctionSchemes for CompactDeclOutput {
    fn qualified_schemes(&self) -> &BTreeMap<QualifiedName, Arc<crate::sema::schemes::TypeScheme>> {
        &self.function_schemes
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompactModuleImportEdge {
    pub importer: SourceId,
    pub statement: StmtId,
    pub path: Vec<Name>,
    pub alias: Option<Name>,
    pub resolved: Option<Arc<str>>,
    pub span: Span,
}

impl CompactFileUnit {
    pub fn new(
        display_path: impl Into<String>,
        source_id: SourceId,
        parsed: ArenaParseOutput,
    ) -> Self {
        let imports = collect_compact_file_imports(&parsed.arena);
        let exports = collect_compact_file_exports(&parsed.arena);
        let declaration_summary = compact_file_declaration_summary(&parsed.arena);
        Self {
            source_id,
            display_path: display_path.into(),
            parsed,
            imports,
            exports,
            declaration_summary,
        }
    }

    pub fn source_id(&self) -> SourceId {
        self.source_id
    }

    pub fn display_path(&self) -> &str {
        &self.display_path
    }

    pub fn parsed(&self) -> &ArenaParseOutput {
        &self.parsed
    }

    pub fn into_parsed(self) -> ArenaParseOutput {
        self.parsed
    }

    pub fn program(&self) -> &ArenaProgram {
        &self.parsed.arena
    }

    pub fn cst(&self) -> &SyntaxTree {
        self.parsed.cst.get()
    }

    pub fn token_table(&self) -> &TokenTable {
        self.parsed.cst.token_table()
    }

    pub fn parse_diagnostics(&self) -> &[Diagnostic] {
        &self.parsed.diagnostics
    }

    pub fn imports(&self) -> &[CompactFileImport] {
        &self.imports
    }

    pub fn exports(&self) -> &[CompactFileExport] {
        &self.exports
    }

    pub fn declaration_summary(&self) -> CompactFileDeclarationSummary {
        self.declaration_summary
    }

    pub fn root_statements(&self) -> impl Iterator<Item = StmtId> + '_ {
        self.parsed.arena.statement_ids()
    }

    pub fn module_statements(&self) -> impl Iterator<Item = (Name, StmtId)> + '_ {
        self.parsed.arena.modules.iter().flat_map(|module| {
            let name = module.name;
            self.parsed
                .arena
                .module_statements(module)
                .map(move |stmt| (name, stmt))
        })
    }
}

impl CompactModuleGraph {
    pub fn from_file_unit(file: &CompactFileUnit, declarations: &CompactDeclOutput) -> Self {
        let import_edges = file
            .imports()
            .iter()
            .map(|import| CompactModuleImportEdge {
                importer: file.source_id(),
                statement: import.statement,
                path: import.path.clone(),
                alias: import.alias,
                resolved: import.resolved.clone(),
                span: import.span,
            })
            .collect::<Vec<_>>();
        let module_aliases = import_edges
            .iter()
            .filter_map(|edge| {
                let alias = edge.alias.or_else(|| edge.path.last().copied())?;
                let resolved = edge
                    .resolved
                    .as_deref()
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        edge.path
                            .iter()
                            .map(|name| name.as_str().to_string())
                            .collect::<Vec<_>>()
                            .join(".")
                    });
                Some((alias, resolved))
            })
            .collect::<BTreeMap<_, _>>();
        let mut diagnostics = declarations.diagnostics.clone();
        diagnostics.extend(file.parse_diagnostics().iter().cloned());
        sort_diagnostics_by_source(&mut diagnostics);

        Self {
            import_edges,
            module_aliases,
            qualified_procs: declarations.qualified_procs.clone().into_iter().collect(),
            qualified_pures: declarations.qualified_pures.clone().into_iter().collect(),
            qualified_streams: declarations.qualified_streams.clone().into_iter().collect(),
            qualified_schemes: declarations.function_schemes.clone(),
            qualified_error_families: declarations
                .qualified_error_families
                .clone()
                .into_iter()
                .collect(),
            type_defs: declarations.types.clone().into_iter().collect(),
            exported_top_level_bindings: collect_exported_top_level_binding_names(file.program()),
            diagnostics,
            source_order: compact_module_source_order(file),
        }
    }

    pub fn import_edges(&self) -> &[CompactModuleImportEdge] {
        &self.import_edges
    }

    pub fn module_aliases(&self) -> &BTreeMap<Name, String> {
        &self.module_aliases
    }

    pub fn qualified_procs(&self) -> &BTreeMap<QualifiedName, CompactFunctionSig> {
        &self.qualified_procs
    }

    pub fn qualified_pures(&self) -> &BTreeMap<QualifiedName, CompactFunctionSig> {
        &self.qualified_pures
    }

    pub fn qualified_streams(&self) -> &BTreeMap<QualifiedName, CompactFunctionSig> {
        &self.qualified_streams
    }

    pub fn qualified_error_families(&self) -> &BTreeMap<QualifiedName, ErrorFamilyInfo> {
        &self.qualified_error_families
    }

    pub fn type_defs(&self) -> &BTreeMap<Name, CompactTypeDefInfo> {
        &self.type_defs
    }

    pub fn exported_top_level_bindings(&self) -> &BTreeSet<Name> {
        &self.exported_top_level_bindings
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn source_order(&self) -> &[(SourceId, String)] {
        &self.source_order
    }

    pub fn qualified_declaration_count(&self) -> usize {
        self.qualified_procs.len()
            + self.qualified_pures.len()
            + self.qualified_streams.len()
            + self.qualified_error_families.len()
    }
}

impl CheckedEntry {
    pub fn entry_source_text(&self) -> Option<&str> {
        self.sources
            .get(self.entry_source_id)
            .map(|source| source.text())
    }

    pub fn check_diagnostics(&self) -> &[Diagnostic] {
        self.checked
            .as_ref()
            .map(|checked| checked.diagnostics.as_slice())
            .unwrap_or(&[])
    }

    pub fn render_parse_diagnostics(&self) -> String {
        DiagnosticRenderer::new().render(&self.parsed.diagnostics, &self.sources)
    }

    pub fn render_check_diagnostics(&self) -> String {
        DiagnosticRenderer::new().render(self.check_diagnostics(), &self.sources)
    }
}

pub fn parse_script(script: &str) -> Result<(SourceMap, ArenaParseOutput), std::io::Error> {
    parse_script_with_module_roots(script, &[])
}

pub fn parse_script_with_module_roots(
    script: &str,
    module_roots: &[PathBuf],
) -> Result<(SourceMap, ArenaParseOutput), std::io::Error> {
    let bytes = fs::read(script)?;
    Ok(parse_load_entry_source_arena_only(
        script,
        entry_source_from_path(Path::new(script), bytes),
        module_roots.to_vec(),
    ))
}

pub fn entry_source_from_text(file: &str, text: String) -> EntrySource {
    let mut sources = SourceMap::new();
    let source_id = sources.add_file(file, text);
    EntrySource {
        sources,
        source_id,
        diagnostics: Vec::new(),
    }
}

pub(crate) fn entry_source_from_path(path: &Path, bytes: Vec<u8>) -> EntrySource {
    let mut entry = entry_source_from_bytes(&path.to_string_lossy(), bytes);
    if let Ok(origin) = path.canonicalize() && origin.is_file() {
        entry.sources.record_origin(entry.source_id, origin);
    }
    entry
}

pub fn entry_source_from_bytes(file: &str, bytes: Vec<u8>) -> EntrySource {
    let mut sources = SourceMap::new();
    let (source_id, diagnostics) = add_source_bytes(&mut sources, file, bytes);
    EntrySource { sources, source_id, diagnostics }
}

/// Add source bytes without crossing an invalid UTF-8 boundary silently.
/// Lossy text is retained only so the diagnostic can point at the bad bytes.
pub fn add_source_bytes(
    sources: &mut SourceMap,
    file: &str,
    bytes: Vec<u8>,
) -> (SourceId, Vec<Diagnostic>) {
    match sources.add_file_from_utf8(file, bytes.clone()) {
        Ok(source_id) => (source_id, Vec::new()),
        Err(error) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let offset = error.offset.min(text.len());
            let source_id = sources.add_file(file, text);
            (source_id, vec![
                Diagnostic::error("source file is not valid UTF-8")
                    .with_code(DiagnosticCode::SourceInvalidUtf8)
                    .with_label(Label::primary(
                        Span::new(source_id, offset, offset),
                        "invalid UTF-8 starts here",
                    )),
            ])
        }
    }
}

fn compact_file_statement_ids(program: &ArenaProgram) -> Vec<StmtId> {
    let mut statements = program.statement_ids().collect::<Vec<_>>();
    for module in &program.modules {
        statements.extend(program.module_statements(module));
    }
    statements
}

fn collect_compact_file_imports(program: &ArenaProgram) -> Vec<CompactFileImport> {
    compact_file_statement_ids(program)
        .into_iter()
        .filter_map(|statement| {
            let stmt = program.arena.stmt(statement);
            let ArenaStmtKind::Use(use_id) = stmt.kind else {
                return None;
            };
            let use_stmt = program.arena.use_stmt(use_id);
            Some(CompactFileImport {
                statement,
                path: program.arena.names(use_stmt.path).collect(),
                alias: use_stmt.alias,
                resolved: use_stmt.resolved.clone(),
                span: stmt.span,
            })
        })
        .collect()
}

fn collect_compact_file_exports(program: &ArenaProgram) -> Vec<CompactFileExport> {
    compact_file_statement_ids(program)
        .into_iter()
        .filter_map(|statement| {
            let stmt = program.arena.stmt(statement);
            let ArenaStmtKind::Export(exported) = stmt.kind else {
                return None;
            };
            Some(CompactFileExport {
                statement,
                exported,
                span: stmt.span,
            })
        })
        .collect()
}

fn compact_file_declaration_summary(program: &ArenaProgram) -> CompactFileDeclarationSummary {
    let mut summary = CompactFileDeclarationSummary::default();
    for statement in compact_file_statement_ids(program) {
        add_compact_file_declaration(program, statement, &mut summary);
    }
    summary
}

fn add_compact_file_declaration(
    program: &ArenaProgram,
    statement: StmtId,
    summary: &mut CompactFileDeclarationSummary,
) {
    match program.arena.stmt(statement).kind {
        ArenaStmtKind::Export(inner) => add_compact_file_declaration(program, inner, summary),
        ArenaStmtKind::TypeDef(def) => {
            summary.type_defs += 1;
            if let crate::syntax::arena::ArenaTypeDefBody::ModuleContract { entries, .. } =
                program.arena.type_def(def).body
            {
                summary.module_contract_entries +=
                    program.arena.module_contract_entries(entries).len();
            }
        }
        ArenaStmtKind::ErrorDef(_) => summary.error_defs += 1,
        ArenaStmtKind::ProcDef(_) | ArenaStmtKind::CliMain(_) => summary.proc_defs += 1,
        ArenaStmtKind::PureDef(_) => summary.pure_defs += 1,
        ArenaStmtKind::StreamDef(_) => summary.stream_defs += 1,
        _ => {}
    }
}

fn collect_exported_top_level_binding_names(program: &ArenaProgram) -> BTreeSet<Name> {
    let mut names = BTreeSet::new();
    for statement in program.statement_ids() {
        collect_exported_top_level_binding_name(program, statement, &mut names);
    }
    names
}

fn compact_module_source_order(file: &CompactFileUnit) -> Vec<(SourceId, String)> {
    let mut sources = vec![(file.source_id(), file.display_path().to_string())];
    for module in &file.program().modules {
        sources.push((module.source_id, module.key.clone()));
    }
    sources.sort_by_key(|(source_id, display)| (*source_id, display.clone()));
    sources
}

fn collect_exported_top_level_binding_name(
    program: &ArenaProgram,
    statement: StmtId,
    names: &mut BTreeSet<Name>,
) {
    if let ArenaStmtKind::Export(inner) = program.arena.stmt(statement).kind {
        names.extend(declared_name(program, inner));
    }
}

/// The name a declaration or a plain binding introduces.
fn declared_name(program: &ArenaProgram, statement: StmtId) -> Option<Name> {
    match program.arena.stmt(statement).kind {
        ArenaStmtKind::Let { target, .. }
        | ArenaStmtKind::Const { target, .. }
        | ArenaStmtKind::Var { target, .. } => {
            if let ArenaBindingTargetKind::Name(name) = program.arena.binding_target(target).kind {
                Some(name)
            } else {
                None
            }
        }
        ArenaStmtKind::ProcDef(def)
        | ArenaStmtKind::PureDef(def)
        | ArenaStmtKind::StreamDef(def) => Some(program.arena.function_def(def).name),
        ArenaStmtKind::TypeDef(def) => Some(program.arena.type_def(def).name),
        ArenaStmtKind::ErrorDef(def) => Some(program.arena.error_def(def).name),
        ArenaStmtKind::Use(_)
        | ArenaStmtKind::Export(_)
        | ArenaStmtKind::Assign { .. }
        | ArenaStmtKind::CliMain(_)
        | ArenaStmtKind::SignalHook(_)
        | ArenaStmtKind::Return(_)
        | ArenaStmtKind::Yield(_)
        | ArenaStmtKind::YieldDelegate(_)
        | ArenaStmtKind::Defer(..)
        | ArenaStmtKind::If { .. }
        | ArenaStmtKind::While { .. }
        | ArenaStmtKind::For { .. }
        | ArenaStmtKind::Loop { .. }
        | ArenaStmtKind::Guard { .. }
        | ArenaStmtKind::Sugar { .. }
        | ArenaStmtKind::Assert { .. }
        | ArenaStmtKind::Break { .. }
        | ArenaStmtKind::Continue
        | ArenaStmtKind::Exit(_)
        | ArenaStmtKind::Match { .. }
        | ArenaStmtKind::Command(_)
        | ArenaStmtKind::TailBareIdent(_)
        | ArenaStmtKind::Expr(_) => None,
    }
}

fn sort_diagnostics_by_source(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by_key(|diagnostic| {
        let span = diagnostic_primary_span(diagnostic);
        (
            span.map(|span| span.source_id)
                .unwrap_or_else(|| SourceId::new(u32::MAX as usize)),
            span.map(|span| span.start()).unwrap_or(usize::MAX),
            span.map(|span| span.end()).unwrap_or(usize::MAX),
            diagnostic.code.map(DiagnosticCode::name),
            diagnostic.message.clone(),
        )
    });
}

fn diagnostic_primary_span(diagnostic: &Diagnostic) -> Option<Span> {
    diagnostic
        .span
        .or_else(|| diagnostic.labels.first().map(|label| label.span))
}

pub fn parse_load_check_text(
    file: &str,
    text: String,
    module_roots: Vec<PathBuf>,
    options: CheckOptions,
) -> CheckedEntry {
    parse_load_check_entry_source(
        file,
        entry_source_from_text(file, text),
        module_roots,
        options,
    )
}

pub fn parse_load_check_bytes(
    file: &str,
    bytes: Vec<u8>,
    module_roots: Vec<PathBuf>,
    options: CheckOptions,
) -> CheckedEntry {
    parse_load_check_entry_source(
        file,
        entry_source_from_bytes(file, bytes),
        module_roots,
        options,
    )
}

pub fn parse_load_check_file(
    file: &str,
    module_roots: Vec<PathBuf>,
    options: CheckOptions,
) -> Result<CheckedEntry, std::io::Error> {
    let bytes = fs::read(file)?;
    Ok(parse_load_check_bytes(file, bytes, module_roots, options))
}

pub fn parse_load_check_entry_source(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    options: CheckOptions,
) -> CheckedEntry {
    parse_load_check_entry_source_with_token_table(file, entry_source, module_roots, options, None)
}

pub fn parse_load_check_entry_source_with_token_table(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    options: CheckOptions,
    token_table: Option<TokenTable>,
) -> CheckedEntry {
    let _ = token_table;
    let entry_source_id = entry_source.source_id;
    let (sources, parsed) = parse_load_entry_source_arena_only(file, entry_source, module_roots.clone());
    sources
        .get(entry_source_id)
        .expect("entry source id must exist in the source map");
    let ArenaParseOutput {
        arena,
        cst,
        diagnostics,
    } = parsed;
    let type_program = Arc::new(arena);
    let mut checked = diagnostics.is_empty().then(|| {
        Checker::check_arena_with_sources_options_and_type_program(
            &type_program,
            &sources,
            entry_source_id,
            options,
            Arc::clone(&type_program),
        )
    });
    if let Some(checked) = &mut checked {
        offer_missing_imports(&mut checked.diagnostics, &sources, &module_roots);
    }
    let arena = match Arc::try_unwrap(type_program) {
        Ok(arena) => arena,
        Err(_) => panic!("checker retained the loader's type program"),
    };
    CheckedEntry {
        sources,
        entry_source_id,
        parsed: ArenaParseOutput {
            arena,
            cst,
            diagnostics,
        },
        checked,
    }
}

pub fn parse_load_entry_source_compact_file_unit(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
) -> (SourceMap, CompactFileUnit) {
    let entry_source_id = entry_source.source_id;
    let (sources, parsed) = parse_load_entry_source_arena_only(file, entry_source, module_roots);
    (sources, CompactFileUnit::new(file, entry_source_id, parsed))
}

/// How an entry source links standard-library implementation modules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StdlibLinkage {
    /// Attach every embedded implementation module the program can reach, and
    /// lower its standard calls to those prepared functions.
    Prepare,
    /// Leave embedded sources out of this program and lower its standard calls
    /// to implementations a loading program already prepared.
    ///
    /// Used for dynamically loaded user modules: the loading program prepared
    /// the complete applicable set before execution, so the loaded module must
    /// not reparse standard-library source to reach the same functions.
    LinkToPrepared,
}

pub fn parse_load_entry_source_arena_only(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
) -> (SourceMap, ArenaParseOutput) {
    parse_load_entry_source_arena_only_with_linkage(
        file,
        entry_source,
        module_roots,
        StdlibLinkage::Prepare,
    )
}

pub fn parse_load_entry_source_arena_only_with_linkage(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    linkage: StdlibLinkage,
) -> (SourceMap, ArenaParseOutput) {
    parse_load_entry_source_arena_only_with_overrides(file, entry_source, module_roots, linkage, Vec::new(), || false)
        .expect("unconditional entry loading cannot be cancelled")
}

/// Loads replacement module bytes at their existing canonical paths, keeping
/// entry parsing and standard-library linkage identical to ordinary loading.
/// Returns `LoadCancelled` when the callback requests cancellation between
/// sources or recursive imports.
pub fn parse_load_entry_source_arena_only_with_overrides(
    file: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    linkage: StdlibLinkage,
    source_overrides: Vec<(String, Vec<u8>)>,
    cancellation_requested: impl FnMut() -> bool,
) -> Result<(SourceMap, ArenaParseOutput), LoadCancelled> {
    load_entry_source(&entry_import_path(Path::new(file)), entry_source, module_roots, linkage, source_overrides, EntryScope::Complete, None, cancellation_requested)
        .map(|(sources, parsed, _)| (sources, parsed))
}

#[derive(Clone, Copy)]
pub(crate) enum EntryScope {
    Complete,
    Cli(CliEntryProjection),
}

/// The file behind a path, whatever its spelling: a case-folding file system
/// resolves several spellings to one file, and `canonicalize` keeps them apart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FileIdentity {
    device: u64,
    inode: u64,
}

impl FileIdentity {
    fn of(metadata: &fs::Metadata) -> Self {
        Self { device: metadata.dev(), inode: metadata.ino() }
    }

    fn at(path: &Path) -> Option<Self> {
        path.metadata().ok().as_ref().map(Self::of)
    }
}

pub(crate) struct EntryOperand<'path> {
    pub(crate) path: &'path Path,
    pub(crate) importer: PathBuf,
    canonical: Option<PathBuf>,
    file: Option<FileIdentity>,
    cacheable: bool,
}

impl<'path> EntryOperand<'path> {
    pub(crate) fn from_file(path: &'path Path, file: &fs::File) -> Self {
        let canonical = path.canonicalize().ok();
        let is_link = path.symlink_metadata().is_ok_and(|metadata| metadata.file_type().is_symlink());
        let importer = if is_link { canonical.as_deref().unwrap_or(path) } else { path }.to_owned();
        let opened = file.metadata().ok();
        let file = opened.as_ref().map(FileIdentity::of);
        let cacheable = opened.is_some_and(|opened| opened.is_file())
            && canonical.as_ref().is_some_and(|canonical| FileIdentity::at(canonical) == file);
        Self { path, importer, canonical, file, cacheable }
    }

    pub(crate) fn uncached(path: &'path Path) -> Self {
        Self { path, importer: entry_import_path(path), canonical: None, file: None, cacheable: false }
    }

    pub(crate) fn file(&self) -> Option<FileIdentity> {
        self.file
    }

    /// The directory the module's relative imports resolve in.
    pub(crate) fn directory(&self) -> Option<FileIdentity> {
        self.resolved_path().parent().and_then(FileIdentity::at)
    }

    /// Whether `other` still names this operand's file in the same directory.
    pub(crate) fn is_spelled(&self, other: &Path) -> bool {
        self.file.is_some() && FileIdentity::at(other) == self.file
            && self.directory().is_some_and(|directory| other.parent().and_then(FileIdentity::at) == Some(directory))
    }

    pub(crate) fn cache_path(&self) -> Option<&Path> {
        self.canonical.as_deref().filter(|_| self.cacheable)
    }

    pub(crate) fn resolved_path(&self) -> &Path {
        self.canonical.as_deref().unwrap_or(self.path)
    }

    pub(crate) fn for_module(path: &'path Path, file: &fs::File) -> Self {
        let mut operand = Self::from_file(path, file);
        if path.to_str().is_none() {
            operand.importer = entry_import_path(Path::new(path.to_string_lossy().as_ref()));
            operand.cacheable = false;
        } else if path.components().any(|part| part == std::path::Component::ParentDir)
            && let Some(resolved) = operand.cache_path()
        {
            // Keep relative import probes valid after an alternate spelling's
            // intermediate directory is removed. The OS resolves symlinks before `..`.
            operand.importer = resolved.to_owned();
        }
        operand
    }
}

pub(crate) fn load_entry_for_run(
    operand: &EntryOperand<'_>, entry_source: EntrySource, roots: Vec<PathBuf>, requested: EntryScope, probes: Option<&mut EntryProbes>,
) -> (SourceMap, ArenaParseOutput, EntryScope) {
    load_entry_source(&operand.importer, entry_source, roots, StdlibLinkage::Prepare, Vec::new(), requested, probes,
        || {
            crate::runtime::process::preparation_checkpoint();
            false
        })
        .expect("entry loading ends the process instead of cancelling")
}

fn load_entry_source(
    importer: &Path,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    linkage: StdlibLinkage,
    source_overrides: Vec<(String, Vec<u8>)>,
    requested: EntryScope,
    probes: Option<&mut EntryProbes>,
    mut cancellation_requested: impl FnMut() -> bool,
) -> Result<(SourceMap, ArenaParseOutput, EntryScope), LoadCancelled> {
    check_load_cancellation(&mut cancellation_requested)?;
    let EntrySource {
        mut sources,
        source_id,
        diagnostics,
    } = entry_source;
    if !diagnostics.is_empty() {
        return Ok((
            sources,
            ArenaParseOutput {
                arena: Default::default(),
                cst: LazyCst::empty(source_id),
                diagnostics,
            },
            EntryScope::Complete,
        ));
    }
    let text = sources
        .get(source_id)
        .expect("source was just inserted")
        .text();
    let token_capacity = text.len() / 4 + 1;
    let mut builder = ArenaProgramBuilder::with_token_capacity(token_capacity);
    let root = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
    check_load_cancellation(&mut cancellation_requested)?;
    let cst = root.cst;
    let mut diagnostics = root.diagnostics;
    let mut root_statements = root.statements;
    let mut scope = EntryScope::Complete;
    if diagnostics.is_empty()
        && let EntryScope::Cli(projection) = requested
        && let Some(statements) = builder.project_cli_entry(root_statements, text, projection)
    {
        match projection {
            CliEntryProjection::DeclaredHelp | CliEntryProjection::Interface => {
                let arena = builder.finish_with_statements(statements);
                return Ok((sources, ArenaParseOutput { arena, cst, diagnostics }, requested));
            }
            CliEntryProjection::Command(_) => {
                root_statements = statements;
                scope = requested;
            }
        }
    }
    let mut loaded = FxHashSet::default();
    if diagnostics.is_empty() {
        let mut loader = ModuleLoader::new(&mut sources, &mut builder);
        loader.entry_probes = probes;
        for (key, bytes) in source_overrides {
            loader.set_source_override(key, bytes);
        }
        let imports = loader.load_imports_with_cancellation(importer, root_statements, &module_roots, &mut cancellation_requested)?;
        runtime_import_diagnostics(&imports, &loader.finish(), &mut loaded, &mut diagnostics);
        if linkage == StdlibLinkage::Prepare {
            let mut embedded = EmbeddedModuleLoader::new(&mut sources, &mut builder);
            embedded.load_stdlib_modules(source_id);
            diagnostics.extend(embedded.diagnostics);
        }
    }
    check_load_cancellation(&mut cancellation_requested)?;
    let mut arena = builder.finish_with_statements(root_statements);
    arena.modules.retain(|module| module.internal || loaded.contains(&module.key));
    Ok((
        sources,
        ArenaParseOutput {
            arena,
            cst,
            diagnostics,
        },
        scope,
    ))
}

pub(crate) struct DynamicLoadWorkspace {
    sources: SourceMap,
    program: ArenaProgram,
    modules: FxHashMap<(String, String), LoadedModule>,
    records: crate::sema::check::SharedModuleRecords,
}

impl Default for DynamicLoadWorkspace {
    fn default() -> Self {
        Self { sources: SourceMap::process_unique(), program: ArenaProgram::default(), modules: FxHashMap::default(), records: Default::default() }
    }
}

pub(crate) struct WorkspaceLoad {
    pub sources: SourceMap,
    pub parsed: ArenaParseOutput,
    pub entry_id: SourceId,
    pub records: crate::sema::check::SharedModuleRecords,
    pub import_resolutions: Vec<ImportResolutionSnapshot>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceIdentity {
    dev: u64,
    ino: u64,
    file_type: fs::FileType,
    ctime_sec: i64,
    ctime_nsec: i64,
}

impl SourceIdentity {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
            file_type: metadata.file_type(),
            ctime_sec: metadata.ctime(),
            ctime_nsec: metadata.ctime_nsec(),
        }
    }

    fn regular(&self) -> bool {
        self.file_type.is_file()
    }
}

#[derive(Clone)]
struct SourceRead {
    bytes: Vec<u8>,
    identity: SourceIdentity,
}

#[derive(Clone)]
struct SourceReadFailure {
    kind: std::io::ErrorKind,
    message: String,
}

#[derive(Default)]
pub(crate) struct ModuleSourceReads {
    reads: RefCell<FxHashMap<PathBuf, Result<SourceRead, SourceReadFailure>>>,
}

impl ModuleSourceReads {
    /// Visit the bytes after the same opened-file freshness check, without
    /// copying a memoized source merely to compare it with an earlier row.
    pub(crate) fn with_opened_regular_bytes<T>(&self, path: &Path, mut file: fs::File, metadata: &fs::Metadata, visit: impl FnOnce(&[u8]) -> T) -> Option<T> {
        let identity = SourceIdentity::of(metadata);
        if let Some(read) = self.reads.borrow().get(path) {
            let previous = read.as_ref().ok()?;
            return (previous.identity == identity).then(|| visit(&previous.bytes));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        if SourceIdentity::of(&file.metadata().ok()?) != identity { return None; }
        let mut reads = self.reads.borrow_mut();
        let stored = reads.entry(path.to_owned()).insert_entry(Ok(SourceRead { identity, bytes }));
        Some(visit(&stored.get().as_ref().ok()?.bytes))
    }

    fn read(&self, path: &Path) -> Result<SourceRead, SourceReadFailure> {
        if let Some(read) = self.reads.borrow().get(path) {
            return read.clone();
        }
        let read = (|| {
            let mut file = fs::File::open(path)
                .map_err(|error| SourceReadFailure { kind: error.kind(), message: format!("`{}`: {error}", path.display()) })?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .map_err(|error| SourceReadFailure { kind: error.kind(), message: format!("`{}`: {error}", path.display()) })?;
            let metadata = file
                .metadata()
                .map_err(|error| SourceReadFailure { kind: error.kind(), message: format!("`{}`: {error}", path.display()) })?;
            Ok(SourceRead { bytes, identity: SourceIdentity::of(&metadata) })
        })();
        self.reads.borrow_mut().insert(path.to_path_buf(), read.clone());
        read
    }
}

pub(crate) struct ImportResolutionSnapshot {
    pub key: String,
    pub importer: PathBuf,
    pub path: Vec<Name>,
    pub candidate: PathBuf,
    pub identity: SourceIdentity,
    pub bytes: Option<Vec<u8>>,
}

impl ImportResolutionSnapshot {
    pub(crate) fn unchanged(&self, roots: &[PathBuf], reads: &ModuleSourceReads) -> bool {
        let candidates = resolve_module_path_candidates(&self.importer, &self.path, roots, ModuleSearch::Environment);
        let Some(index) = candidates.iter().position(|candidate| *candidate == self.candidate) else {
            return false;
        };
        for earlier in &candidates[..index] {
            match fs::metadata(earlier) {
                Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {}
                _ => return false,
            }
        }
        let Ok(metadata) = fs::metadata(&self.candidate) else { return false; };
        if self.identity.regular() {
            metadata.is_file() && module_key(&self.candidate) == self.key
                && reads.read(&self.candidate).is_ok_and(|read| {
                    read.identity.regular() && Some(&read.bytes) == self.bytes.as_ref()
                })
        } else {
            SourceIdentity::of(&metadata) == self.identity
        }
    }
}

pub(crate) struct WorkspaceStale;

impl DynamicLoadWorkspace {
    #[cfg(test)]
    pub(crate) fn module_records(&self) -> &crate::sema::check::SharedModuleRecords { &self.records }

    pub(crate) fn load_entry(
        &mut self, file: &str, importer: &Path, bytes: Vec<u8>, roots: &[PathBuf],
        reads: &ModuleSourceReads, probes: Option<&mut EntryProbes>,
    ) -> Result<WorkspaceLoad, WorkspaceStale> {
        let mut sources = self.sources.clone();
        let (entry_id, mut diagnostics) = add_source_bytes(&mut sources, file, bytes);
        let text = sources.get(entry_id).expect("entry source exists").text();
        let symbols = self.program.symbol_owner().clone();
        let (mut builder, root, needs_workspace) = symbols.with_current(|| {
            let parser = Parser::from_source_for_preparation(entry_id, text, symbols.clone());
            let needs_workspace = parser.may_import_modules();
            let mut builder = if needs_workspace {
                ArenaProgramBuilder::resume(self.program.clone())
            } else {
                ArenaProgramBuilder::with_token_capacity_and_symbols(0, symbols.clone())
            };
            let root = parser.parse_into_arena_builder(&mut builder);
            (builder, root, needs_workspace)
        });
        diagnostics.extend(root.diagnostics);
        if !needs_workspace {
            let arena = builder.finish_with_statements(root.statements);
            return Ok(WorkspaceLoad { sources, parsed: ArenaParseOutput { arena, cst: root.cst, diagnostics }, entry_id, records: Default::default(), import_resolutions: Vec::new() });
        }
        let mut loaded = FxHashSet::default();
        let mut stale = false;
        let mut selected = FxHashMap::default();
        let mut import_resolutions = Vec::new();
        let mut parsed_new_module = false;
        if diagnostics.is_empty() {
            let known_modules = self.modules.len();
            let mut loader = ModuleLoader::new(&mut sources, &mut builder);
            loader.resolution_reads = Some(reads);
            loader.entry_probes = probes;
            loader.workspace_modules = Some(std::mem::take(&mut self.modules));
            let imports = loader.load_imports(importer, root.statements, roots);
            stale = loader.workspace_stale;
            if !stale {
                runtime_import_diagnostics(&imports, &loader.modules, &mut loaded, &mut diagnostics);
                collect_import_resolutions(importer, &imports, &loader.modules, &mut FxHashSet::default(), &mut import_resolutions);
                for key in &loaded {
                    let module = loader.modules.get(key).expect("loaded module exists");
                    selected.insert(key.clone(), module.statements);
                }
            }
            self.modules = loader.finish_workspace();
            parsed_new_module = self.modules.len() != known_modules;
        }
        if stale { return Err(WorkspaceStale); }
        let mut arena = builder.finish_with_statements(root.statements);
        if parsed_new_module {
            self.records.retain_arena_prefix(&arena);
            self.program = arena.clone();
            self.sources = sources.clone();
        }
        arena.modules.retain(|module| module.internal || selected.get(&module.key) == Some(&module.statements));
        Ok(WorkspaceLoad { sources, parsed: ArenaParseOutput { arena, cst: root.cst, diagnostics }, entry_id, records: self.records.clone(), import_resolutions })
    }
}

fn collect_import_resolutions(
    importer: &Path,
    imports: &[LoadedImport],
    modules: &FxHashMap<String, LoadedModule>,
    seen: &mut FxHashSet<String>,
    output: &mut Vec<ImportResolutionSnapshot>,
) {
    for import in imports {
        if let (Some(source), ImportResolution::Found(key, _)) = (&import.source, &import.resolution) {
            output.push(ImportResolutionSnapshot {
                key: key.clone(),
                importer: importer.to_path_buf(),
                path: import.path.clone(),
                candidate: source.candidate.clone(),
                identity: source.identity,
                bytes: source.bytes.clone(),
            });
        }
        if let Some(target) = &import.target
            && seen.insert(target.clone())
            && let Some(module) = modules.get(target)
        {
            collect_import_resolutions(&module.path, &module.imports, modules, seen, output);
        }
    }
}

/// Arena-only load into a shared source map (no old `Program`). Used by tooling
/// that checks several entry files against one `SourceMap` (e.g. `xsht check`).
pub fn parse_load_entry_source_shared_arena_only(
    file: &str,
    source_id: SourceId,
    sources: &mut SourceMap,
    module_roots: Vec<PathBuf>,
) -> ArenaParseOutput {
    let text = sources
        .get(source_id)
        .expect("source must be in shared map")
        .text();
    let token_capacity = text.len() / 4 + 1;
    let mut builder = ArenaProgramBuilder::with_token_capacity(token_capacity);
    let root = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
    let cst = root.cst;
    let mut diagnostics = root.diagnostics;
    let root_statements = root.statements;
    let mut loaded = FxHashSet::default();
    if diagnostics.is_empty() {
        let mut loader = ModuleLoader::new(sources, &mut builder);
        let imports = loader.load_imports(&entry_import_path(Path::new(file)), root_statements, &module_roots);
        runtime_import_diagnostics(&imports, &loader.finish(), &mut loaded, &mut diagnostics);
        // Tooling that checks or lints a workspace must see the same standard
        // implementations the runner would prepare, or a script-backed call
        // would look unlowerable to the checker while running fine.
        let mut embedded = EmbeddedModuleLoader::new(sources, &mut builder);
        embedded.load_stdlib_modules(source_id);
        diagnostics.extend(embedded.diagnostics);
    }
    let mut arena = builder.finish_with_statements(root_statements);
    arena.modules.retain(|module| module.internal || loaded.contains(&module.key));
    ArenaParseOutput {
        arena,
        cst,
        diagnostics,
    }
}

/// Source bytes and import roots for one entry in a shared tooling workspace.
pub struct ArenaEntryInput {
    pub file: String,
    /// Native filesystem path, if the bytes were read from a real file.
    pub path: Option<PathBuf>,
    pub bytes: Vec<u8>,
    pub module_roots: Vec<PathBuf>,
}

/// One entry's root range and source-local loading result in a shared arena.
pub struct LoadedArenaEntry {
    pub file: String,
    pub source_id: SourceId,
    pub statements: ArenaRange,
    pub cst: LazyCst,
    pub diagnostics: Vec<Diagnostic>,
}

/// Several entry roots and their common imports in one immutable arena/session.
pub struct LoadedArenaWorkspace {
    pub sources: Arc<SourceMap>,
    pub program: Arc<ArenaProgram>,
    pub entries: Vec<LoadedArenaEntry>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoadCancelled;

/// Parse entry roots into one arena and resolve shared imports once.
///
/// Each entry keeps its own loading diagnostics while dependencies are added
/// only once to the common arena. Callers create a new workspace after any
/// source edit so cached semantic facts remain tied to these exact identities.
pub fn parse_load_entries_shared_arena_only(
    inputs: Vec<ArenaEntryInput>,
) -> LoadedArenaWorkspace {
    parse_load_entries_shared_arena_only_with_cancellation(inputs, || false)
        .expect("unconditional shared workspace loading cannot be cancelled")
}

pub fn parse_load_entries_shared_arena_only_with_cancellation(
    inputs: Vec<ArenaEntryInput>,
    mut cancellation_requested: impl FnMut() -> bool,
) -> Result<LoadedArenaWorkspace, LoadCancelled> {
    check_load_cancellation(&mut cancellation_requested)?;
    let mut sources = SourceMap::new();
    let token_capacity = inputs
        .iter()
        .map(|input| input.bytes.len() / 4 + 1)
        .sum();
    let mut builder = ArenaProgramBuilder::with_token_capacity(token_capacity);
    let mut entries = Vec::with_capacity(inputs.len());
    let mut entry_loads = Vec::with_capacity(inputs.len());
    for input in inputs {
        check_load_cancellation(&mut cancellation_requested)?;
        let (source_id, mut diagnostics) = add_source_bytes(&mut sources, &input.file, input.bytes);
        if let Some(path) = input.path && let Ok(origin) = path.canonicalize() && origin.is_file() {
            sources.record_origin(source_id, origin);
        }
        let source = sources
            .get(source_id)
            .expect("entry source was just inserted")
            .text();
        let parsed = if diagnostics.is_empty() {
            Parser::parse_source_into_arena_builder(source_id, source, &mut builder)
        } else {
            crate::syntax::parser::ArenaParseFragment {
                statements: ArenaRange::default(),
                cst: LazyCst::empty(source_id),
                diagnostics: Vec::new(),
            }
        };
        check_load_cancellation(&mut cancellation_requested)?;
        diagnostics.extend(parsed.diagnostics);
        entry_loads.push((input.file.clone(), input.module_roots, diagnostics.is_empty()));
        entries.push(LoadedArenaEntry {
            file: input.file,
            source_id,
            statements: parsed.statements,
            cst: parsed.cst,
            diagnostics,
        });
    }

    let mut loaded = FxHashSet::default();
    {
        let mut loader = ModuleLoader::new_shared_workspace(&mut sources, &mut builder);
        let mut root_imports = Vec::with_capacity(entries.len());
        for ((file, module_roots, load_imports), entry) in
            entry_loads.iter().zip(&entries)
        {
            root_imports.push(if *load_imports {
                loader.load_imports_with_cancellation(
                    &entry_import_path(Path::new(file)),
                    entry.statements,
                    module_roots,
                    &mut cancellation_requested,
                )?
            } else {
                Vec::new()
            });
        }
        let modules = loader.finish();
        for (entry, imports) in entries.iter_mut().zip(&root_imports) {
            runtime_import_diagnostics(imports, &modules, &mut loaded, &mut entry.diagnostics);
            loaded.clear();
        }
    }

    if let Some(entry) = entries.first() {
        check_load_cancellation(&mut cancellation_requested)?;
        let mut embedded = EmbeddedModuleLoader::new(&mut sources, &mut builder);
        embedded.load_stdlib_modules(entry.source_id);
        for entry in &mut entries {
            entry.diagnostics.extend(embedded.diagnostics.iter().cloned());
        }
    }

    check_load_cancellation(&mut cancellation_requested)?;

    let root_statements = entries
        .first()
        .map_or_else(ArenaRange::default, |entry| entry.statements);
    let program = builder.finish_with_statements(root_statements);
    Ok(LoadedArenaWorkspace {
        sources: Arc::new(sources),
        program: Arc::new(program),
        entries,
    })
}

fn check_load_cancellation(
    cancellation_requested: &mut impl FnMut() -> bool,
) -> Result<(), LoadCancelled> {
    if cancellation_requested() {
        Err(LoadCancelled)
    } else {
        Ok(())
    }
}

/// A parsed file and its imports in one shared source map and arena.
/// Parser recovery is retained for syntax migration; execution checks only
/// files reachable through imports whose source parsed successfully.
pub struct LoadedModule {
    original_bytes: Vec<u8>,
    pub key: String,
    pub path: PathBuf,
    pub source_id: SourceId,
    pub text: String,
    pub statements: ArenaRange,
    pub imports: Vec<LoadedImport>,
    pub diagnostics: Vec<Diagnostic>,
    pub module_roots: Vec<PathBuf>,
}

#[derive(Clone)]
pub struct LoadedImport {
    resolution: ImportResolution,
    pub use_id: UseStmtId,
    pub path: Vec<Name>,
    pub span: Span,
    pub target: Option<String>,
    pub diagnostic: Option<Diagnostic>,
    source: Option<ResolvedSource>,
}

#[derive(Clone)]
pub(crate) struct ResolvedSource {
    pub candidate: PathBuf,
    pub identity: SourceIdentity,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq)]
enum ImportResolution {
    Standard,
    Missing(Arc<[PathBuf]>),
    Found(String, String),
    ReadError(String),
}

/// Loads each user file once, including files shared by several entry roots.
/// The caller keeps the source map and arena so entry parsing and embedded
/// implementations use the same source and syntax identities.
pub struct ModuleLoader<'a, 'b> {
    sources: &'a mut SourceMap,
    arena: &'a mut ArenaProgramBuilder<'b>,
    modules: FxHashMap<String, LoadedModule>,
    stack: Vec<String>,
    source_overrides: FxHashMap<String, Vec<u8>>,
    resolution_scoped: bool,
    primary_contexts: FxHashMap<String, Vec<PathBuf>>,
    contextual_modules: FxHashMap<(String, Vec<PathBuf>), String>,
    context_ids: FxHashMap<Vec<PathBuf>, usize>,
    next_context_id: usize,
    workspace_modules: Option<FxHashMap<(String, String), LoadedModule>>,
    workspace_stale: bool,
    entry_probes: Option<&'a mut EntryProbes>,
    resolution_reads: Option<&'a ModuleSourceReads>,
    validated: FxHashSet<String>,
    search: ModuleSearch<'a>,
}

/// Which directories an import searches after the one that holds its importer.
#[derive(Clone, Copy)]
enum ModuleSearch<'a> {
    /// `XSH_MODULE_PATH`, then the roots a caller gives.
    Environment,
    /// Only the roots a caller gives.
    #[cfg(test)]
    Roots,
    /// One root held for the complete graph load.
    RootBound(&'a module_graph::GraphSourceRoot),
}

impl ModuleSearch<'_> {
    fn read_source(self, path: &Path) -> std::io::Result<Vec<u8>> {
        match self {
            Self::RootBound(root) => root.read(path),
            Self::Environment => fs::read(path),
            #[cfg(test)]
            Self::Roots => fs::read(path),
        }
    }
}

impl<'a, 'b> ModuleLoader<'a, 'b> {
    pub fn new(sources: &'a mut SourceMap, arena: &'a mut ArenaProgramBuilder<'b>) -> Self {
        Self::new_with_resolution_scope(sources, arena, false)
    }

    fn new_shared_workspace(
        sources: &'a mut SourceMap,
        arena: &'a mut ArenaProgramBuilder<'b>,
    ) -> Self {
        Self::new_with_resolution_scope(sources, arena, true)
    }

    fn new_with_resolution_scope(
        sources: &'a mut SourceMap,
        arena: &'a mut ArenaProgramBuilder<'b>,
        resolution_scoped: bool,
    ) -> Self {
        Self {
            sources,
            arena,
            modules: FxHashMap::default(),
            stack: Vec::new(),
            source_overrides: FxHashMap::default(),
            resolution_scoped,
            primary_contexts: FxHashMap::default(),
            contextual_modules: FxHashMap::default(),
            context_ids: FxHashMap::default(),
            next_context_id: 1,
            workspace_modules: None,
            workspace_stale: false,
            entry_probes: None,
            resolution_reads: None,
            validated: FxHashSet::default(),
            search: ModuleSearch::Environment,
        }
    }

    /// Reparse edited bytes in a fresh loader during a syntax-fix round.
    pub fn set_source_override(&mut self, key: String, bytes: Vec<u8>) {
        self.source_overrides.insert(key, bytes);
    }

    pub fn load(&mut self, path: PathBuf, bytes: Vec<u8>, module_roots: Vec<PathBuf>) -> String {
        let mut never_cancel = || false;
        let physical_key = module_key(&path);
        self.load_with_cancellation(path, physical_key, bytes, module_roots, &mut never_cancel)
            .expect("unconditional module loading cannot be cancelled")
    }

    fn load_with_cancellation(
        &mut self,
        path: PathBuf,
        physical_key: String,
        bytes: Vec<u8>,
        module_roots: Vec<PathBuf>,
        cancellation_requested: &mut impl FnMut() -> bool,
    ) -> Result<String, LoadCancelled> {
        check_load_cancellation(cancellation_requested)?;
        let key = self.identity_key(&physical_key, &module_roots);
        if self.modules.contains_key(&key) {
            return Ok(key);
        }
        let workspace_key = (key.clone(), workspace_source_name(&path));
        let cached = self.workspace_modules.as_mut().and_then(|modules| modules.remove(&workspace_key));
        if let Some(module) = cached {
            self.modules.insert(key.clone(), module);
            if self.validated.insert(key.clone()) {
                let module = self.modules.get(&key).expect("known module exists");
                if module.original_bytes != bytes { self.workspace_stale = true; return Ok(key); }
                let statements = module.statements;
                let previous = module.imports.iter().map(|import| import.resolution.clone()).collect::<Vec<_>>();
                self.stack.push(key.clone());
                let imports = self.load_imports_with_cancellation(&path, statements, &module_roots, cancellation_requested);
                self.stack.pop();
                let imports = imports?;
                if previous != imports.iter().map(|import| import.resolution.clone()).collect::<Vec<_>>() { self.workspace_stale = true; }
                self.modules.get_mut(&key).expect("known module exists").imports = imports;
            }
            return Ok(key);
        }
        self.validated.insert(key.clone());
        let bytes = self
            .source_overrides
            .get(&physical_key)
            .cloned()
            .unwrap_or(bytes);
        let original_bytes = bytes.clone();
        let (source_id, mut diagnostics) =
            add_source_bytes(self.sources, &path.to_string_lossy(), bytes);
        if crate::stdlib::library_by_key(&physical_key).is_none()
            && let Ok(origin) = path.canonicalize()
            && origin.is_file()
        {
            self.sources.record_origin(source_id, origin);
        }
        let text = self
            .sources
            .get(source_id)
            .expect("source was just inserted")
            .text()
            .to_string();
        let statements = if diagnostics.is_empty() {
            let fragment = Parser::parse_source_into_arena_builder(source_id, &text, self.arena);
            diagnostics.extend(fragment.diagnostics);
            fragment.statements
        } else {
            ArenaRange::default()
        };
        check_load_cancellation(cancellation_requested)?;
        self.modules.insert(
            key.clone(),
            LoadedModule {
                original_bytes,
                key: key.clone(),
                path: path.clone(),
                source_id,
                text,
                statements,
                imports: Vec::new(),
                diagnostics,
                module_roots: module_roots.clone(),
            },
        );
        self.stack.push(key.clone());
        let imports = self.load_imports_with_cancellation(
            &path,
            statements,
            &module_roots,
            cancellation_requested,
        );
        self.stack.pop();
        self.modules.get_mut(&key).expect("module was inserted").imports = imports?;
        let name = self.arena.name(&physical_key);
        self.arena.push_arena_module(key.clone(), name, source_id, statements);
        Ok(key)
    }

    fn identity_key(&mut self, physical_key: &str, module_roots: &[PathBuf]) -> String {
        if !self.resolution_scoped {
            return physical_key.to_string();
        }

        let identity = (physical_key.to_string(), module_roots.to_vec());
        if let Some(key) = self.contextual_modules.get(&identity) {
            return key.clone();
        }

        let key = if let Some(primary_context) = self.primary_contexts.get(physical_key) {
            debug_assert_ne!(primary_context, module_roots);
            let context_id = if let Some(context_id) = self.context_ids.get(module_roots) {
                *context_id
            } else {
                let context_id = self.next_context_id;
                self.next_context_id += 1;
                self.context_ids
                    .insert(module_roots.to_vec(), context_id);
                context_id
            };
            format!("{physical_key}\0{context_id}")
        } else {
            self.primary_contexts
                .insert(physical_key.to_string(), module_roots.to_vec());
            physical_key.to_string()
        };
        self.contextual_modules.insert(identity, key.clone());
        key
    }

    fn load_imports(
        &mut self,
        importer: &Path,
        statements: ArenaRange,
        module_roots: &[PathBuf],
    ) -> Vec<LoadedImport> {
        let mut never_cancel = || false;
        self.load_imports_with_cancellation(importer, statements, module_roots, &mut never_cancel)
            .expect("unconditional module loading cannot be cancelled")
    }

    fn load_imports_with_cancellation(
        &mut self,
        importer: &Path,
        statements: ArenaRange,
        module_roots: &[PathBuf],
        cancellation_requested: &mut impl FnMut() -> bool,
    ) -> Result<Vec<LoadedImport>, LoadCancelled> {
        let mut imports = Vec::new();
        for stmt in self.arena.statement_ids(statements) {
            check_load_cancellation(cancellation_requested)?;
            let Some((use_id, path, span)) = self.arena.use_stmt_for_statement(stmt) else {
                continue;
            };
            let mut import = LoadedImport {
                resolution: ImportResolution::Standard,
                use_id,
                path,
                span,
                target: None,
                diagnostic: None,
                source: None,
            };
            let resolution = match self.resolution_reads {
                Some(reads) => resolve_user_module_observed(importer, &import.path, module_roots, reads, self.entry_probes.as_deref_mut()),
                None => resolve_user_module_recording(importer, &import.path, module_roots, self.search, self.entry_probes.as_deref_mut()),
            };
            match resolution {
                Ok(ObservedImportResolution { resolution: UserModuleResolution::Standard, .. }) => {}
                Ok(ObservedImportResolution { resolution: UserModuleResolution::Library(library), .. }) => {
                    let path = PathBuf::from(library.key);
                    let target = self.identity_key(library.key, module_roots);
                    import.resolution = ImportResolution::Found(target.clone(), workspace_source_name(&path));
                    self.load_with_cancellation(
                        path,
                        library.key.to_string(),
                        library.source.as_bytes().to_vec(),
                        module_roots.to_vec(),
                        cancellation_requested,
                    )?;
                    self.arena.set_use_resolved(use_id, Arc::from(target.as_str()));
                    import.target = Some(target);
                }
                Ok(ObservedImportResolution { resolution: UserModuleResolution::Missing(paths), .. }) => {
                    import.resolution = ImportResolution::Missing(Arc::clone(&paths));
                    self.arena.set_use_searched_candidates(use_id, paths);
                }
                Ok(ObservedImportResolution { resolution: UserModuleResolution::Found { path, bytes }, identity }) => {
                    if self.resolution_reads.is_some() && let Some(identity) = identity {
                        import.source = Some(ResolvedSource {
                            candidate: path.clone(),
                            identity,
                            bytes: identity.regular().then(|| bytes.clone()),
                        });
                    }
                    let physical_key = if let Some(probes) = &mut self.entry_probes {
                        probes.record_winner(&path, &bytes, identity)
                    } else {
                        module_key(&path)
                    };
                    let target = self.identity_key(&physical_key, module_roots);
                    import.resolution = ImportResolution::Found(target.clone(), workspace_source_name(&path));
                    if let Some(start) = self.stack.iter().position(|key| *key == target) {
                        let cycle = self.stack[start..].iter().chain([&target])
                            .map(|key| format!("`{}`", self.modules[key].path.display()))
                            .collect::<Vec<_>>()
                            .join(" imports ");
                        import.diagnostic = Some(
                            Diagnostic::error("cyclic module import")
                                .with_code(DiagnosticCode::ParseModuleCycle)
                                .with_label(Label::primary(span, "module import cycle starts here"))
                                .with_note(cycle),
                        );
                    } else {
                        self.load_with_cancellation(
                            path,
                            physical_key,
                            bytes,
                            module_roots.to_vec(),
                            cancellation_requested,
                        )?;
                    }
                    self.arena.set_use_resolved(use_id, Arc::from(target.as_str()));
                    import.target = Some(target);
                }
                Err(message) => {
                    import.resolution = ImportResolution::ReadError(message.clone());
                    import.diagnostic = Some(
                        Diagnostic::error("failed to read module")
                            .with_code(DiagnosticCode::ParseModuleRead)
                            .with_label(Label::primary(span, message)),
                    );
                }
            }
            imports.push(import);
        }
        Ok(imports)
    }

    fn finish_workspace(self) -> FxHashMap<(String, String), LoadedModule> {
        let mut workspace = self.workspace_modules.expect("workspace loader");
        for (key, module) in self.modules {
            workspace.insert((key, workspace_source_name(&module.path)), module);
        }
        workspace
    }

    pub fn finish(self) -> FxHashMap<String, LoadedModule> {
        self.modules
    }
}

/// Runtime loading stops reporting below a source that failed to parse.
/// Recovery files remain available to tooling without changing that boundary.
fn runtime_import_diagnostics(
    imports: &[LoadedImport],
    modules: &FxHashMap<String, LoadedModule>,
    loaded: &mut FxHashSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for import in imports {
        if let Some(diagnostic) = &import.diagnostic {
            diagnostics.push(diagnostic.clone());
            continue;
        }
        let Some(target) = &import.target else {
            continue;
        };
        let module = modules.get(target).expect("resolved import was loaded");
        if !module.diagnostics.is_empty() {
            if !module
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::SourceInvalidUtf8))
            {
                diagnostics.push(
                    Diagnostic::error("failed to load module")
                        .with_code(DiagnosticCode::ParseModuleLoad)
                        .with_label(Label::primary(
                            import.span,
                            format!("`{}` has parse errors", module.path.display()),
                        )),
                );
            }
            diagnostics.extend(module.diagnostics.iter().cloned());
        } else if loaded.insert(module.key.clone()) {
            runtime_import_diagnostics(&module.imports, modules, loaded, diagnostics);
        }
    }
}

struct EmbeddedModuleLoader<'a, 'b> {
    sources: &'a mut SourceMap,
    arena: &'a mut ArenaProgramBuilder<'b>,
    diagnostics: Vec<Diagnostic>,
    loaded_stdlib: FxHashSet<&'static str>,
}

impl<'a, 'b> EmbeddedModuleLoader<'a, 'b> {
    fn new(sources: &'a mut SourceMap, arena: &'a mut ArenaProgramBuilder<'b>) -> Self {
        Self {
            sources,
            arena,
            diagnostics: Vec::new(),
            loaded_stdlib: FxHashSet::default(),
        }
    }

    /// Parse and attach every embedded implementation module the program can
    /// reach.
    ///
    /// Runs once per preparation, after the entry and its static user-module
    /// graph are parsed, so the decision sees every reference the program
    /// contains. Embedded sources never import user or project source, so
    /// attaching them here cannot pull in a file.
    fn load_stdlib_modules(&mut self, entry_source_id: SourceId) {
        let span = Span::new(entry_source_id, 0, 0);
        for identity in crate::stdlib::required_modules(self.arena.ast_arena()) {
            self.load_stdlib_module(identity, span);
        }
    }

    fn load_stdlib_module(&mut self, identity: &'static str, span: Span) {
        if !self.loaded_stdlib.insert(identity) {
            return;
        }
        #[cfg(feature = "native-tests")]
        crate::stdlib::counters::record_parsed_module();
        let Some(module) = crate::stdlib::find(identity) else {
            self.diagnostics.push(
                Diagnostic::error("embedded standard-library module is missing")
                    .with_code(DiagnosticCode::ParseStdlibCatalog)
                    .with_label(Label::primary(
                        span,
                        format!("the implementation catalog has no `{identity}` module"),
                    )),
            );
            return;
        };
        let source_name = module.label.to_string();
        let source_id = match self
            .sources
            .add_file_from_utf8(source_name.clone(), module.source.as_bytes().to_vec())
        {
            Ok(source_id) => source_id,
            Err(error) => {
                self.diagnostics.push(
                    Diagnostic::error("embedded standard-library source is not valid UTF-8")
                        .with_code(DiagnosticCode::SourceInvalidUtf8)
                        .with_label(Label::primary(
                            Span::new(span.source_id, error.offset, error.offset),
                            module.label,
                        )),
                );
                return;
            }
        };
        let namespace = self.arena.name(&crate::stdlib::namespace_text(identity));
        let text = self
            .sources
            .get(source_id)
            .expect("embedded source was just inserted")
            .text();
        let parsed = self.arena.with_internal_source(|arena| {
            Parser::parse_source_into_arena_builder(source_id, text, arena)
        });
        if !parsed.diagnostics.is_empty() {
            self.diagnostics.extend(parsed.diagnostics);
            return;
        }
        self.arena.push_internal_arena_module(
            module.label.to_string(),
            namespace,
            parsed.source_id(),
            parsed.statements,
        );
    }

}

/// Prepare one embedded implementation module for catalog validation.
///
/// The module is parsed exactly as preparation parses it — as an internal
/// implementation module attached to an otherwise empty program, never as a
/// user entry — so the catalog gate validates the bytes the runtime will see.
/// A module that references another embedded module's entry pulls that one in
/// through the same selection the ordinary preparation uses.
pub fn prepare_stdlib_catalog_module(identity: &str) -> Option<(SourceMap, ArenaParseOutput)> {
    let module = crate::stdlib::find(identity)?;
    let mut sources = SourceMap::new();
    let entry_source_id = sources.add_file("<catalog-validation>", String::new());
    let mut builder = ArenaProgramBuilder::with_token_capacity(0);
    let mut diagnostics = Vec::new();
    {
        let mut loader = EmbeddedModuleLoader::new(&mut sources, &mut builder);
        loader.load_stdlib_module(module.identity, Span::new(entry_source_id, 0, 0));
        loader.load_stdlib_modules(entry_source_id);
        diagnostics.extend(loader.diagnostics);
    }
    let arena = builder.finish();
    Some((
        sources,
        ArenaParseOutput {
            arena,
            cst: LazyCst::empty(entry_source_id),
            diagnostics,
        },
    ))
}

pub(crate) fn entry_import_path(path: &Path) -> PathBuf {
    if path.symlink_metadata().is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    }
}

pub(crate) fn workspace_source_name(path: &Path) -> String {
    let name = path.to_string_lossy();
    if !name.contains(std::path::MAIN_SEPARATOR) {
        return name.into_owned();
    }
    std::path::absolute(&*name).ok().and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_else(|| name.into_owned())
}

pub fn module_key(path: &Path) -> String {
    path_key(&path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

/// The text that identifies a path: the path itself, or for a path that is not
/// UTF-8 its lossy spelling, a NUL, which no path holds, and its exact bytes.
pub(crate) fn path_key(path: &Path) -> String {
    use std::{fmt::Write as _, os::unix::ffi::OsStrExt as _};
    match path.to_str() {
        Some(text) => text.to_owned(),
        None => path.as_os_str().as_bytes().iter().fold(format!("{}\0x", path.to_string_lossy()), |mut key, byte| {
            let _ = write!(key, "{byte:02x}");
            key
        }),
    }
}

/// The filesystem outcome of resolving one import. Absence remains checker
/// input; a candidate that cannot be read is a loading error.
pub enum UserModuleResolution {
    Standard,
    /// A library whose source this executable carries, whatever files exist.
    Library(&'static crate::stdlib::StdlibLibrary),
    Found { path: PathBuf, bytes: Vec<u8> },
    Missing(Arc<[PathBuf]>),
}

/// Resolve a user import using the language's search order. A standard module
/// has no source file, and missing candidates retain their actual search paths.
pub fn resolve_user_module(
    importer: &Path,
    path: &[Name],
    extra_roots: &[PathBuf],
) -> Result<UserModuleResolution, String> {
    resolve_user_module_recording(importer, path, extra_roots, ModuleSearch::Environment, None).map(|observed| observed.resolution)
}

#[derive(Default)]
pub(crate) struct EntryProbes {
    pub missing: BTreeSet<PathBuf>,
    // Absent on ordinary legacy cache recording. Only explicit same-load
    // research callers request the ordered observations.
    #[cfg(any(test, feature = "native-lex"))]
    observed_absences: Option<Vec<ImportAbsenceObservation>>,
    pub found: Vec<ImportObservation>,
    pub library_copies: BTreeMap<PathBuf, &'static str>,
    pub uncacheable: bool,
}

/// The error kind returned by an existing import lookup, not a metadata
/// result or a claim that the path will remain absent.
#[cfg(any(test, feature = "native-lex"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportAbsenceKind {
    NotFound,
    NotADirectory,
}

/// How the existing resolver obtained the returned error. Workspace reads
/// may be memoized; their result must not be interpreted as a fresh open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportAbsenceRoute {
    UserLookup,
    EmbeddedLibraryLookup,
    WorkspaceRead,
}

/// Non-authorizing raw observation in resolver visit order. Retain lexical
/// spelling, including aliases, repeated rows and relative paths.
#[cfg(any(test, feature = "native-lex"))]
#[derive(Debug)]
pub struct ImportAbsenceObservation {
    pub path: PathBuf,
    pub kind: ImportAbsenceKind,
    pub route: ImportAbsenceRoute,
}

#[cfg(any(test, feature = "native-lex"))]
impl ImportAbsenceObservation {
    /// Only an already absolute candidate is available as an absolute
    /// observation. Do not resolve, normalize or infer relative candidates.
    pub fn absolute_candidate(&self) -> Option<&Path> {
        self.path.is_absolute().then_some(self.path.as_path())
    }
}

pub(crate) struct ImportObservation {
    pub path: PathBuf,
    pub canonical: PathBuf,
    identity: Option<SourceIdentity>,
    digest: blake3::Hash,
}

impl ImportObservation {
    /// Whether both imports read the same version of one file, however each spelled its path.
    pub(crate) fn same_source(&self, other: &Self) -> bool {
        (&self.canonical, self.identity, self.digest) == (&other.canonical, other.identity, other.digest)
    }
}

impl EntryProbes {
    #[cfg(any(test, feature = "native-lex"))]
    pub(crate) fn observing_absences() -> Self {
        Self { observed_absences: Some(Vec::new()), ..Self::default() }
    }

    #[cfg(any(test, feature = "native-lex"))]
    pub(crate) fn take_absence_observations(&mut self) -> Option<Vec<ImportAbsenceObservation>> {
        self.observed_absences.take()
    }

    fn record_absence(&mut self, path: PathBuf, kind: std::io::ErrorKind, route: ImportAbsenceRoute) {
        #[cfg(not(any(test, feature = "native-lex")))]
        let _ = (kind, route);
        #[cfg(any(test, feature = "native-lex"))]
        if let Some(observed) = &mut self.observed_absences {
            let kind = match kind {
                std::io::ErrorKind::NotFound => ImportAbsenceKind::NotFound,
                std::io::ErrorKind::NotADirectory => ImportAbsenceKind::NotADirectory,
                _ => unreachable!("only the resolver's existing absence arms record absence"),
            };
            observed.push(ImportAbsenceObservation { path: path.clone(), kind, route });
        }
        // The legacy set, including its deduplication and equality semantics,
        // is unchanged regardless of the optional ordered research record.
        self.missing.insert(path);
    }

    pub(crate) fn consistent_winner_contents(&self) -> bool {
        let mut seen = FxHashMap::default();
        self.found.iter().all(|observation| {
            let fingerprint = (observation.identity, observation.digest);
            seen.insert(&observation.canonical, fingerprint).is_none_or(|previous| previous == fingerprint)
        })
    }

    fn record_winner(&mut self, path: &Path, bytes: &[u8], identity: Option<SourceIdentity>) -> String {
        let canonical = path.canonicalize();
        let resolved = canonical.as_ref().ok().and_then(|path| path.metadata().ok());
        self.uncacheable |= !identity.is_some_and(|id| id.regular())
            || resolved.as_ref().map(SourceIdentity::of) != identity;
        let canonical = canonical.unwrap_or_else(|_| path.to_owned());
        let key = canonical.to_string_lossy().into_owned();
        self.found.push(ImportObservation {
            path: path.to_owned(), canonical, identity, digest: blake3::hash(bytes),
        });
        key
    }
}

fn resolve_user_module_recording(
    importer: &Path,
    path: &[Name],
    extra_roots: &[PathBuf],
    search: ModuleSearch<'_>,
    mut probes: Option<&mut EntryProbes>,
) -> Result<ObservedImportResolution, String> {
    if path.len() == 1 && api_spec().is_standard_module(&path[0].as_str()) {
        return Ok(ObservedImportResolution { resolution: UserModuleResolution::Standard, identity: None });
    }
    if let Some(library) = crate::stdlib::imported_library(path) {
        return resolve_library(library, resolve_module_path_candidates(importer, path, extra_roots, search), search, probes);
    }
    let candidates = resolve_module_path_candidates(importer, path, extra_roots, search);
    for candidate in &candidates {
        let read = if let ModuleSearch::RootBound(root) = search {
            root.read(candidate).map(|bytes| (bytes, None))
        } else if probes.is_some() {
            fs::File::open(candidate).and_then(|mut file| {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                Ok((bytes, file.metadata().ok().map(|metadata| SourceIdentity::of(&metadata))))
            })
        } else {
            fs::read(candidate).map(|bytes| (bytes, None))
        };
        match read {
            Ok((bytes, identity)) => return Ok(ObservedImportResolution {
                resolution: UserModuleResolution::Found { path: candidate.clone(), bytes }, identity,
            }),
            Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                if let Some(probes) = probes.as_deref_mut() {
                    probes.record_absence(candidate.clone(), error.kind(), ImportAbsenceRoute::UserLookup);
                }
            }
            Err(error) => return Err(format!("`{}`: {error}", candidate.display())),
        }
    }
    Ok(ObservedImportResolution { resolution: UserModuleResolution::Missing(candidates.into()), identity: None })
}

/// Names the import a file lacks. The first diagnostic about each namespace
/// that nothing declares becomes `check.missing-import`, with the edit that
/// adds the `use`, when that `use` would load a module exporting the member.
pub fn offer_missing_imports(diagnostics: &mut [Diagnostic], sources: &SourceMap, module_roots: &[PathBuf]) {
    let mut offers = FxHashMap::default();
    for diagnostic in diagnostics {
        let Some(UndeclaredNamespace { file, namespace, member }) = UndeclaredNamespace::of(diagnostic, sources) else {
            continue;
        };
        if !diagnostic.fix_hints.is_empty() {
            continue;
        }
        let supplied = offers.entry((file.id(), namespace))
            .or_insert_with(|| missing_import_exports(file, namespace, module_roots));
        if !supplied.contains(member) {
            continue;
        }
        supplied.clear();
        let (offset, on_import) = first_code_line(file.text());
        diagnostic.code = Some(DiagnosticCode::CheckMissingImport);
        diagnostic.message = format!("module `{namespace}` is not imported");
        diagnostic.notes.clear();
        diagnostic.fix_hints.push(FixHint::replacement(
            Span::new(file.id(), offset, offset),
            format!("add `use {namespace}` at the top of the file"),
            format!("use {namespace}\n{}", if on_import { "" } else { "\n" }),
        ).exact());
    }
}

/// What `use namespace` would supply to `file`: nothing when the file already
/// declares that name or imports that module, or when the module does not load
/// or imports `file` itself.
fn missing_import_exports(file: &SourceFile, namespace: &str, module_roots: &[PathBuf]) -> BTreeSet<String> {
    SymbolOwner::new().with_current(|| {
        let namespace = Name::intern(namespace);
        let program = Parser::parse_source_arena_only(file.id(), file.text()).arena;
        let taken = program.statement_ids().any(|statement| match program.arena.stmt(statement).kind {
            ArenaStmtKind::Use(import) => {
                let import = program.arena.use_stmt(import);
                import.alias == Some(namespace) || program.arena.names(import.path).last() == Some(namespace)
            }
            ArenaStmtKind::Export(inner) => declares(&program, inner, namespace),
            _ => declares(&program, statement, namespace),
        });
        if taken {
            return BTreeSet::new();
        }
        let importer = file.origin().map_or_else(|| entry_import_path(Path::new(file.name())), Path::to_path_buf);
        let Ok(UserModuleResolution::Found { path, bytes }) = resolve_user_module(&importer, &[namespace], module_roots)
        else {
            return BTreeSet::new();
        };
        let mut sources = SourceMap::new();
        let mut arena = ArenaProgramBuilder::with_token_capacity(bytes.len() / 4 + 1);
        let mut loader = ModuleLoader::new(&mut sources, &mut arena);
        let key = loader.load(path, bytes, module_roots.to_vec());
        let modules = loader.finish();
        let loads = modules.values().all(|module| {
            module.diagnostics.is_empty()
                && module.imports.iter().all(|import| {
                    import.diagnostic.is_none() && !matches!(import.resolution, ImportResolution::Missing(_))
                })
        });
        if !loads || modules.contains_key(&module_key(&importer)) {
            return BTreeSet::new();
        }
        let module = arena.finish_with_statements(modules[&key].statements);
        collect_exported_top_level_binding_names(&module).iter().map(|name| name.as_str().to_string()).collect()
    })
}

/// Whether a top-level statement binds `name`, also by destructuring.
fn declares(program: &ArenaProgram, statement: StmtId, name: Name) -> bool {
    match program.arena.stmt(statement).kind {
        ArenaStmtKind::Let { target, .. } | ArenaStmtKind::Const { target, .. } | ArenaStmtKind::Var { target, .. } => {
            crate::sema::check::binding_names(program, target).contains(&name)
        }
        _ => declared_name(program, statement) == Some(name),
    }
}

/// Where a file's first statement starts, before its doc comment, and whether
/// that statement is an import.
fn first_code_line(text: &str) -> (usize, bool) {
    let mut offset = 0;
    let mut doc = None;
    for line in text.split_inclusive('\n') {
        let code = line.trim_start();
        if code.starts_with("##") && !code.starts_with("##!") {
            doc.get_or_insert(offset);
        } else if !code.is_empty() && !code.starts_with('#') {
            return (doc.unwrap_or(offset), code.starts_with("use "));
        }
        offset += line.len();
    }
    (offset, false)
}

/// The embedded source always answers the import. A different file on the search
/// path is an error, so neither one replaces the other unnoticed.
fn resolve_library(
    library: &'static crate::stdlib::StdlibLibrary,
    candidates: Vec<PathBuf>,
    search: ModuleSearch<'_>,
    mut probes: Option<&mut EntryProbes>,
) -> Result<ObservedImportResolution, String> {
    for candidate in candidates {
        match search.read_source(&candidate) {
            Ok(bytes) if bytes == library.source.as_bytes() => {
                if let Some(probes) = probes.as_deref_mut() { probes.library_copies.insert(candidate, library.key); }
            }
            Ok(_) => return Err(format!(
                "`stdlib.{0}` is `stdlib/{0}.xsh` inside this XSH executable, and `{1}` is another module of that name; rename the file",
                library.name, candidate.display(),
            )),
            Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                if let Some(probes) = probes.as_deref_mut() { probes.record_absence(candidate, error.kind(), ImportAbsenceRoute::EmbeddedLibraryLookup); }
            }
            Err(error) => return Err(format!("`{}`: {error}", candidate.display())),
        }
    }
    Ok(ObservedImportResolution { resolution: UserModuleResolution::Library(library), identity: None })
}

struct ObservedImportResolution {
    resolution: UserModuleResolution,
    identity: Option<SourceIdentity>,
}

fn resolve_user_module_observed(
    importer: &Path,
    path: &[Name],
    extra_roots: &[PathBuf],
    reads: &ModuleSourceReads,
    mut probes: Option<&mut EntryProbes>,
) -> Result<ObservedImportResolution, String> {
    if path.len() == 1 && api_spec().is_standard_module(&path[0].as_str()) {
        return Ok(ObservedImportResolution { resolution: UserModuleResolution::Standard, identity: None });
    }
    if let Some(library) = crate::stdlib::imported_library(path) {
        return resolve_library(library, resolve_module_path_candidates(importer, path, extra_roots, ModuleSearch::Environment), ModuleSearch::Environment, probes);
    }
    let candidates = resolve_module_path_candidates(importer, path, extra_roots, ModuleSearch::Environment);
    for candidate in &candidates {
        match reads.read(candidate) {
            Ok(read) => {
                return Ok(ObservedImportResolution {
                    identity: Some(read.identity),
                    resolution: UserModuleResolution::Found { path: candidate.clone(), bytes: read.bytes },
                });
            }
            Err(failure) if matches!(failure.kind, std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                if let Some(probes) = probes.as_deref_mut() { probes.record_absence(candidate.clone(), failure.kind, ImportAbsenceRoute::WorkspaceRead); }
            }
            Err(failure) => return Err(failure.message),
        }
    }
    Ok(ObservedImportResolution { resolution: UserModuleResolution::Missing(candidates.into()), identity: None })
}

/// Search beside the importing file, then the environment and project roots.
/// The importing path itself is not a candidate. Leave symlink aliases to the
/// normal source identity and cycle checks. Fresh and warm loads use this list.
fn resolve_module_path_candidates(
    importer: &Path,
    path: &[Name],
    project_roots: &[PathBuf],
    search: ModuleSearch<'_>,
) -> Vec<PathBuf> {
    let mut candidates = vec![module_path_from_base(
        importer.parent().unwrap_or_else(|| Path::new(".")),
        path,
    )];
    if let ModuleSearch::Environment = search
        && let Some(paths) = std::env::var_os("XSH_MODULE_PATH")
    {
        for base in std::env::split_paths(&paths) {
            candidates.push(module_path_from_base(&base, path));
        }
    }
    for base in project_roots {
        candidates.push(module_path_from_base(base, path));
    }
    let mut seen = FxHashSet::default();
    let mut output = Vec::new();
    for path in candidates {
        if path == importer
            || (path.file_name() == importer.file_name()
                && std::path::absolute(importer).is_ok_and(|importer| {
                    std::path::absolute(&path).is_ok_and(|candidate| candidate == importer)
                }))
        {
            continue;
        }
        let key = path.to_string_lossy().into_owned();
        if seen.insert(key) {
            output.push(path);
        }
    }
    output
}

fn module_path_from_base(base: &Path, path: &[Name]) -> PathBuf {
    let mut base = base.to_path_buf();
    for segment in path {
        base.push(segment.as_str());
    }
    base.set_extension("xsh");
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_open_visits_the_stored_bytes_and_rejects_changed_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shared.xsh");
        fs::write(&path, b"first").unwrap();
        let reads = ModuleSourceReads::default();
        let visit = |bytes: &[u8]| {
            assert_eq!(bytes, b"first");
            bytes.as_ptr()
        };
        let opened = fs::File::open(&path).unwrap();
        let metadata = opened.metadata().unwrap();
        let first = reads.with_opened_regular_bytes(&path, opened, &metadata, visit).unwrap();
        let stored = reads.reads.borrow().get(&path).unwrap().as_ref().ok().unwrap().bytes.as_ptr();
        assert_eq!(first, stored, "the visitor did not see the stored source buffer");
        let opened = fs::File::open(&path).unwrap();
        let metadata = opened.metadata().unwrap();
        let again = reads.with_opened_regular_bytes(&path, opened, &metadata, visit).unwrap();
        assert_eq!(again, stored, "the second visit copied the source bytes");

        let replacement = dir.path().join("replacement.xsh");
        fs::write(&replacement, b"other").unwrap();
        fs::rename(&replacement, &path).unwrap();
        let opened = fs::File::open(&path).unwrap();
        let replacement_metadata = opened.metadata().unwrap();
        assert!(SourceIdentity::of(&metadata) != SourceIdentity::of(&replacement_metadata));
        assert!(reads.with_opened_regular_bytes::<()>(&path, opened, &replacement_metadata, |_| panic!("visited changed source")).is_none());
    }

    #[test]
    fn same_name_project_import_stays_valid_in_the_workspace_snapshot() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let dir = tempfile::tempdir().unwrap();
            let local = dir.path().join("local");
            let project = dir.path().join("project");
            fs::create_dir(&local).unwrap();
            fs::create_dir(&project).unwrap();
            let importer = local.join("xsh_194_same_name.xsh");
            let candidate = project.join("xsh_194_same_name.xsh");
            let path = vec![Name::intern("xsh_194_same_name")];
            let roots = [local, project];
            fs::write(&importer, "use xsh_194_same_name\n").unwrap();
            fs::write(&candidate, "export const value = 1\n").unwrap();

            let reads = ModuleSourceReads::default();
            let observed = resolve_user_module_observed(&importer, &path, &roots, &reads, None).unwrap();
            let UserModuleResolution::Found { path: winner, bytes } = observed.resolution else {
                panic!("a distinct candidate should win");
            };
            assert_eq!(winner, candidate);
            let snapshot = ImportResolutionSnapshot {
                key: module_key(&winner),
                importer,
                path,
                candidate: winner,
                identity: observed.identity.unwrap(),
                bytes: Some(bytes),
            };
            assert!(snapshot.unchanged(&roots, &ModuleSourceReads::default()));
            fs::write(&candidate, "export const value = 2\n").unwrap();
            assert!(!snapshot.unchanged(&roots, &ModuleSourceReads::default()));
        });
    }

    #[test]
    fn import_absence_observation_preserves_lookup_order_and_legacy_set() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let importer = root.join("entry.xsh");
        let missing = root.join("probe_helper.xsh");
        let blocked = root.join("not_a_directory");
        fs::write(&blocked, "regular file").unwrap();
        let not_directory = blocked.join("probe_helper.xsh");
        let later = root.join("lib");
        fs::create_dir(&later).unwrap();
        let winner = later.join("probe_helper.xsh");
        fs::write(&winner, "export const value = 1\n").unwrap();
        let roots = [blocked.clone(), later];
        SymbolOwner::new().with_current(|| {
            let path = [Name::intern("probe_helper")];
            let mut observed = EntryProbes::observing_absences();
            let mut legacy = EntryProbes::default();
            for _ in 0..2 {
                for probe in [Some(&mut observed), Some(&mut legacy), None] {
                    let resolution = resolve_user_module_recording(&importer, &path, &roots, ModuleSearch::Roots, probe).unwrap();
                    let UserModuleResolution::Found { path, bytes } = resolution.resolution else { panic!("expected later winner") };
                    assert_eq!(path.as_os_str(), winner.as_os_str());
                    assert_eq!(bytes, b"export const value = 1\n");
                }
            }
            assert_eq!(observed.missing, legacy.missing);
            assert_eq!(legacy.missing, BTreeSet::from([missing.clone(), not_directory.clone()]));
            assert!(legacy.take_absence_observations().is_none());
            let events = observed.take_absence_observations().unwrap();
            assert_eq!(events.len(), 4);
            for pair in events.chunks_exact(2) {
                for (event, path, kind) in [
                    (&pair[0], &missing, ImportAbsenceKind::NotFound),
                    (&pair[1], &not_directory, ImportAbsenceKind::NotADirectory),
                ] {
                    assert_eq!(event.path.as_os_str(), path.as_os_str());
                    assert_eq!(event.absolute_candidate().unwrap().as_os_str(), path.as_os_str());
                    assert_eq!(event.kind, kind);
                    assert_eq!(event.route, ImportAbsenceRoute::UserLookup);
                }
            }
            // The embedded-library resolver visits all candidates, including
            // absent ones, without replacing the embedded source.
            let library = crate::stdlib::library_by_key("<xsh-library:fuzzy>").unwrap();
            let mut observed = EntryProbes::observing_absences();
            let resolution = resolve_library(library, vec![missing.clone(), not_directory.clone()], ModuleSearch::Roots, Some(&mut observed)).unwrap();
            assert!(matches!(resolution.resolution, UserModuleResolution::Library(found) if found.key == library.key));
            let events = observed.take_absence_observations().unwrap();
            assert_eq!(events.len(), 2);
            assert_eq!(events[0].path.as_os_str(), missing.as_os_str());
            assert_eq!(events[0].kind, ImportAbsenceKind::NotFound);
            assert_eq!(events[1].path.as_os_str(), not_directory.as_os_str());
            assert_eq!(events[1].kind, ImportAbsenceKind::NotADirectory);
            assert!(events.iter().all(|event| event.route == ImportAbsenceRoute::EmbeddedLibraryLookup));

            // A missing candidate through a directory alias keeps the exact
            // spelling used by the lookup, not a guessed canonical path.
            let physical = root.join("physical");
            let alias = root.join("alias");
            fs::create_dir(&physical).unwrap();
            std::os::unix::fs::symlink(&physical, &alias).unwrap();
            let mut observed = EntryProbes::observing_absences();
            resolve_user_module_recording(&alias.join("entry.xsh"), &path, &roots, ModuleSearch::Roots, Some(&mut observed)).unwrap();
            let events = observed.take_absence_observations().unwrap();
            assert_eq!(events[0].path.as_os_str(), alias.join("probe_helper.xsh").as_os_str());
            assert_ne!(events[0].path.as_os_str(), physical.join("probe_helper.xsh").as_os_str());
            assert_eq!(events[0].absolute_candidate().unwrap().as_os_str(), events[0].path.as_os_str());
            assert_eq!(events[0].kind, ImportAbsenceKind::NotFound);

            // Workspace reads can reuse an earlier failure. The observed
            // result is labeled as such, never inferred to be a fresh absence.
            let reads = ModuleSourceReads::default();
            assert_eq!(reads.read(&missing).err().unwrap().kind, std::io::ErrorKind::NotFound);
            fs::write(&missing, "export const value = 2\n").unwrap();
            let mut observed = EntryProbes::observing_absences();
            resolve_user_module_observed(&importer, &path, &roots, &reads, Some(&mut observed)).unwrap();
            let events = observed.take_absence_observations().unwrap();
            assert_eq!(events[0].path.as_os_str(), missing.as_os_str());
            assert_eq!(events[0].kind, ImportAbsenceKind::NotFound);
            assert_eq!(events[0].route, ImportAbsenceRoute::WorkspaceRead);
        });
    }

    #[test]
    fn manifest_refuses_divergent_import_observations() {
        let dir = tempfile::tempdir().unwrap();
        let entry = dir.path().join("main.xsh");
        let a = dir.path().join("a.xsh");
        let b = dir.path().join("b.xsh");
        let moving = dir.path().join("moving.xsh");
        fs::write(&a, "export pure value() -> Int { 1 }\n").unwrap();
        fs::write(&b, "export pure value() -> Int { 2 }\n").unwrap();
        std::os::unix::fs::symlink(&a, dir.path().join("left.xsh")).unwrap();
        std::os::unix::fs::symlink(&a, &moving).unwrap();
        let text = "use left\nuse moving as early\nuse moving as late\nprint (left.value()) (early.value()) (late.value())\n";
        let mut sources = SourceMap::new();
        let id = sources.add_file(entry.to_str().unwrap(), text);
        let mut builder = ArenaProgramBuilder::with_token_capacity(64);
        let root = Parser::parse_source_into_arena_builder(id, text, &mut builder);
        assert!(root.diagnostics.is_empty());
        let mut probes = EntryProbes::default();
        let mut loader = ModuleLoader::new(&mut sources, &mut builder);
        loader.entry_probes = Some(&mut probes);
        let start = root.statements.start;
        let early = loader.load_imports(&entry, ArenaRange { start, len: 2 }, &[]);
        fs::remove_file(&moving).unwrap();
        std::os::unix::fs::symlink(&b, &moving).unwrap();
        let late = loader.load_imports(&entry, ArenaRange { start: start + 2, len: 1 }, &[]);
        assert_eq!(early[0].target, early[1].target);
        assert_ne!(early[1].target, late[0].target);
        drop(loader);
        let program = builder.finish_with_statements(root.statements);
        assert!(crate::prepared_cache::entry_manifest(&sources, &program, &probes, EntryScope::Complete).is_none(),
            "one lexical path had two winners while preparing this entry");
    }

    #[test]
    fn import_observations_agree_on_the_file_and_its_version_not_on_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let module = dir.path().join("module.xsh");
        let link = dir.path().join("link.xsh");
        let copy = dir.path().join("copy.xsh");
        fs::write(&module, "export const value = 1\n").unwrap();
        fs::write(&copy, "export const value = 1\n").unwrap();
        std::os::unix::fs::symlink(&module, &link).unwrap();
        let mut probes = EntryProbes::default();
        let mut observe = |path: &Path, bytes: &[u8]| {
            let identity = path.metadata().ok().map(|metadata| SourceIdentity::of(&metadata));
            probes.record_winner(path, bytes, identity);
        };
        observe(&module, b"export const value = 1\n");
        observe(&link, b"export const value = 1\n");
        observe(&copy, b"export const value = 1\n");
        observe(&module, b"export const value = 2\n");
        let same = probes.found.iter().map(|observation| probes.found[0].same_source(observation)).collect::<Vec<_>>();
        assert_eq!(same, [true, true, false, false], "itself, a link to it, an equal copy, and other bytes read from it");
    }

    #[test]
    fn dynamic_workspace_retains_ids_and_rejects_changed_imports() {
        let root = tempfile::TempDir::new().expect("create module fixture");
        let shared = root.path().join("shared.xsh");
        fs::write(&shared, "export const value = 1\n").unwrap();
        let first = root.path().join("first.xsh");
        let second = root.path().join("second.xsh");
        let mut workspace = DynamicLoadWorkspace::default();
        let a = workspace.load_entry(first.to_str().unwrap(), &first, b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        let module = &a.parsed.arena.modules[0];
        let range = module.statements;
        let original = a.parsed.arena.arena.stmt_ids(range).collect::<Vec<_>>();
        let b = workspace.load_entry(second.to_str().unwrap(), &second, b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        assert_ne!(a.entry_id, b.entry_id);
        assert_eq!(range, b.parsed.arena.modules[0].statements);
        assert_eq!(original, b.parsed.arena.arena.stmt_ids(range).collect::<Vec<_>>());
        assert_eq!(a.parsed.arena.arena.stmt(original[0]), b.parsed.arena.arena.stmt(original[0]));
        let c = workspace.load_entry("third.xsh", Path::new("third.xsh"), b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        assert!(c.sources.get(b.entry_id).is_none());
        assert_eq!(b.sources.get(b.entry_id).unwrap().text(), "use shared\n");
        assert!(std::ptr::eq(
            a.sources.get(module.source_id).unwrap().text(),
            c.sources.get(module.source_id).unwrap().text(),
        ));
        fs::write(&shared, "export const value = 2\n").unwrap();
        assert!(workspace.load_entry(first.to_str().unwrap(), &first, b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).is_err());
    }

    #[test]
    fn dynamic_entry_without_imports_has_only_its_own_arena_rows() {
        let root = tempfile::TempDir::new().unwrap();
        fs::write(root.path().join("common.xsh"), "export const n = [1, 2, 3]\n").unwrap();
        let entry = root.path().join("entry.xsh");
        let mut workspace = DynamicLoadWorkspace::default();
        let first = workspace.load_entry(entry.to_str().unwrap(), &entry, b"use common\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        assert!(!first.parsed.arena.modules.is_empty());
        let standalone = workspace.load_entry(entry.to_str().unwrap(), &entry, b"# use common\nlet name = \"use common\"\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        assert!(standalone.parsed.diagnostics.is_empty());
        let arena = &standalone.parsed.arena.arena;
        assert!(!arena.expr_tags.is_empty());
        for index in 0..arena.expr_tags.len() {
            assert_eq!(arena.expr_span(crate::syntax::arena::ExprId::from_index(index)).source_id, standalone.entry_id);
        }
        let again = workspace.load_entry(entry.to_str().unwrap(), &entry, b"use common\n".to_vec(), &[], &ModuleSourceReads::default(), None).ok().unwrap();
        assert_eq!(first.parsed.arena.modules[0].source_id, again.parsed.arena.modules[0].source_id);
    }

    #[test]
    fn dynamic_workspace_rejects_changed_resolution() {
        let root = tempfile::TempDir::new().expect("create module fixture");
        let shared = root.path().join("shared.xsh");
        let entry = root.path().join("entry.xsh");
        fs::write(&shared, "use absent\n").unwrap();
        let mut workspace = DynamicLoadWorkspace::default();
        assert!(workspace.load_entry(entry.to_str().unwrap(), &entry, b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).is_ok());
        fs::write(root.path().join("absent.xsh"), "const value = 1\n").unwrap();
        assert!(workspace.load_entry(entry.to_str().unwrap(), &entry, b"use shared\n".to_vec(), &[], &ModuleSourceReads::default(), None).is_err());
    }

    #[test]
    fn batch_entry_loader_shares_imports_and_keeps_root_ranges() {
        let root = tempfile::TempDir::new().expect("create module fixture");
        let first = root.path().join("first.xsh");
        let second = root.path().join("second.xsh");
        let shared = root.path().join("shared.xsh");
        fs::write(&shared, "export pure value() -> Int { 1 }\n")
            .expect("write shared module");

        let loaded = parse_load_entries_shared_arena_only(vec![
            ArenaEntryInput {
                path: None,
                file: first.to_string_lossy().into_owned(),
                bytes: b"use shared\nconst first = 1\n".to_vec(),
                module_roots: Vec::new(),
            },
            ArenaEntryInput {
                path: None,
                file: second.to_string_lossy().into_owned(),
                bytes: b"use shared\nconst second = 2\n".to_vec(),
                module_roots: Vec::new(),
            },
        ]);

        assert_eq!(loaded.entries.len(), 2);
        assert_ne!(loaded.entries[0].source_id, loaded.entries[1].source_id);
        assert_ne!(loaded.entries[0].statements, loaded.entries[1].statements);
        assert!(loaded.entries.iter().all(|entry| {
            entry.diagnostics.is_empty()
                && loaded.sources.get(entry.source_id).is_some_and(|source| {
                    source.text().contains("use shared")
                })
        }));
        assert_eq!(loaded.program.modules.len(), 1);
        assert_eq!(loaded.program.modules[0].key, module_key(&shared));
    }

    #[test]
    fn batch_entry_after_a_too_deeply_nested_entry_parses_in_full() {
        let root = tempfile::TempDir::new().expect("create module fixture");
        let depth = crate::syntax::arena::MAX_NESTING_DEPTH as usize;
        let nested = format!("let nested = {}1{}\n", "[".repeat(depth), "]".repeat(depth));
        let loaded = parse_load_entries_shared_arena_only(vec![
            ArenaEntryInput {
                path: None,
                file: root.path().join("deep.xsh").to_string_lossy().into_owned(),
                bytes: nested.into_bytes(),
                module_roots: Vec::new(),
            },
            ArenaEntryInput {
                path: None,
                file: root.path().join("plain.xsh").to_string_lossy().into_owned(),
                bytes: b"const first = 1\nconst second = [2]\n".to_vec(),
                module_roots: Vec::new(),
            },
        ]);

        assert_eq!(
            loaded.entries[0].diagnostics.iter().map(|diagnostic| diagnostic.code).collect::<Vec<_>>(),
            vec![Some(DiagnosticCode::ParseNestingDepth)],
        );
        assert!(loaded.entries[1].diagnostics.is_empty(), "{:?}", loaded.entries[1].diagnostics);
        assert_eq!(loaded.program.arena.stmt_ids(loaded.entries[1].statements).count(), 2);
    }

    // Search provenance is exposed through the Rust frontend, so the host
    // test compares loaded imports and imports parsed without resolution.
    #[test]
    fn only_loaded_missing_imports_record_filesystem_candidates() {
        let root = tempfile::TempDir::new().expect("create module fixture");
        let entry = root.path().join("entry.xsh");
        let module_root = root.path().join("modules");
        let source = "use unavailable_module\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        let parsed_use = parsed.arena.arena.use_stmt(
            match parsed.arena.arena.stmt(parsed.arena.statement_ids().next().unwrap()).kind {
                ArenaStmtKind::Use(id) => id,
                _ => panic!("expected import"),
            },
        );
        assert!(parsed_use.searched_candidates.is_none());

        let (_, loaded) = parse_load_entry_source_arena_only(
            entry.to_str().expect("fixture path"),
            entry_source_from_text(entry.to_str().unwrap(), source.to_string()),
            vec![module_root.clone()],
        );
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        let loaded_use = loaded.arena.arena.use_stmt(
            match loaded.arena.arena.stmt(loaded.arena.statement_ids().next().unwrap()).kind {
                ArenaStmtKind::Use(id) => id,
                _ => panic!("expected import"),
            },
        );
        assert!(loaded_use.resolved.is_none());
        let searched = loaded_use.searched_candidates.as_deref().expect("actual search paths");
        assert_eq!(searched.first(), Some(&root.path().join("unavailable_module.xsh")));
        assert!(searched.contains(&module_root.join("unavailable_module.xsh")));
    }

    #[test]
    fn workspace_loader_parses_shared_import_once_for_two_roots() {
        let root = tempfile::TempDir::new().expect("create shared-module fixture");
        let shared = root.path().join("shared.xsh");
        std::fs::write(&shared, "export const value = 1\n").unwrap();
        let mut sources = SourceMap::new();
        let mut arena = ArenaProgramBuilder::with_token_capacity(128);
        let mut loader = ModuleLoader::new(&mut sources, &mut arena);
        let roots = ["left.xsh", "right.xsh"].map(|name| {
            loader.load(root.path().join(name), b"use shared\n".to_vec(), Vec::new())
        });
        let modules = loader.finish();
        assert_eq!(modules.len(), 3);
        assert_eq!(sources.files().len(), 3);
        let shared_key = module_key(&shared);
        for key in roots {
            let module = &modules[&key];
            assert!(module.diagnostics.is_empty());
            assert_eq!(module.imports[0].target.as_deref(), Some(shared_key.as_str()));
        }
        let program = arena.finish();
        let shared_module = &modules[&shared_key];
        assert_eq!(
            program.modules.iter().filter(|module| module.key == shared_key).count(),
            1,
        );
        assert_eq!(
            sources.get(shared_module.source_id).unwrap().name(),
            shared.to_string_lossy(),
        );
    }

    #[test]
    fn paths_that_differ_only_outside_utf8_name_two_modules() {
        use std::os::unix::ffi::OsStrExt;
        let mut sources = SourceMap::new();
        let mut arena = ArenaProgramBuilder::with_token_capacity(128);
        let mut loader = ModuleLoader::new(&mut sources, &mut arena);
        let paths = [b"/absent-\xfe/shared.xsh".as_slice(), b"/absent-\xff/shared.xsh"]
            .map(|path| PathBuf::from(std::ffi::OsStr::from_bytes(path)));
        assert_eq!(paths[0].to_string_lossy(), paths[1].to_string_lossy());
        let [first, second] = paths.map(|path| loader.load(path, b"export const value = 1\n".to_vec(), Vec::new()));
        assert_ne!(first, second);
        assert_eq!(loader.finish().len(), 2);
    }

    #[test]
    fn shared_workspace_reuses_same_context_and_separates_import_graphs() {
        let root = tempfile::TempDir::new().expect("create shared-module fixture");
        let first_context = root.path().join("first_context");
        let second_context = root.path().join("second_context");
        let common = root.path().join("common");
        let first_modules = root.path().join("first_modules");
        let second_modules = root.path().join("second_modules");
        for directory in [
            &first_context,
            &second_context,
            &common,
            &first_modules,
            &second_modules,
        ] {
            fs::create_dir_all(directory).expect("create module root");
        }
        let shared = common.join("shared.xsh");
        let first_nested = first_modules.join("nested.xsh");
        let second_nested = second_modules.join("nested.xsh");
        fs::write(&shared, "use nested\n").expect("write shared module");
        fs::write(&first_nested, "export const value = 1\n").expect("write first dependency");
        fs::write(&second_nested, "export const value = 2\n").expect("write second dependency");

        let inputs = [
            (first_context.join("one.xsh"), vec![common.clone(), first_modules.clone()]),
            (first_context.join("two.xsh"), vec![common.clone(), first_modules.clone()]),
            (second_context.join("one.xsh"), vec![common, second_modules]),
        ]
        .into_iter()
        .map(|(file, module_roots)| ArenaEntryInput {
            path: None,
            file: file.to_string_lossy().into_owned(),
            bytes: b"use shared\n".to_vec(),
            module_roots,
        })
        .collect();
        let loaded = parse_load_entries_shared_arena_only(inputs);
        let program = &loaded.program;
        let imported_module = |statements| {
            program
                .arena
                .stmt_ids(statements)
                .find_map(|statement| match program.arena.stmt(statement).kind {
                    ArenaStmtKind::Use(use_id) => program
                        .arena
                        .use_stmt(use_id)
                        .resolved
                        .as_deref()
                        .map(str::to_owned),
                    _ => None,
                })
                .expect("entry and module import resolve")
        };
        let first_shared = imported_module(loaded.entries[0].statements);
        assert_eq!(imported_module(loaded.entries[1].statements), first_shared);
        let second_shared = imported_module(loaded.entries[2].statements);
        assert_ne!(first_shared, second_shared);

        let shared_key = module_key(&shared);
        let shared_modules = program
            .modules
            .iter()
            .filter(|module| module.name.as_str().as_str() == shared_key)
            .collect::<Vec<_>>();
        assert_eq!(shared_modules.len(), 2);
        assert!(shared_modules
            .iter()
            .all(|module| module.name.as_str().as_str() == shared_key));
        assert!(shared_modules.iter().any(|module| module.key == shared_key));
        assert!(shared_modules.iter().any(|module| module.key.contains('\0')));
        let mut keys = BTreeSet::new();
        for module in &program.modules {
            assert!(keys.insert(module.key.as_str()), "duplicate module key: {:?}", module.key);
        }

        let first_dependency = imported_module(
            program
                .modules
                .iter()
                .find(|module| module.key == first_shared)
                .expect("first shared module is present")
                .statements,
        );
        let second_dependency = imported_module(
            program
                .modules
                .iter()
                .find(|module| module.key == second_shared)
                .expect("second shared module is present")
                .statements,
        );
        assert_eq!(first_dependency, module_key(&first_nested));
        assert_eq!(second_dependency, module_key(&second_nested));
        assert_ne!(first_dependency, second_dependency);
    }

    #[test]
    fn shared_workspace_loading_propagates_cancellation_during_recursive_imports() {
        let root = tempfile::TempDir::new().expect("create cancellation fixture");
        let entry = root.path().join("entry.xsh");
        fs::write(root.path().join("shared.xsh"), "use nested\n")
            .expect("write shared module");
        fs::write(root.path().join("nested.xsh"), "const value = 1\n")
            .expect("write nested module");
        let mut polls = 0;
        let result = parse_load_entries_shared_arena_only_with_cancellation(
            vec![ArenaEntryInput {
                path: None,
                file: entry.to_string_lossy().into_owned(),
                bytes: b"use shared\n".to_vec(),
                module_roots: Vec::new(),
            }],
            || {
                polls += 1;
                polls == 7
            },
        );

        assert!(matches!(result, Err(LoadCancelled)));
        assert_eq!(polls, 7, "cancellation is polled at the nested import");
    }

    #[test]
    fn entry_source_overlays_propagate_cancellation_during_recursive_imports() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let entry = root.path().join("entry.xsh");
        let shared = root.path().join("shared.xsh");
        fs::write(&shared, "const original = 1\n").unwrap();
        fs::write(root.path().join("nested.xsh"), "const nested = 2\n").unwrap();
        let file = entry.to_str().unwrap();
        let mut polls = 0;
        let result = parse_load_entry_source_arena_only_with_overrides(
            file, entry_source_from_text(file, "use shared\n".into()), Vec::new(), StdlibLinkage::Prepare,
            vec![(module_key(&shared), b"use nested\n".to_vec())],
            || { polls += 1; polls == 7 },
        );
        assert!(matches!(result, Err(LoadCancelled)));
        assert_eq!(polls, 7);
    }

    #[test]
    fn compact_file_unit_wraps_parsed_arena_without_checker_runtime_state() {
        let source = r#"
use fs

type Plugin = module {
  export let name: Str
  export pure label(name: Str) -> Str
  export proc execute() [io] -> Result[Unit, Error]
}

type User = {name: Str}
error AppError = Bad(message: Str)

export pure label(name: Str) -> Str {
  return name
}

proc main() [io] {
  print "ok"
}
"#;

        let (_sources, unit) = parse_load_entry_source_compact_file_unit(
            "entry.xsh",
            entry_source_from_text("entry.xsh", source.to_string()),
            Vec::new(),
        );

        assert!(
            unit.parse_diagnostics().is_empty(),
            "{:?}",
            unit.parse_diagnostics()
        );
        assert_eq!(unit.display_path(), "entry.xsh");
        assert_eq!(unit.source_id(), SourceId::new(0));
        assert_eq!(unit.cst().source_id(), SourceId::new(0));
        assert_eq!(unit.token_table().len(), unit.cst().token_table().len());
        assert!(unit.program().modules.is_empty());
        assert_eq!(unit.imports().len(), 1);
        assert_eq!(
            unit.imports()[0]
                .path
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>(),
            vec!["fs"]
        );
        assert_eq!(unit.exports().len(), 1);
        assert!(unit.root_statements().count() > 0);
        assert_eq!(unit.module_statements().count(), 0);

        let summary = unit.declaration_summary();
        assert_eq!(summary.type_defs, 2);
        assert_eq!(summary.error_defs, 1);
        assert_eq!(summary.pure_defs, 1);
        assert_eq!(summary.proc_defs, 1);
        assert_eq!(summary.stream_defs, 0);
        assert_eq!(summary.module_contract_entries, 3);
    }

    #[test]
    fn compact_file_unit_keeps_parse_diagnostics_attached() {
        let (_sources, unit) = parse_load_entry_source_compact_file_unit(
            "bad.xsh",
            entry_source_from_bytes("bad.xsh", vec![0xff]),
            Vec::new(),
        );

        assert_eq!(unit.display_path(), "bad.xsh");
        assert_eq!(unit.source_id(), SourceId::new(0));
        assert_eq!(unit.parse_diagnostics().len(), 1);
        assert_eq!(
            unit.parse_diagnostics()[0].code.map(DiagnosticCode::name),
            Some("source.invalid-utf8")
        );
        assert_eq!(unit.program().statement_ids().count(), 0);
        assert_eq!(unit.cst().source_id(), SourceId::new(0));
    }

    #[test]
    fn compact_file_unit_exposes_loaded_module_statements() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "xsh-compact-file-unit-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp module root");
        let entry_path = root.join("entry.xsh");
        let module_path = root.join("helper.xsh");
        fs::write(
            &module_path,
            "export pure value() -> Int {\n  return 1\n}\n",
        )
        .expect("write helper module");

        let (_sources, unit) = parse_load_entry_source_compact_file_unit(
            entry_path.to_str().expect("utf-8 temp path"),
            entry_source_from_text(
                entry_path.to_str().expect("utf-8 temp path"),
                "use helper\nlet value = 1\n".to_string(),
            ),
            Vec::new(),
        );
        let _ = fs::remove_dir_all(&root);

        assert!(
            unit.parse_diagnostics().is_empty(),
            "{:?}",
            unit.parse_diagnostics()
        );
        assert_eq!(unit.imports().len(), 1);
        assert!(unit.imports()[0].resolved.is_some());
        assert_eq!(unit.program().modules.len(), 1);
        assert_eq!(unit.module_statements().count(), 1);
        assert_eq!(unit.exports().len(), 1);
        assert_eq!(unit.declaration_summary().pure_defs, 1);
    }

    #[test]
    fn compact_module_graph_collects_resolved_declarations_before_evaluator_installation() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "xsh-compact-module-graph-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp module root");
        let entry_path = root.join("entry.xsh");
        let module_path = root.join("helper.xsh");
        fs::write(
            &module_path,
            "##! Helper values.\nerror HelperError = Bad(message: Str)\n## Returns one.\nexport pure value() -> Int {\n  return 1\n}\n",
        )
        .expect("write helper module");

        let (sources, unit) = parse_load_entry_source_compact_file_unit(
            entry_path.to_str().expect("utf-8 temp path"),
            entry_source_from_text(
                entry_path.to_str().expect("utf-8 temp path"),
                "##! Entry values.\nuse helper as h\n## The answer.\nexport let answer = 1\n"
                    .to_string(),
            ),
            Vec::new(),
        );
        let _ = fs::remove_dir_all(&root);
        assert!(
            unit.parse_diagnostics().is_empty(),
            "{:?}",
            unit.parse_diagnostics()
        );

        let declarations = Checker::check_compact_declarations(
            unit.program(),
            &sources,
            unit.source_id(),
        );
        assert!(
            declarations.diagnostics.is_empty(),
            "{:?}",
            declarations.diagnostics
        );
        let graph = CompactModuleGraph::from_file_unit(&unit, &declarations);
        unit.program().symbol_owner().with_current(|| {
            let resolved_helper = Name::intern(
                graph.import_edges()[0]
                    .resolved
                    .as_deref()
                    .expect("resolved helper import"),
            );
            let value = Name::intern("value");
            let helper_error = Name::intern("HelperError");
            let answer = Name::intern("answer");
            let alias = Name::intern("h");

            assert_eq!(graph.import_edges().len(), 1);
            assert_eq!(graph.import_edges()[0].alias, Some(alias));
            assert!(graph.import_edges()[0].resolved.is_some());
            assert!(graph.module_aliases().contains_key(&alias));
            assert!(
                graph
                    .qualified_pures()
                    .contains_key(&QualifiedName::new(resolved_helper, value))
            );
            assert!(
                graph
                    .qualified_error_families()
                    .contains_key(&QualifiedName::new(resolved_helper, helper_error))
            );
            assert!(graph.exported_top_level_bindings().contains(&answer));
            assert_eq!(graph.qualified_declaration_count(), 2);
            assert_eq!(graph.source_order().len(), 2);
            assert!(graph.diagnostics().is_empty());
        });
    }
}
