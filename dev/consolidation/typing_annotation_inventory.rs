use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use xsh::frontend::load::{
    ArenaEntryInput, LoadedArenaWorkspace, module_key, parse_load_entries_shared_arena_only,
};
use xsh::frontend::source::{SourceId, SourceMap, Span};
use xsh::frontend::syntax::arena::{
    ArenaBindingTargetKind, ArenaChild, ArenaFunctionDef, ArenaProgram, ArenaStmtKind,
    ArenaTypeDefBody, ArenaTypeExprTag, ArenaUserModule, FunctionDefId, StmtId, TypeExprId,
};
use xsh::frontend::syntax::lexer::Lexer;
use xsh::frontend::syntax::token::TokenTag;
use xsh::frontend::symbols::{Name, Symbol};

const XSH_SOURCE_PIN: &str = "ddc17d3d53c819c343f9ecaa738ac67d59e9033a";
const LAPUTA_SOURCE_PIN: &str = "ca658ce1da9d89c55209c25268dfdf687ff4fdc6";

const XSH_ROOTS: &[&str] = &[
    "core/wc.xsh",
    "core/cut.xsh",
    "core/tr.xsh",
    "core/date.xsh",
    "core/lib/date_parse.xsh",
    "core/system-report.xsh",
    "dev/gates.xsh",
    "dev/internal.xsh",
    "dev/docker.xsh",
    "dev/main.xsh",
];

const LAPUTA_ROOT: &str = "pm/plan_json.xsh";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum SiteKind {
    LocalType,
    ParameterType,
    ReturnType,
    EffectList,
    EffectBound,
    SchemaDeclaration,
    ModuleContract,
}

impl SiteKind {
    fn label(self) -> &'static str {
        match self {
            Self::LocalType => "local-type",
            Self::ParameterType => "parameter-type",
            Self::ReturnType => "return-type",
            Self::EffectList => "effect-list",
            Self::EffectBound => "effect-bound",
            Self::SchemaDeclaration => "schema-declaration",
            Self::ModuleContract => "module-contract",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum SiteClass {
    LocalCandidateReview,
    InternalSignatureCandidateReview,
    SemanticBoundaryReview,
    ExportedInterface,
    DomainWireSchema,
    EffectBoundPreserved,
}

impl SiteClass {
    fn label(self) -> &'static str {
        match self {
            Self::LocalCandidateReview => "local-candidate-review",
            Self::InternalSignatureCandidateReview => "internal-signature-candidate-review",
            Self::SemanticBoundaryReview => "semantic-boundary-review",
            Self::ExportedInterface => "exported-interface",
            Self::DomainWireSchema => "domain-wire-schema",
            Self::EffectBoundPreserved => "effect-bound-preserved",
        }
    }
}

#[derive(Clone, Debug)]
struct Site {
    source_id: SourceId,
    kind: SiteKind,
    class: SiteClass,
    span: Span,
    owner_span: Span,
    edit_span: Option<Span>,
    owner: String,
    reason: String,
}

#[derive(Clone, Debug)]
struct SourceUnit {
    source_id: SourceId,
    path: String,
    identity: String,
    top_level: Vec<StmtId>,
}

#[derive(Clone, Debug, Default)]
struct Counts {
    local_type_candidate: usize,
    local_type_review: usize,
    internal_parameter_candidate: usize,
    internal_parameter_review: usize,
    internal_return_candidate: usize,
    internal_return_review: usize,
    internal_effect_candidate: usize,
    internal_effect_review: usize,
    exported_interface: usize,
    schema_declaration: usize,
    effect_bound: usize,
}

#[derive(Clone, Copy)]
struct SourcePin<'a> {
    label: &'a str,
    root: &'a Path,
    revision: &'a str,
}

#[derive(Default)]
struct ModuleSchemas {
    declared: HashSet<Name>,
    exported: HashSet<Name>,
}

#[derive(Default)]
struct SchemaIndex {
    modules: BTreeMap<String, ModuleSchemas>,
    imports: BTreeMap<String, BTreeMap<Name, BTreeSet<String>>>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("typing-annotation-inventory: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let xsh_root = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(usage)?;
    let laputa_root = args
        .next()
        .map(PathBuf::from)
        .ok_or_else(usage)?;
    if args.next().is_some() {
        return Err(usage());
    }
    if env::var_os("XSH_MODULE_PATH").is_some() {
        return Err("unset XSH_MODULE_PATH so the frozen module roots determine imports".into());
    }

    let xsh_root = fs::canonicalize(&xsh_root)
        .map_err(|error| format!("resolve XSH source root '{}': {error}", xsh_root.display()))?;
    let laputa_root = fs::canonicalize(&laputa_root).map_err(|error| {
        format!("resolve Laputa source root '{}': {error}", laputa_root.display())
    })?;
    verify_source_pin(&xsh_root, "XSH", XSH_SOURCE_PIN)?;
    verify_source_pin(&laputa_root, "Laputa", LAPUTA_SOURCE_PIN)?;
    let source_pins = [
        SourcePin {
            label: "XSH",
            root: &xsh_root,
            revision: XSH_SOURCE_PIN,
        },
        SourcePin {
            label: "Laputa",
            root: &laputa_root,
            revision: LAPUTA_SOURCE_PIN,
        },
    ];
    let inputs = cohort_inputs(&xsh_root, &laputa_root, &source_pins)?;
    let workspace = parse_load_entries_shared_arena_only(inputs);
    report_load_errors(&workspace)?;

    let (units, sites) = workspace
        .program
        .symbol_owner()
        .with_current(|| inventory_workspace(&workspace))?;
    verify_loaded_sources(&units, &xsh_root, &laputa_root)?;
    write_inventory(&workspace, &units, &sites)
        .map_err(|error| format!("write inventory: {error}"))
}

fn verify_source_pin(root: &Path, label: &str, expected: &str) -> Result<(), String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .map_err(|error| format!("read {label} source pin with git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "read {label} source pin from '{}': {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let actual = String::from_utf8(output.stdout)
        .map_err(|error| format!("decode {label} source pin from git: {error}"))?;
    let actual = actual.trim();
    if actual != expected {
        return Err(format!(
            "{label} source root '{}' is at {actual}, expected frozen source pin {expected}",
            root.display()
        ));
    }
    Ok(())
}

fn verify_project_config_for_entry(
    entry: &Path,
    source_pins: &[SourcePin<'_>],
) -> Result<(), String> {
    let config_dir = xsh::frontend::load::nearest_project_config_dir(entry);
    verify_project_config_selection(entry, config_dir.as_deref(), source_pins)
}

fn verify_project_config_selection(
    entry: &Path,
    selected_config_dir: Option<&Path>,
    source_pins: &[SourcePin<'_>],
) -> Result<(), String> {
    let source_pin = source_pins
        .iter()
        .filter(|pin| entry.starts_with(pin.root))
        .max_by_key(|pin| pin.root.components().count())
        .ok_or_else(|| {
            format!(
                "entry '{}' is outside the frozen XSH and Laputa source roots",
                entry.display()
            )
        })?;
    let pinned_config_dir = pinned_project_config_dir(entry, source_pin)?;
    let config_dir = match (pinned_config_dir, selected_config_dir) {
        (None, None) => return Ok(()),
        (Some(expected), None) => {
            return Err(format!(
                "pinned {} source has a selected project config '{}' for entry '{}' but the working tree has none",
                source_pin.label,
                expected.join(xsh::frontend::load::PROJECT_CONFIG_FILE_NAME).display(),
                entry.display()
            ));
        }
        (None, Some(actual)) => {
            return Err(format!(
                "selected project config '{}' is absent from frozen {} source pin {}",
                actual.join(xsh::frontend::load::PROJECT_CONFIG_FILE_NAME).display(),
                source_pin.label,
                source_pin.revision
            ));
        }
        (Some(expected), Some(actual)) if expected != actual => {
            return Err(format!(
                "selected project config directory differs from frozen {} source pin {} for '{}': expected '{}', got '{}'",
                source_pin.label,
                source_pin.revision,
                entry.display(),
                expected.display(),
                actual.display()
            ));
        }
        (Some(expected), Some(_)) => expected,
    };
    let config_path = config_dir.join(xsh::frontend::load::PROJECT_CONFIG_FILE_NAME);
    let metadata = fs::symlink_metadata(&config_path).map_err(|error| {
        format!(
            "inspect selected project config '{}': {error}",
            config_path.display()
        )
    })?;
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "selected project config '{}' is a symlink outside the frozen source view",
            config_path.display()
        ));
    }
    let relative_path = config_path.strip_prefix(source_pin.root).map_err(|error| {
        format!(
            "resolve selected project config '{}' within frozen {} root: {error}",
            config_path.display(),
            source_pin.label
        )
    })?;
    let tracked = Command::new("git")
        .arg("-c")
        .arg(format!("safe.directory={}", source_pin.root.display()))
        .arg("-C")
        .arg(source_pin.root)
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(relative_path)
        .output()
        .map_err(|error| format!("check selected project config with git: {error}"))?;
    if !tracked.status.success() {
        return Err(format!(
            "selected project config '{}' is not tracked by frozen {} source pin {}: {}",
            config_path.display(),
            source_pin.label,
            source_pin.revision,
            String::from_utf8_lossy(&tracked.stderr).trim()
        ));
    }
    let clean = Command::new("git")
        .arg("-c")
        .arg(format!("safe.directory={}", source_pin.root.display()))
        .arg("-C")
        .arg(source_pin.root)
        .arg("diff")
        .arg("--quiet")
        .arg(source_pin.revision)
        .arg("--")
        .arg(relative_path)
        .status()
        .map_err(|error| format!("compare selected project config to pin: {error}"))?;
    if !clean.success() {
        return Err(format!(
            "selected project config '{}' differs from frozen {} source pin {}",
            config_path.display(),
            source_pin.label,
            source_pin.revision
        ));
    }
    Ok(())
}

fn pinned_project_config_dir(
    entry: &Path,
    source_pin: &SourcePin<'_>,
) -> Result<Option<PathBuf>, String> {
    let mut directory = entry.parent().ok_or_else(|| {
        format!("entry '{}' has no parent directory", entry.display())
    })?;
    loop {
        if !directory.starts_with(source_pin.root) {
            return Ok(None);
        }
        let config_path = directory.join(xsh::frontend::load::PROJECT_CONFIG_FILE_NAME);
        let relative_path = config_path.strip_prefix(source_pin.root).map_err(|error| {
            format!(
                "resolve project config '{}' within frozen {} root: {error}",
                config_path.display(),
                source_pin.label
            )
        })?;
        let pinned_path = Command::new("git")
            .arg("-c")
            .arg(format!("safe.directory={}", source_pin.root.display()))
            .arg("-C")
            .arg(source_pin.root)
            .args(["--literal-pathspecs", "ls-tree", "--name-only", "-r"])
            .arg(source_pin.revision)
            .arg("--")
            .arg(relative_path)
            .output()
            .map_err(|error| format!("find pinned project config with git: {error}"))?;
        if !pinned_path.status.success() {
            return Err(format!(
                "find project config '{}' in frozen {} source pin {}: {}",
                config_path.display(),
                source_pin.label,
                source_pin.revision,
                String::from_utf8_lossy(&pinned_path.stderr).trim()
            ));
        }
        let pinned_paths = String::from_utf8(pinned_path.stdout).map_err(|error| {
            format!("decode pinned project config path from git: {error}")
        })?;
        let relative = relative_path.to_string_lossy();
        if pinned_paths.lines().any(|path| path == relative) {
            return Ok(Some(directory.to_path_buf()));
        }
        if directory == source_pin.root {
            return Ok(None);
        }
        directory = directory.parent().ok_or_else(|| {
            format!(
                "project config search escaped frozen {} root '{}'",
                source_pin.label,
                source_pin.root.display()
            )
        })?;
    }
}

fn verify_loaded_sources(
    units: &[SourceUnit],
    xsh_root: &Path,
    laputa_root: &Path,
) -> Result<(), String> {
    for unit in units {
        let path = fs::canonicalize(&unit.path)
            .map_err(|error| format!("resolve loaded source '{}': {error}", unit.path))?;
        if !path.starts_with(xsh_root) && !path.starts_with(laputa_root) {
            return Err(format!(
                "loaded source '{}' is outside the frozen XSH and Laputa roots",
                path.display()
            ));
        }
    }
    verify_loaded_sources_in_root(units, xsh_root, "XSH", XSH_SOURCE_PIN)?;
    verify_loaded_sources_in_root(units, laputa_root, "Laputa", LAPUTA_SOURCE_PIN)
}

fn verify_loaded_sources_in_root(
    units: &[SourceUnit],
    root: &Path,
    label: &str,
    expected: &str,
) -> Result<(), String> {
    let paths = units
        .iter()
        .map(|unit| {
            let path = fs::canonicalize(&unit.path)
                .map_err(|error| format!("resolve loaded source '{}': {error}", unit.path))?;
            Ok(path.strip_prefix(root).ok().map(Path::to_path_buf))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut paths = paths.into_iter().flatten().collect::<Vec<_>>();
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return Ok(());
    }

    let tracked = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--error-unmatch", "--"])
        .args(&paths)
        .output()
        .map_err(|error| format!("check {label} source paths with git: {error}"))?;
    if !tracked.status.success() {
        return Err(format!(
            "a loaded source is not tracked by the frozen {label} checkout: {}",
            String::from_utf8_lossy(&tracked.stderr).trim()
        ));
    }

    let clean = Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("diff")
        .arg("--quiet")
        .arg(expected)
        .arg("--")
        .args(&paths)
        .status()
        .map_err(|error| format!("compare {label} sources to pin: {error}"))?;
    if !clean.success() {
        return Err(format!(
            "loaded {label} source files differ from frozen source pin {expected}"
        ));
    }
    Ok(())
}

fn usage() -> String {
    "usage: typing-annotation-inventory XSH_SOURCE_ROOT LAPUTA_SOURCE_ROOT".into()
}

fn cohort_inputs(
    xsh_root: &Path,
    laputa_root: &Path,
    source_pins: &[SourcePin<'_>],
) -> Result<Vec<ArenaEntryInput>, String> {
    let mut roots = XSH_ROOTS
        .iter()
        .map(|relative| (xsh_root, *relative))
        .collect::<Vec<_>>();
    roots.push((laputa_root, LAPUTA_ROOT));

    roots
        .into_iter()
        .map(|(root, relative)| {
            let path = fs::canonicalize(root.join(relative)).map_err(|error| {
                format!("resolve cohort source '{}': {error}", root.join(relative).display())
            })?;
            verify_project_config_for_entry(&path, source_pins)?;
            let bytes = fs::read(&path)
                .map_err(|error| format!("read cohort source '{}': {error}", path.display()))?;
            let module_roots = xsh::frontend::load::project_module_roots(&path)
                .map_err(|error| format!("resolve module roots for '{}': {error}", path.display()))?;
            Ok(ArenaEntryInput {
                file: path.to_string_lossy().into_owned(),
                bytes,
                module_roots,
            })
        })
        .collect()
}

fn report_load_errors(workspace: &LoadedArenaWorkspace) -> Result<(), String> {
    let errors = workspace
        .entries
        .iter()
        .filter(|entry| !entry.diagnostics.is_empty())
        .map(|entry| {
            format!(
                "{}: {:?}",
                entry.file,
                entry.diagnostics
            )
        })
        .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("cohort loading failed:\n{}", errors.join("\n")))
    }
}

fn inventory_workspace(
    workspace: &LoadedArenaWorkspace,
) -> Result<(Vec<SourceUnit>, Vec<Site>), String> {
    let units = source_units(workspace)?;
    let program = workspace.program.as_ref();
    let schemas = cohort_schema_index(program, &units);
    let mut sites = Vec::new();
    for unit in &units {
        inventory_unit(program, &workspace.sources, unit, &schemas, &mut sites)?;
    }
    sites.sort_by(|left, right| {
        (left.source_id, left.span.start(), left.kind, &left.owner).cmp(&(
            right.source_id,
            right.span.start(),
            right.kind,
            &right.owner,
        ))
    });
    Ok((units, sites))
}

fn source_units(workspace: &LoadedArenaWorkspace) -> Result<Vec<SourceUnit>, String> {
    let program = workspace.program.as_ref();
    let mut imported_physical_keys = BTreeSet::new();
    let mut units = BTreeMap::<SourceId, SourceUnit>::new();
    let entry_source_ids = workspace
        .entries
        .iter()
        .map(|entry| entry.source_id)
        .collect::<HashSet<_>>();
    let mut imported_source_ids = HashSet::new();

    for module in program.modules.iter().filter(|module| !module.internal) {
        let top_level = program.arena.stmt_ids(module.statements).collect::<Vec<_>>();
        let source_id = if let Some(first) = top_level.first() {
            program.arena.stmt(*first).span.source_id
        } else {
            empty_module_source_id(
                workspace,
                module,
                &entry_source_ids,
                &imported_source_ids,
            )?
        };
        if !imported_source_ids.insert(source_id) {
            return Err(format!(
                "loader modules share source identity {source_id:?}"
            ));
        }
        let source = workspace
            .sources
            .get(source_id)
            .ok_or_else(|| format!("loader returned unknown module source {source_id:?}"))?;
        let identity = module.key.clone();
        imported_physical_keys.insert(
            module
                .key
                .split('\0')
                .next()
                .unwrap_or(module.key.as_str())
                .to_owned(),
        );
        insert_unit(
            &mut units,
            SourceUnit {
                source_id,
                path: source.name().to_owned(),
                identity,
                top_level,
            },
        )?;
    }

    for entry in &workspace.entries {
        let physical_key = module_key(Path::new(&entry.file));
        if imported_physical_keys.contains(&physical_key) {
            continue;
        }
        let source = workspace
            .sources
            .get(entry.source_id)
            .ok_or_else(|| format!("loader returned unknown entry source {:?}", entry.source_id))?;
        let top_level = program.arena.stmt_ids(entry.statements).collect::<Vec<_>>();
        insert_unit(
            &mut units,
            SourceUnit {
                source_id: entry.source_id,
                path: source.name().to_owned(),
                identity: physical_key,
                top_level,
            },
        )?;
    }

    Ok(units.into_values().collect())
}

fn empty_module_source_id(
    workspace: &LoadedArenaWorkspace,
    module: &ArenaUserModule,
    entry_source_ids: &HashSet<SourceId>,
    imported_source_ids: &HashSet<SourceId>,
) -> Result<SourceId, String> {
    let physical_key = module
        .key
        .split('\0')
        .next()
        .unwrap_or(module.key.as_str());
    let module_path = fs::canonicalize(physical_key).map_err(|error| {
        format!(
            "resolve empty module source '{}' from loader key: {error}",
            physical_key
        )
    })?;
    workspace
        .sources
        .files()
        .iter()
        .find_map(|source| {
            if entry_source_ids.contains(&source.id())
                || imported_source_ids.contains(&source.id())
                || !Path::new(source.name()).is_absolute()
            {
                return None;
            }
            fs::canonicalize(source.name())
                .ok()
                .filter(|path| *path == module_path)
                .map(|_| source.id())
        })
        .ok_or_else(|| {
            format!(
                "empty loader module '{}' has no unclaimed source identity",
                module.key
            )
        })
}

fn insert_unit(
    units: &mut BTreeMap<SourceId, SourceUnit>,
    unit: SourceUnit,
) -> Result<(), String> {
    if let Some(previous) = units.get(&unit.source_id) {
        if previous.top_level != unit.top_level {
            return Err(format!(
                "source {:?} has conflicting loader statement ranges",
                unit.source_id
            ));
        }
        return Ok(());
    }
    units.insert(unit.source_id, unit);
    Ok(())
}

fn cohort_schema_index(program: &ArenaProgram, units: &[SourceUnit]) -> SchemaIndex {
    let mut index = SchemaIndex::default();
    for unit in units {
        index.modules.entry(unit.identity.clone()).or_default();
    }
    for unit in units {
        for statement in &unit.top_level {
            let (statement, exported) = match program.arena.stmt(*statement).kind {
                ArenaStmtKind::Export(inner) => (inner, true),
                _ => (*statement, false),
            };
            let kind = program.arena.stmt(statement).kind;
            match kind {
                ArenaStmtKind::TypeDef(type_def) => {
                    let definition = program.arena.type_def(type_def);
                    if matches!(
                        &definition.body,
                        ArenaTypeDefBody::RecordSchema(_) | ArenaTypeDefBody::TagUnion(_)
                    ) {
                        let module = index
                            .modules
                            .get_mut(&unit.identity)
                            .expect("schema index contains each source unit");
                        module.declared.insert(definition.name);
                        if exported {
                            module.exported.insert(definition.name);
                        }
                    }
                }
                ArenaStmtKind::ErrorDef(error_def) => {
                    let name = program.arena.error_def(error_def).name;
                    let module = index
                        .modules
                        .get_mut(&unit.identity)
                        .expect("schema index contains each source unit");
                    module.declared.insert(name);
                    if exported {
                        module.exported.insert(name);
                    }
                }
                ArenaStmtKind::Use(use_id) => {
                    let declaration = program.arena.use_stmt(use_id);
                    let namespace = declaration
                        .alias
                        .or_else(|| program.arena.names(declaration.path).last());
                    if let (Some(namespace), Some(target)) =
                        (namespace, declaration.resolved.as_deref())
                    {
                        index
                            .imports
                            .entry(unit.identity.clone())
                            .or_default()
                            .entry(namespace)
                            .or_default()
                            .insert(target.to_owned());
                    }
                }
                _ => {}
            }
        }
    }
    index
}

fn inventory_unit(
    program: &ArenaProgram,
    sources: &SourceMap,
    unit: &SourceUnit,
    schemas: &SchemaIndex,
    sites: &mut Vec<Site>,
) -> Result<(), String> {
    let source = sources
        .get(unit.source_id)
        .ok_or_else(|| format!("missing source text for {:?}", unit.source_id))?;
    let arena = &program.arena;
    let mut exported = HashSet::new();
    for statement in &unit.top_level {
        if let ArenaStmtKind::Export(inner) = arena.stmt(*statement).kind {
            exported.insert(inner);
        }
    }

    let source_rows = arena.source_rows();
    for statement_id in source_rows.stmt_ids(unit.source_id) {
        if arena.stmt_is_synthetic(statement_id) {
            continue;
        }
        let statement = arena.stmt(statement_id);
        let is_exported = exported.contains(&statement_id);
        match statement.kind {
            ArenaStmtKind::Const { target, ty, .. } => inventory_local_type(
                program,
                source.text(),
                unit,
                unit.source_id,
                statement.span,
                "const",
                target,
                ty,
                is_exported,
                schemas,
                sites,
            )?,
            ArenaStmtKind::Let { target, ty, .. } => inventory_local_type(
                program,
                source.text(),
                unit,
                unit.source_id,
                statement.span,
                "let",
                target,
                ty,
                is_exported,
                schemas,
                sites,
            )?,
            ArenaStmtKind::Var { target, ty, .. } => inventory_local_type(
                program,
                source.text(),
                unit,
                unit.source_id,
                statement.span,
                "var",
                target,
                ty,
                is_exported,
                schemas,
                sites,
            )?,
            ArenaStmtKind::Guard { target, ty, .. } => inventory_local_type(
                program,
                source.text(),
                unit,
                unit.source_id,
                statement.span,
                "guard",
                target,
                ty,
                is_exported,
                schemas,
                sites,
            )?,
            ArenaStmtKind::ProcDef(definition)
            | ArenaStmtKind::CliMain(definition)
            | ArenaStmtKind::PureDef(definition)
            | ArenaStmtKind::StreamDef(definition) => {
                inventory_function(
                    program,
                    source.text(),
                    unit,
                    unit.source_id,
                    statement_id,
                    statement.span,
                    definition,
                    is_exported,
                    schemas,
                    sites,
                )?;
            }
            ArenaStmtKind::SignalHook(hook_id) => {
                let hook = arena.signal_hook(hook_id);
                let body_span = arena.span(arena.block(hook.body).span);
                let effect_span = scan_header_effect_list(
                    unit.source_id,
                    source.text(),
                    statement.span,
                    body_span,
                    2,
                    true,
                )?
                .ok_or_else(|| {
                    format!(
                        "AST records signal-hook effects without a source list at {}:{}",
                        source.name(),
                        statement.span.start()
                    )
                })?;
                sites.push(Site {
                    source_id: unit.source_id,
                    kind: SiteKind::EffectList,
                    class: if is_exported {
                        SiteClass::ExportedInterface
                    } else {
                        SiteClass::InternalSignatureCandidateReview
                    },
                    span: effect_span,
                    owner_span: statement.span,
                    edit_span: Some(effect_span),
                    owner: format!("signal-hook {}", name_text(hook.signal)),
                    reason: if is_exported {
                        "intentional exported effect restriction; compare interface separately"
                            .to_owned()
                    } else {
                        "explicit effect list; semantic review pending".to_owned()
                    },
                });
            }
            _ => {}
        }
    }

    inventory_schema_declarations(program, unit, sites);
    inventory_effect_bounds(program, unit, sites);
    Ok(())
}

fn inventory_function(
    program: &ArenaProgram,
    source: &str,
    unit: &SourceUnit,
    source_id: SourceId,
    statement_id: StmtId,
    statement_span: Span,
    definition_id: FunctionDefId,
    exported: bool,
    schemas: &SchemaIndex,
    sites: &mut Vec<Site>,
) -> Result<(), String> {
    let arena = &program.arena;
    let definition = arena.function_def(definition_id);
    let cli_entry = matches!(arena.stmt(statement_id).kind, ArenaStmtKind::CliMain(_));
    let owner = format!("{} {}", function_kind(program, statement_id, definition), name_text(definition.name));
    let body_span = arena.span(arena.block(definition.body).span);

    if !definition.test_declaration {
        for param in arena.params(definition.params) {
            let Some(type_expr) = param.annotation else {
                continue;
            };
            let type_span = arena.type_expr_span(type_expr);
            let parameter_span = arena.span(param.span);
            let edit_span = annotation_syntax_span(
                source_id,
                source,
                parameter_span,
                type_span,
                TokenTag::Colon,
            )?;
            let (class, reason) = if cli_entry {
                (
                    SiteClass::SemanticBoundaryReview,
                    "CLI entry parameter defines an external process interface; semantic review pending"
                        .to_owned(),
                )
            } else {
                classify_type_site(
                    arena,
                    type_expr,
                    exported,
                    unit,
                    schemas,
                    SiteClass::InternalSignatureCandidateReview,
                )
            };
            sites.push(Site {
                source_id,
                kind: SiteKind::ParameterType,
                class,
                span: type_span,
                owner_span: statement_span,
                edit_span: Some(edit_span),
                owner: format!("{owner} parameter {}", name_text(param.name)),
                reason,
            });
        }

        if !definition.return_ty_defaulted {
            let type_span = arena.type_expr_span(definition.return_ty);
            let edit_span = annotation_syntax_span(
                source_id,
                source,
                statement_span,
                type_span,
                TokenTag::Arrow,
            )?;
            let (class, reason) = if cli_entry {
                (
                    SiteClass::SemanticBoundaryReview,
                    "CLI entry return annotation defines an external process interface; semantic review pending"
                        .to_owned(),
                )
            } else {
                classify_type_site(
                    arena,
                    definition.return_ty,
                    exported,
                    unit,
                    schemas,
                    SiteClass::InternalSignatureCandidateReview,
                )
            };
            sites.push(Site {
                source_id,
                kind: SiteKind::ReturnType,
                class,
                span: type_span,
                owner_span: statement_span,
                edit_span: Some(edit_span),
                owner: format!("{owner} return"),
                reason,
            });
        }
    }

    if definition.effects.is_some() {
        let effect_span = if definition.test_declaration {
            scan_header_effect_list(source_id, source, statement_span, body_span, 2, false)?
        } else {
            scan_callable_effect_list(source_id, source, statement_span, body_span)?
        }
        .ok_or_else(|| {
            format!(
                "AST records callable effects without a source list at {}:{}",
                source_id.raw(),
                statement_span.start()
            )
        })?;
        sites.push(Site {
            source_id,
            kind: SiteKind::EffectList,
            class: if exported {
                SiteClass::ExportedInterface
            } else if cli_entry || definition.test_declaration {
                SiteClass::SemanticBoundaryReview
            } else {
                SiteClass::InternalSignatureCandidateReview
            },
            span: effect_span,
            owner_span: statement_span,
            edit_span: Some(effect_span),
            owner: format!("{owner} effects"),
            reason: if exported {
                "intentional exported effect restriction; compare interface separately".to_owned()
            } else if cli_entry {
                "CLI entry effects define an external process interface; semantic review pending"
                    .to_owned()
            } else if definition.test_declaration {
                "test declaration effects constrain the native test body; semantic review pending"
                    .to_owned()
            } else {
                "explicit effect list; semantic review pending".to_owned()
            },
        });
    }
    Ok(())
}

fn inventory_local_type(
    program: &ArenaProgram,
    source: &str,
    unit: &SourceUnit,
    source_id: SourceId,
    owner_span: Span,
    prefix: &str,
    target: xsh::frontend::syntax::arena::BindingTargetId,
    type_expr: Option<TypeExprId>,
    exported: bool,
    schemas: &SchemaIndex,
    sites: &mut Vec<Site>,
) -> Result<(), String> {
    let Some(type_expr) = type_expr else {
        return Ok(());
    };
    let arena = &program.arena;
    let type_span = arena.type_expr_span(type_expr);
    let edit_span = annotation_syntax_span(
        source_id,
        source,
        owner_span,
        type_span,
        TokenTag::Colon,
    )?;
    let target_name = match &arena.binding_target(target).kind {
        ArenaBindingTargetKind::Name(name) => name_text(*name),
        ArenaBindingTargetKind::Record { .. } => "destructure".to_owned(),
    };
    let (class, reason) = classify_type_site(
        arena,
        type_expr,
        exported,
        unit,
        schemas,
        SiteClass::LocalCandidateReview,
    );
    sites.push(Site {
        source_id,
        kind: SiteKind::LocalType,
        class,
        span: type_span,
        owner_span,
        edit_span: Some(edit_span),
        owner: format!("{prefix} {target_name}"),
        reason,
    });
    Ok(())
}

fn function_kind(program: &ArenaProgram, statement_id: StmtId, definition: &ArenaFunctionDef) -> &'static str {
    if definition.test_declaration {
        return "test";
    }
    match program.arena.stmt(statement_id).kind {
        ArenaStmtKind::ProcDef(_) => "proc",
        ArenaStmtKind::CliMain(_) => "cli-main",
        ArenaStmtKind::PureDef(_) => "pure",
        ArenaStmtKind::StreamDef(_) => "stream",
        _ => "callable",
    }
}

fn classify_type_site(
    arena: &xsh::frontend::syntax::arena::AstArena,
    type_expr: TypeExprId,
    exported: bool,
    unit: &SourceUnit,
    schemas: &SchemaIndex,
    internal_class: SiteClass,
) -> (SiteClass, String) {
    if exported {
        return (
            SiteClass::ExportedInterface,
            "intentional exported restriction; compare interface separately".to_owned(),
        );
    }
    let reasons = type_site_reviews(arena, type_expr, unit, schemas);
    if !reasons.is_empty() {
        return (SiteClass::SemanticBoundaryReview, reasons.join(","));
    }
    (internal_class, "candidate only; semantic review pending".to_owned())
}

fn type_site_reviews(
    arena: &xsh::frontend::syntax::arena::AstArena,
    root: TypeExprId,
    unit: &SourceUnit,
    schemas: &SchemaIndex,
) -> Vec<String> {
    let mut reasons = BTreeSet::new();
    let mut pending = vec![root];
    let mut visited = HashSet::new();
    while let Some(type_expr) = pending.pop() {
        if !visited.insert(type_expr) {
            continue;
        }
        let data = arena.type_expr_data[type_expr.index()];
        match arena.type_expr_tags[type_expr.index()] {
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                if name == Name::ANY {
                    reasons.insert("explicit Any dynamic boundary".to_owned());
                }
                if schemas
                    .modules
                    .get(&unit.identity)
                    .is_some_and(|module| module.declared.contains(&name))
                {
                    reasons.insert(format!(
                        "local type {} is a schema or error family in module {}",
                        name_text(name),
                        unit.identity
                    ));
                }
            }
            ArenaTypeExprTag::Qualified => {
                let namespace = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let targets = schemas
                    .imports
                    .get(&unit.identity)
                    .and_then(|imports| imports.get(&namespace));
                match targets {
                    Some(targets) if targets.len() == 1 => {
                        let target = targets.first().expect("one resolved import target");
                        match schemas.modules.get(target) {
                            Some(module) if module.exported.contains(&name) => {
                                reasons.insert(format!(
                                    "qualified type {}.{} is an exported schema or error family in module {}",
                                    name_text(namespace),
                                    name_text(name),
                                    target
                                ));
                            }
                            Some(_) => {}
                            None => {
                                reasons.insert(format!(
                                    "unresolved qualified schema identity for {}.{} through loaded module {}",
                                    name_text(namespace),
                                    name_text(name),
                                    target
                                ));
                            }
                        }
                    }
                    Some(_) => {
                        reasons.insert(format!(
                            "unresolved qualified schema identity for {}.{} through ambiguous imports",
                            name_text(namespace),
                            name_text(name)
                        ));
                    }
                    None => {
                        reasons.insert(format!(
                            "unresolved qualified schema identity for {}.{}",
                            name_text(namespace),
                            name_text(name)
                        ));
                    }
                }
            }
            _ => {}
        }
        arena.for_each_type_expr_child(type_expr, |child| {
            if let ArenaChild::TypeExpr(child) = child {
                pending.push(child);
            }
        });
    }
    reasons.into_iter().collect()
}

fn annotation_syntax_span(
    source_id: SourceId,
    source: &str,
    owner_span: Span,
    type_span: Span,
    delimiter: TokenTag,
) -> Result<Span, String> {
    if owner_span.source_id != source_id || type_span.source_id != source_id {
        return Err(format!(
            "annotation owner and type must share source identity {source_id:?}"
        ));
    }
    if type_span.start() < owner_span.start() || type_span.end() > owner_span.end() {
        return Err(format!(
            "type span {:?} is outside owner span {:?}",
            type_span, owner_span
        ));
    }
    let prefix = source
        .get(owner_span.start()..type_span.start())
        .ok_or_else(|| format!("invalid owner/type slice for {type_span:?}"))?;
    let tokens = Lexer::new(source_id, prefix).lex_compact().token_table;
    let mut previous = None;
    for index in 0..tokens.len() {
        let tag = tokens
            .tag_at(index)
            .ok_or_else(|| format!("missing token {index} in annotation prefix"))?;
        if matches!(tag, TokenTag::Comment | TokenTag::Newline | TokenTag::Eof) {
            continue;
        }
        previous = Some(index);
    }
    let index = previous.ok_or_else(|| format!("missing {delimiter:?} before {type_span:?}"))?;
    if tokens.tag_at(index) != Some(delimiter) {
        return Err(format!(
            "AST type at {:?} is not preceded by {delimiter:?}; previous token is {:?}",
            type_span,
            tokens.tag_at(index)
        ));
    }
    let start = owner_span.start()
        + tokens
            .start_at(index)
            .ok_or_else(|| format!("missing delimiter start at token {index}"))?;
    Ok(Span::new(source_id, start, type_span.end()))
}

fn scan_callable_effect_list(
    source_id: SourceId,
    source: &str,
    statement_span: Span,
    body_span: Span,
) -> Result<Option<Span>, String> {
    let signature = signature_slice(source, statement_span, body_span)?;
    let tokens = Lexer::new(source_id, signature).lex_compact().token_table;
    let mut depth = 0usize;
    let mut parameters_closed = false;
    for index in 0..tokens.len() {
        let tag = tokens
            .tag_at(index)
            .ok_or_else(|| format!("missing token {index} in callable signature"))?;
        if matches!(tag, TokenTag::Comment | TokenTag::Newline) {
            continue;
        }
        if !parameters_closed {
            match tag {
                TokenTag::LParen => depth += 1,
                TokenTag::RParen => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| "unbalanced callable parameter parentheses".to_owned())?;
                    parameters_closed = depth == 0;
                }
                TokenTag::Eof => return Ok(None),
                _ => {}
            }
            continue;
        }
        if tag != TokenTag::LBracket {
            return Ok(None);
        }
        return effect_bracket_span(source_id, signature, &tokens, index, statement_span.start())
            .map(Some);
    }
    Ok(None)
}

fn scan_header_effect_list(
    source_id: SourceId,
    source: &str,
    statement_span: Span,
    body_span: Span,
    significant_tokens_before_list: usize,
    allow_header_tokens_before_list: bool,
) -> Result<Option<Span>, String> {
    let signature = signature_slice(source, statement_span, body_span)?;
    let tokens = Lexer::new(source_id, signature).lex_compact().token_table;
    let mut significant = 0usize;
    for index in 0..tokens.len() {
        let tag = tokens
            .tag_at(index)
            .ok_or_else(|| format!("missing token {index} in header"))?;
        if matches!(tag, TokenTag::Comment | TokenTag::Newline | TokenTag::Eof) {
            continue;
        }
        if significant < significant_tokens_before_list {
            significant += 1;
            continue;
        }
        if tag != TokenTag::LBracket && allow_header_tokens_before_list {
            continue;
        }
        if tag != TokenTag::LBracket {
            return Ok(None);
        }
        return effect_bracket_span(source_id, signature, &tokens, index, statement_span.start())
            .map(Some);
    }
    Ok(None)
}

fn signature_slice<'a>(
    source: &'a str,
    statement_span: Span,
    body_span: Span,
) -> Result<&'a str, String> {
    if statement_span.source_id != body_span.source_id {
        return Err(format!(
            "effect-list owner and body have different sources: {:?} and {:?}",
            statement_span.source_id, body_span.source_id
        ));
    }
    if body_span.start() < statement_span.start() {
        return Err(format!("callable body precedes owner {statement_span:?}"));
    }
    source
        .get(statement_span.start()..body_span.start())
        .ok_or_else(|| format!("invalid signature slice for owner {statement_span:?}"))
}

fn effect_bracket_span(
    source_id: SourceId,
    signature: &str,
    tokens: &xsh::frontend::syntax::token::TokenTable,
    open_index: usize,
    base: usize,
) -> Result<Span, String> {
    let open_start = tokens
        .start_at(open_index)
        .ok_or_else(|| format!("missing effect-list opening bracket {open_index}"))?;
    let mut depth = 0usize;
    for index in open_index..tokens.len() {
        let tag = tokens
            .tag_at(index)
            .ok_or_else(|| format!("missing effect-list token {index}"))?;
        match tag {
            TokenTag::LBracket => depth += 1,
            TokenTag::RBracket => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| "unbalanced effect-list brackets".to_owned())?;
                if depth == 0 {
                    let end = tokens
                        .end_at(index, signature)
                        .ok_or_else(|| format!("missing effect-list closing bracket {index}"))?;
                    return Ok(Span::new(source_id, base + open_start, base + end));
                }
            }
            TokenTag::Eof => break,
            _ => {}
        }
    }
    Err(format!("AST effect list at offset {} has no closing bracket", base + open_start))
}

fn inventory_schema_declarations(program: &ArenaProgram, unit: &SourceUnit, sites: &mut Vec<Site>) {
    let arena = &program.arena;
    for statement_id in &unit.top_level {
        let statement = arena.stmt(*statement_id);
        let (kind, exported) = match statement.kind {
            ArenaStmtKind::Export(inner) => (arena.stmt(inner).kind, true),
            kind => (kind, false),
        };
        match kind {
            ArenaStmtKind::TypeDef(definition_id) => {
                let definition = arena.type_def(definition_id);
                let owner = format!("type {}", name_text(definition.name));
                sites.push(schema_site(
                    unit.source_id,
                    statement.span,
                    statement.span,
                    owner.clone(),
                    exported,
                ));
                match &definition.body {
                    ArenaTypeDefBody::RecordSchema(fields) => {
                        for field in arena.schema_fields(*fields) {
                            let span = arena.type_expr_span(field.ty);
                            let owner_span = arena.span(field.span);
                            sites.push(schema_site(
                                unit.source_id,
                                span,
                                owner_span,
                                format!("{owner} field {}", name_text(field.name)),
                                exported,
                            ));
                        }
                    }
                    ArenaTypeDefBody::TagUnion(variants) => {
                        for variant in arena.tag_variants(*variants) {
                            let owner_span = arena.span(variant.span);
                            for (payload_index, raw_type_expr) in
                                arena.extra_range(variant.fields).iter().enumerate()
                            {
                                let type_expr = TypeExprId::from_index(*raw_type_expr as usize);
                                let span = arena.type_expr_span(type_expr);
                                sites.push(schema_site(
                                    unit.source_id,
                                    span,
                                    owner_span,
                                    format!(
                                        "{owner} variant {} payload {payload_index}",
                                        name_text(variant.name)
                                    ),
                                    exported,
                                ));
                            }
                        }
                    }
                    ArenaTypeDefBody::ModuleContract { entries, .. } => {
                        for entry in arena.module_contract_entries(*entries) {
                            sites.push(Site {
                                source_id: unit.source_id,
                                kind: SiteKind::ModuleContract,
                                class: SiteClass::ExportedInterface,
                                span: arena.span(entry.span),
                                owner_span: statement.span,
                                edit_span: None,
                                owner: format!("{owner} contract {}", name_text(entry.name)),
                                reason: if exported {
                                    "exported module contract; preserved".to_owned()
                                } else {
                                    "module contract declaration; preserved".to_owned()
                                },
                            });
                        }
                    }
                    ArenaTypeDefBody::Alias(_) => {}
                }
            }
            ArenaStmtKind::ErrorDef(definition_id) => {
                let definition = arena.error_def(definition_id);
                let owner = format!("error {}", name_text(definition.name));
                sites.push(schema_site(
                    unit.source_id,
                    statement.span,
                    statement.span,
                    owner.clone(),
                    exported,
                ));
                for variant in arena.error_variants(definition.variants) {
                    for field in arena.error_fields(variant.fields) {
                        let span = arena.type_expr_span(field.ty);
                        let owner_span = arena.span(field.span);
                        sites.push(schema_site(
                            unit.source_id,
                            span,
                            owner_span,
                            format!(
                                "{owner} variant {} field {}",
                                name_text(variant.name),
                                name_text(field.name)
                            ),
                            exported,
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

fn schema_site(
    source_id: SourceId,
    span: Span,
    owner_span: Span,
    owner: String,
    exported: bool,
) -> Site {
    Site {
        source_id,
        kind: SiteKind::SchemaDeclaration,
        class: SiteClass::DomainWireSchema,
        span,
        owner_span,
        edit_span: None,
        owner,
        reason: if exported {
            "exported schema declaration; excluded from removal denominator and compared separately".to_owned()
        } else {
            "type or wire schema declaration; excluded from removal denominator".to_owned()
        },
    }
}

fn inventory_effect_bounds(program: &ArenaProgram, unit: &SourceUnit, sites: &mut Vec<Site>) {
    for bound in &program.arena.block_effect_bounds {
        if bound.head.source_id != unit.source_id {
            continue;
        }
        let body_span = program.arena.span(program.arena.block(bound.block).span);
        sites.push(Site {
            source_id: unit.source_id,
            kind: SiteKind::EffectBound,
            class: SiteClass::EffectBoundPreserved,
            span: bound.head,
            owner_span: body_span,
            edit_span: None,
            owner: format!("without-bound block {:?}", bound.block),
            reason: "negative lexical effect constraint; not a declaration effect list".to_owned(),
        });
    }
}

fn name_text(name: Name) -> String {
    name.as_str().as_str().to_owned()
}

fn write_inventory(
    workspace: &LoadedArenaWorkspace,
    units: &[SourceUnit],
    sites: &[Site],
) -> io::Result<()> {
    let stdout = io::stdout();
    write_inventory_to(io::BufWriter::new(stdout.lock()), workspace, units, sites)
}

fn write_inventory_to(
    mut output: impl Write,
    workspace: &LoadedArenaWorkspace,
    units: &[SourceUnit],
    sites: &[Site],
) -> io::Result<()> {
    writeln!(output, "source-pin\txsh\t{XSH_SOURCE_PIN}")?;
    writeln!(output, "source-pin\tlaputa-read-only\t{LAPUTA_SOURCE_PIN}")?;
    writeln!(output, "compiler-identity\tnot-qualified-by-the-program-source-pin")?;
    for root in XSH_ROOTS {
        writeln!(output, "cohort-root\txsh\t{root}")?;
    }
    writeln!(output, "cohort-root\tlaputa\t{LAPUTA_ROOT}")?;
    writeln!(output, "denominator-status\teligible-locals\tpending-semantic-review")?;
    writeln!(output, "denominator-status\teligible-internal-signatures\tpending-semantic-review")?;
    for unit in units {
        writeln!(
            output,
            "source\t{}\t{}\t{}",
            unit.source_id.raw(),
            tsv(&unit.path),
            tsv(&unit.identity)
        )?;
    }
    writeln!(output, "site\tsource_id\tfile\tkind\tclass\tspan_bytes\towner_span_bytes\tedit_span_bytes\tline\tcolumn\towner\treason")?;

    for site in sites {
        let Some(source) = workspace.sources.get(site.source_id) else {
            return Err(io::Error::other(format!("missing source {:?}", site.source_id)));
        };
        let location = source.location(site.span.start()).ok_or_else(|| {
            io::Error::other(format!("invalid source location for {:?}", site.span))
        })?;
        writeln!(
            output,
            "site\t{}\t{}\t{}\t{}\t{}..{}\t{}..{}\t{}\t{}\t{}\t{}\t{}",
            site.source_id.raw(),
            tsv(source.name()),
            site.kind.label(),
            site.class.label(),
            site.span.start(),
            site.span.end(),
            site.owner_span.start(),
            site.owner_span.end(),
            site.edit_span
                .map(|span| format!("{}..{}", span.start(), span.end()))
                .unwrap_or_else(|| "-".to_owned()),
            location.line,
            location.column,
            tsv(&site.owner),
            tsv(&site.reason),
        )?;
    }

    let mut per_file = BTreeMap::<(String, usize), Counts>::new();
    let mut totals = Counts::default();
    for unit in units {
        let source = workspace
            .sources
            .get(unit.source_id)
            .ok_or_else(|| io::Error::other(format!("missing source {:?}", unit.source_id)))?;
        per_file
            .entry((source.name().to_owned(), unit.source_id.raw()))
            .or_default();
    }
    for site in sites {
        let source = workspace
            .sources
            .get(site.source_id)
            .ok_or_else(|| io::Error::other(format!("missing source {:?}", site.source_id)))?;
        let path = source.name().to_owned();
        count_site(&mut per_file.entry((path, site.source_id.raw())).or_default(), site);
        count_site(&mut totals, site);
    }
    writeln!(output, "per-file\tsource_id\tfile\tlocal_type_candidate\tlocal_type_review\tinternal_parameter_candidate\tinternal_parameter_review\tinternal_return_candidate\tinternal_return_review\tinternal_effect_candidate\tinternal_effect_review\texported_interface\tschema_declaration\teffect_bound")?;
    for ((path, source_id), counts) in per_file {
        write_counts(&mut output, "file", Some(source_id), &path, &counts)?;
    }
    write_counts(
        &mut output,
        "total",
        None,
        "all selected source identities",
        &totals,
    )?;
    writeln!(output, "removal-percentage\tnot-computed")?;
    writeln!(output, "source-identities\t{}", units.len())?;
    output.flush()
}

fn count_site(counts: &mut Counts, site: &Site) {
    match site.kind {
        SiteKind::LocalType => match site.class {
            SiteClass::ExportedInterface => counts.exported_interface += 1,
            SiteClass::SemanticBoundaryReview => counts.local_type_review += 1,
            _ => counts.local_type_candidate += 1,
        },
        SiteKind::ParameterType => match site.class {
            SiteClass::ExportedInterface => counts.exported_interface += 1,
            SiteClass::SemanticBoundaryReview => counts.internal_parameter_review += 1,
            _ => counts.internal_parameter_candidate += 1,
        },
        SiteKind::ReturnType => match site.class {
            SiteClass::ExportedInterface => counts.exported_interface += 1,
            SiteClass::SemanticBoundaryReview => counts.internal_return_review += 1,
            _ => counts.internal_return_candidate += 1,
        },
        SiteKind::EffectList => match site.class {
            SiteClass::ExportedInterface => counts.exported_interface += 1,
            SiteClass::SemanticBoundaryReview => counts.internal_effect_review += 1,
            _ => counts.internal_effect_candidate += 1,
        },
        SiteKind::EffectBound => counts.effect_bound += 1,
        SiteKind::SchemaDeclaration => counts.schema_declaration += 1,
        SiteKind::ModuleContract => counts.exported_interface += 1,
    }
}

fn write_counts(
    output: &mut impl Write,
    row: &str,
    source_id: Option<usize>,
    path: &str,
    counts: &Counts,
) -> io::Result<()> {
    let fields = [
        counts.local_type_candidate,
        counts.local_type_review,
        counts.internal_parameter_candidate,
        counts.internal_parameter_review,
        counts.internal_return_candidate,
        counts.internal_return_review,
        counts.internal_effect_candidate,
        counts.internal_effect_review,
        counts.exported_interface,
        counts.schema_declaration,
        counts.effect_bound,
    ]
    .into_iter()
    .map(|count| count.to_string())
    .collect::<Vec<_>>()
    .join("\t");
    writeln!(
        output,
        "{row}\t{}\t{}\t{fields}",
        source_id
            .map(|source_id| source_id.to_string())
            .unwrap_or_else(|| "-".to_owned()),
        tsv(path),
    )
}

fn tsv(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\0', "\\0")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::{
        ArenaEntryInput, SiteClass, SiteKind, inventory_workspace, parse_load_entries_shared_arena_only,
        scan_callable_effect_list, source_units, SourceId, Span,
    };

    struct ScratchDirectory(std::path::PathBuf);

    impl Drop for ScratchDirectory {
        fn drop(&mut self) {
            if let Err(error) = std::fs::remove_dir_all(&self.0) {
                if std::thread::panicking() {
                    eprintln!("remove typing inventory test scratch '{}': {error}", self.0.display());
                } else {
                    panic!("remove typing inventory test scratch '{}': {error}", self.0.display());
                }
            }
        }
    }

    fn scratch_directory(label: &str) -> ScratchDirectory {
        let scratch_root = std::env::current_dir()
            .expect("current directory")
            .join(".work/tmp");
        std::fs::create_dir_all(&scratch_root).expect("create scratch root");
        let root = (0..100)
            .find_map(|attempt| {
                let path = scratch_root.join(format!(
                    "typing-{label}-{}-{attempt}",
                    std::process::id()
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => Some(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("create scratch directory: {error}"),
                }
            })
            .expect("available scratch directory");
        ScratchDirectory(root)
    }

    fn inventory_source(source: &str) -> Vec<super::Site> {
        let workspace = parse_load_entries_shared_arena_only(vec![ArenaEntryInput {
            file: "typing-annotation-inventory-test.xsh".to_owned(),
            bytes: source.as_bytes().to_vec(),
            module_roots: Vec::new(),
        }]);
        assert!(
            workspace.entries.iter().all(|entry| entry.diagnostics.is_empty()),
            "{:?}",
            workspace
                .entries
                .iter()
                .map(|entry| &entry.diagnostics)
                .collect::<Vec<_>>()
        );
        workspace
            .program
            .symbol_owner()
            .with_current(|| inventory_workspace(&workspace).expect("visitor inventory"))
            .1
    }

    fn effect_span(source: &str, expected_effects: bool) -> Option<Span> {
        let source_id = SourceId::new(0);
        let body_start = source.find('{').expect("body start");
        let statement = Span::new(source_id, 0, source.len());
        let body = Span::new(source_id, body_start, source.len());
        let actual = scan_callable_effect_list(source_id, source, statement, body)
            .expect("effect-list scan");
        assert_eq!(actual.is_some(), expected_effects);
        actual
    }

    #[test]
    fn effect_list_scan_skips_nested_bracket_types_calls_comments_and_newlines() {
        let source = "proc transform(value: Map[Str, List[Int]] = call(1, nested(2))) # header\n [fs, net] -> Int {\n}\n";
        let span = effect_span(source, true).expect("effect list");
        assert_eq!(&source[span.range()], "[fs, net]");
    }

    #[test]
    fn effect_list_scan_keeps_empty_explicit_list_distinct_from_no_list() {
        let source = "proc empty() [] -> [Int] {\n}\n";
        let span = effect_span(source, true).expect("empty effect list");
        assert_eq!(&source[span.range()], "[]");
    }

    #[test]
    fn effect_list_scan_does_not_take_bracketed_parameter_or_return_types() {
        let source = "proc typed(value: [Int]) -> [Str] {\n}\n";
        assert!(effect_span(source, false).is_none());
    }

    #[test]
    fn visitor_counts_annotations_and_separates_public_schema_and_boundaries() {
        let sites = inventory_source(
            "export type Payload = {value: Any}\n\
             export proc public(value: Payload) [error] -> Any { value }\n\
             proc internal(values: List[Int] = []) [] -> Int {\n\
               let local: Int = 1\n\
               local\n\
             }\n\
             proc uses_schema(value: Payload) [] {}\n",
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| site.kind == SiteKind::LocalType)
                .count(),
            1
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| {
                    site.kind == SiteKind::LocalType
                        && site.class == SiteClass::LocalCandidateReview
                })
                .count(),
            1
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| site.kind == SiteKind::ParameterType)
                .count(),
            3
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| {
                    site.kind == SiteKind::ParameterType
                        && site.class == SiteClass::SemanticBoundaryReview
                })
                .count(),
            1
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| {
                    site.kind == SiteKind::ParameterType
                        && site.class == SiteClass::ExportedInterface
                })
                .count(),
            1
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| site.kind == SiteKind::SchemaDeclaration)
                .count(),
            2
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| {
                    site.kind == SiteKind::EffectList
                        && site.class == SiteClass::ExportedInterface
                })
                .count(),
            1
        );
        assert_eq!(
            sites
                .iter()
                .filter(|site| {
                    site.kind == SiteKind::EffectList
                        && site.owner == "proc internal effects"
                        && site.class == SiteClass::InternalSignatureCandidateReview
                })
                .count(),
            1
        );
    }

    #[test]
    fn schema_review_uses_module_identity_for_bare_and_qualified_names() {
        let scratch = scratch_directory("schema-identity");
        let root = scratch.0.clone();
        std::fs::write(
            root.join("model.xsh"),
            "export type Payload = {value: Int}\n",
        )
        .expect("write schema module");
        std::fs::write(
            root.join("local_alias.xsh"),
            "type Payload = Int\nproc consume(value: Payload) [] {}\n",
        )
        .expect("write alias module");
        let entry = root.join("main.xsh");
        let workspace = parse_load_entries_shared_arena_only(vec![ArenaEntryInput {
            file: entry.to_string_lossy().into_owned(),
            bytes: b"use model\nuse local_alias\nproc qualified(value: model.Payload) [] {}\n"
                .to_vec(),
            module_roots: vec![root.clone()],
        }]);
        assert!(workspace.entries.iter().all(|entry| entry.diagnostics.is_empty()));
        let sites = workspace
            .program
            .symbol_owner()
            .with_current(|| inventory_workspace(&workspace).expect("visitor inventory"))
            .1;
        let local_alias = sites
            .iter()
            .find(|site| site.owner == "proc consume parameter value")
            .expect("local alias parameter site");
        assert_eq!(
            local_alias.class,
            SiteClass::InternalSignatureCandidateReview
        );
        let qualified_schema = sites
            .iter()
            .find(|site| site.owner == "proc qualified parameter value")
            .expect("qualified schema parameter site");
        assert_eq!(qualified_schema.class, SiteClass::SemanticBoundaryReview);
    }

    #[test]
    fn source_units_keep_empty_imported_entry_once_with_zero_counts() {
        let scratch = scratch_directory("empty-module");
        let root = scratch.0.clone();
        let entry = root.join("entry.xsh");
        let empty = root.join("empty.xsh");
        std::fs::write(&empty, "# comment only\n").expect("write empty module");
        let inputs = [
            ArenaEntryInput {
                file: entry.to_string_lossy().into_owned(),
                bytes: b"use empty\n".to_vec(),
                module_roots: vec![root.clone()],
            },
            ArenaEntryInput {
                file: empty.to_string_lossy().into_owned(),
                bytes: b"# comment only\n".to_vec(),
                module_roots: vec![root.clone()],
            },
        ];
        let workspace = parse_load_entries_shared_arena_only(inputs.into());
        assert!(workspace.entries.iter().all(|entry| entry.diagnostics.is_empty()));
        let units = source_units(&workspace).expect("source identity inventory");
        let empty_units = units
            .iter()
            .filter(|unit| unit.path.ends_with("empty.xsh"))
            .collect::<Vec<_>>();
        assert_eq!(empty_units.len(), 1);
        assert_ne!(empty_units[0].source_id, workspace.entries[1].source_id);
        assert!(empty_units[0].top_level.is_empty());
        let (inventory_units, sites) = workspace
            .program
            .symbol_owner()
            .with_current(|| inventory_workspace(&workspace).expect("visitor inventory"));
        assert!(sites.iter().all(|site| site.source_id != empty_units[0].source_id));
        let mut report = Vec::new();
        super::write_inventory_to(&mut report, &workspace, &inventory_units, &sites)
            .expect("write zero-site inventory row");
        let report = String::from_utf8(report).expect("decode inventory report");
        let zero_counts = ["0"; 11].join("\t");
        assert!(report.contains(&format!(
            "file\t{}\t{}\t{zero_counts}\n",
            empty_units[0].source_id.raw(),
            empty_units[0].path
        )));
    }

    #[test]
    fn annotation_spans_are_byte_exact_after_utf8_comments() {
        let source = "# café before parameter\nproc render(value: Int) [] {\n  # août before local\n  let local: Str = \"ok\"\n}\n";
        let sites = inventory_source(source);
        let parameter = sites
            .iter()
            .find(|site| site.owner == "proc render parameter value")
            .expect("parameter annotation");
        assert_eq!(&source[parameter.span.range()], "Int");
        assert_eq!(
            &source[parameter.edit_span.expect("parameter edit span").range()],
            ": Int"
        );
        let local = sites
            .iter()
            .find(|site| site.owner == "let local")
            .expect("local annotation");
        assert_eq!(&source[local.span.range()], "Str");
        assert_eq!(
            &source[local.edit_span.expect("local edit span").range()],
            ": Str"
        );
    }

    #[test]
    fn selected_module_config_must_be_tracked_and_match_source_pin() {
        let scratch = scratch_directory("module-config-pin");
        let root = scratch.0.clone();
        let entry = root.join("bin/sub/entry.xsh");
        std::fs::create_dir_all(entry.parent().expect("entry parent"))
            .expect("create entry directory");
        std::fs::write(root.join("xsht-config.ini"), "module_path = modules\n")
            .expect("write project config");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-c")
                .arg(format!("safe.directory={}", root.display()))
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .expect("run git")
        };
        assert!(git(&["init", "--quiet"]).status.success());
        assert!(git(&["config", "user.name", "Typing inventory test"]).status.success());
        assert!(git(&["config", "user.email", "typing-inventory@example.invalid"]).status.success());
        assert!(git(&["add", "xsht-config.ini"]).status.success());
        assert!(git(&["commit", "--quiet", "-m", "snapshot"]).status.success());
        let revision = String::from_utf8(git(&["rev-parse", "--verify", "HEAD"]).stdout)
            .expect("decode revision");
        let pin = super::SourcePin {
            label: "fixture",
            root: &root,
            revision: revision.trim(),
        };
        assert!(super::verify_project_config_for_entry(&entry, &[pin]).is_ok());

        std::fs::write(root.join("xsht-config.ini"), "module_path = changed\n")
            .expect("modify tracked project config");
        let dirty = super::verify_project_config_for_entry(&entry, &[pin])
            .expect_err("modified tracked config must fail");
        assert!(dirty.contains("differs from frozen fixture source pin"));

        assert!(git(&["checkout", "--", "xsht-config.ini"]).status.success());
        std::fs::write(
            root.join("bin/xsht-config.ini"),
            "module_path = shadow\n",
        )
        .expect("write untracked shadow config");
        assert_eq!(
            xsh::frontend::load::nearest_project_config_dir(&entry),
            Some(root.join("bin"))
        );
        let shadow = super::verify_project_config_for_entry(&entry, &[pin])
            .expect_err("untracked nearest config must fail");
        assert!(shadow.contains("differs from frozen fixture source pin"));
    }

    #[test]
    fn selected_module_config_cannot_fall_back_to_a_clean_ancestor() {
        let scratch = scratch_directory("module-config-ancestor");
        let root = scratch.0.clone();
        let entry = root.join("bin/sub/entry.xsh");
        std::fs::create_dir_all(entry.parent().expect("entry parent"))
            .expect("create entry directory");
        std::fs::write(root.join("xsht-config.ini"), "module_path = root\n")
            .expect("write root project config");
        std::fs::write(root.join("bin/xsht-config.ini"), "module_path = bin\n")
            .expect("write nested project config");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-c")
                .arg(format!("safe.directory={}", root.display()))
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .expect("run git")
        };
        assert!(git(&["init", "--quiet"]).status.success());
        assert!(git(&["config", "user.name", "Typing inventory test"]).status.success());
        assert!(git(&["config", "user.email", "typing-inventory@example.invalid"]).status.success());
        assert!(git(&["add", "xsht-config.ini", "bin/xsht-config.ini"]).status.success());
        assert!(git(&["commit", "--quiet", "-m", "snapshot"]).status.success());
        let revision = String::from_utf8(git(&["rev-parse", "--verify", "HEAD"]).stdout)
            .expect("decode revision");
        let pin = super::SourcePin {
            label: "fixture",
            root: &root,
            revision: revision.trim(),
        };

        let selected = xsh::frontend::load::nearest_project_config_dir(&entry)
            .expect("nearest nested config");
        assert_eq!(selected, root.join("bin"));
        assert!(super::verify_project_config_selection(&entry, Some(&selected), &[pin]).is_ok());

        std::fs::remove_file(root.join("bin/xsht-config.ini"))
            .expect("remove pinned nearest config");
        let selected = xsh::frontend::load::nearest_project_config_dir(&entry)
            .expect("clean ancestor config becomes selected");
        assert_eq!(selected, root);
        let error = super::verify_project_config_selection(&entry, Some(&selected), &[pin])
            .expect_err("pinned nearest config must not fall back to an ancestor");
        assert!(error.contains("selected project config directory differs from frozen fixture source pin"));
    }

    #[test]
    fn selected_root_module_config_cannot_disappear_from_the_source_pin() {
        let scratch = scratch_directory("module-config-disappeared");
        let root = scratch.0.clone();
        let entry = root.join("bin/sub/entry.xsh");
        std::fs::create_dir_all(entry.parent().expect("entry parent"))
            .expect("create entry directory");
        std::fs::write(root.join("xsht-config.ini"), "module_path = root\n")
            .expect("write root project config");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-c")
                .arg(format!("safe.directory={}", root.display()))
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .expect("run git")
        };
        assert!(git(&["init", "--quiet"]).status.success());
        assert!(git(&["config", "user.name", "Typing inventory test"]).status.success());
        assert!(git(&["config", "user.email", "typing-inventory@example.invalid"]).status.success());
        assert!(git(&["add", "xsht-config.ini"]).status.success());
        assert!(git(&["commit", "--quiet", "-m", "snapshot"]).status.success());
        let revision = String::from_utf8(git(&["rev-parse", "--verify", "HEAD"]).stdout)
            .expect("decode revision");
        let pin = super::SourcePin {
            label: "fixture",
            root: &root,
            revision: revision.trim(),
        };
        std::fs::remove_file(root.join("xsht-config.ini"))
            .expect("remove pinned root config");

        let error = super::verify_project_config_selection(&entry, None, &[pin])
            .expect_err("pinned root config must not disappear from the selected source view");
        assert!(error.contains("pinned fixture source has a selected project config"));
    }

    #[test]
    fn tag_union_payload_types_are_schema_sites() {
        let sites = inventory_source("enum Payload { Wrapped(Int), Named(Str), Empty }\n");
        let schema_sites = sites
            .iter()
            .filter(|site| site.kind == SiteKind::SchemaDeclaration)
            .collect::<Vec<_>>();
        assert_eq!(schema_sites.len(), 3);
        assert!(schema_sites.iter().any(|site| site.owner == "type Payload"));
        assert!(schema_sites
            .iter()
            .any(|site| site.owner == "type Payload variant Wrapped payload 0"));
        assert!(schema_sites
            .iter()
            .any(|site| site.owner == "type Payload variant Named payload 0"));
        assert!(schema_sites
            .iter()
            .all(|site| site.class == SiteClass::DomainWireSchema));
    }

    #[test]
    fn source_units_count_an_imported_entry_file_once() {
        let scratch = scratch_directory("inventory-import");
        let root = scratch.0.clone();
        let shared = root.join("shared.xsh");
        std::fs::write(&shared, "export proc included() [] {}\n").expect("write shared module");
        let inputs = [
            ArenaEntryInput {
                file: root.join("entry.xsh").to_string_lossy().into_owned(),
                bytes: b"use shared\n".to_vec(),
                module_roots: vec![root.clone()],
            },
            ArenaEntryInput {
                file: shared.to_string_lossy().into_owned(),
                bytes: b"export proc included() [] {}\n".to_vec(),
                module_roots: vec![root.clone()],
            },
        ];
        let workspace = parse_load_entries_shared_arena_only(inputs.into());
        assert!(workspace.entries.iter().all(|entry| entry.diagnostics.is_empty()));
        let units = source_units(&workspace).expect("source identity inventory");
        assert_eq!(
            units
                .iter()
                .filter(|unit| unit.path.ends_with("shared.xsh"))
                .count(),
            1
        );
    }
}
