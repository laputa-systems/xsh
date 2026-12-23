use super::{CliOutput, Stage, StageTimings, cancellation_output, text_bytes};
use crate::xsht::config::config_for_file;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xsh::diagnostic::{Diagnostic, DiagnosticRenderer, Label};
use xsh::execution::evaluator::{CheckedBodyContract, CheckedBodyContractError, checked_body_contracts};
use xsh::frontend::check::{
    BodyContractError, BodyContractOwner, CheckOptions, CheckOutput, CheckSession,
    CheckedCallableContract, CheckedCliEntryContract, CheckedFunctionKind,
    CliContractError, ContractComparisonError,
};
use xsh::frontend::load as loader;
use xsh::frontend::source::SourceMap;
use xsh::frontend::syntax::arena::{ArenaProgram, ArenaStmtKind};

enum DeclarationContract {
    Callable { contract: CheckedCallableContract, exported: bool },
    Cli(CheckedCliEntryContract),
}

type Contracts = BTreeMap<(PathBuf, String), DeclarationContract>;
type PublicTypeNames = BTreeSet<(PathBuf, String)>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum BodyOwner {
    Entry,
    Declaration(String),
}

impl BodyOwner {
    fn label(&self) -> &str {
        match self {
            Self::Entry => "<entry>",
            Self::Declaration(name) => name,
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct BodyKey {
    entry_path: PathBuf,
    source_path: PathBuf,
    module_key: Arc<str>,
    owner: BodyOwner,
}

impl BodyKey {
    fn new(module_key: &str, owner: BodyOwner, entry_path: &Path, original_root: &Path) -> Result<Self, String> {
        let entry_path = canonical(entry_path)?;
        if !entry_path.starts_with(original_root) {
            return Err(format!("{} must be inside {}", entry_path.display(), original_root.display()));
        }
        let physical = module_key.split('\0').next().expect("module key has a physical path");
        Ok(Self {
            entry_path,
            source_path: bounded_file(Path::new(physical), original_root)?,
            module_key: Arc::from(module_key),
            owner,
        })
    }
}

type BodyContracts = BTreeMap<BodyKey, CheckedBodyContract>;

struct CheckedProgram {
    interfaces: Contracts,
    public_types: PublicTypeNames,
    bodies: BodyContracts,
    body_sources: BTreeMap<(PathBuf, String), String>,
}


pub fn compare_paths_timed(
    original_root: &str,
    candidate_root: &str,
    paths: &[String],
    timings: &StageTimings,
) -> CliOutput {
    if let Some(output) = cancellation_output() {
        return output;
    }
    comparison_output(compare_paths(original_root, candidate_root, paths, timings))
}

fn comparison_output(result: Result<(usize, usize), String>) -> CliOutput {
    if let Some(output) = cancellation_output() {
        return output;
    }
    match result {
        Ok((callables, cli_entries)) => output(0, format!("xsht check interface qualification: {callables} callable, {cli_entries} CLI\n"), String::new()),
        Err(message) => output(2, String::new(), format!("xsht: interface qualification failed: {message}\n")),
    }
}

fn output(status: u8, stdout: String, stderr: String) -> CliOutput {
    CliOutput { status, stdout: text_bytes(stdout), stderr: text_bytes(stderr), trace_text: String::new(), syscall_summary: None }
}

fn check_cancellation() -> Result<(), String> {
    if xsh::process::cancellation_requested_signal().is_some() { Err("qualification cancelled".into()) } else { Ok(()) }
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize().map_err(|error| format!("{}: {error}", path.display()))
}

fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str().ok_or_else(|| format!("path is not valid UTF-8: {}", path.display()))
}

fn bounded_file(path: &Path, root: &Path) -> Result<PathBuf, String> {
    let path = canonical(path)?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(format!("{} must be a file inside {}", path.display(), root.display()));
    }
    Ok(path)
}

fn candidate_sources(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = BTreeSet::new();
    let mut directories = vec![root.to_path_buf()];
    let mut visited = BTreeSet::new();
    while let Some(directory) = directories.pop() {
        check_cancellation()?;
        let directory = canonical(&directory)?;
        if !directory.starts_with(root) {
            return Err(format!("source directory escapes candidate root: {}", directory.display()));
        }
        if !visited.insert(directory.clone()) { continue; }
        let mut entries = fs::read_dir(&directory).map_err(|error| format!("{}: {error}", directory.display()))?
            .map(|entry| entry.map(|entry| entry.path())).collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        entries.sort();
        for path in entries {
            check_cancellation()?;
            if matches!(path.file_name().and_then(|name| name.to_str()), Some(".git" | ".work" | "target" | "node_modules")) { continue; }
            let metadata = fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            if metadata.file_type().is_symlink() { continue; }
            if metadata.is_dir() { directories.push(path); }
            else if path.extension().is_some_and(|extension| extension == "xsh") {
                files.insert(bounded_file(&path, root)?);
            }
        }
    }
    Ok(files.into_iter().collect())
}

fn compare_paths(original_root: &str, candidate_root: &str, paths: &[String], timings: &StageTimings) -> Result<(usize, usize), String> {
    let original_root = canonical(Path::new(original_root))?;
    let candidate_root_spelling = std::path::absolute(candidate_root)
        .map_err(|error| format!("{candidate_root}: {error}"))?;
    let candidate_root = canonical(Path::new(candidate_root))?;
    if !original_root.is_dir() || !candidate_root.is_dir() {
        return Err("original and candidate roots must be directories".into());
    }
    if paths.is_empty() { return Err("candidate entry paths are required".into()); }
    let mut overrides = BTreeMap::new();
    for candidate in candidate_sources(&candidate_root)? {
        check_cancellation()?;
        let relative = candidate.strip_prefix(&candidate_root).expect("bounded candidate source");
        let original = bounded_file(&original_root.join(relative), &original_root)?;
        let bytes = fs::read(&candidate).map_err(|error| format!("{}: {error}", candidate.display()))?;
        if overrides.insert(original.clone(), bytes).is_some() {
            return Err(format!("multiple candidate sources map to {}", original.display()));
        }
    }
    let mut candidate_has_declarations = false;
    let mut callable_declarations = BTreeSet::new();
    let mut cli_declarations = BTreeSet::new();
    let mut original_bodies = BodyContracts::new();
    let mut candidate_bodies = BodyContracts::new();
    let mut original_body_sources = BTreeMap::new();
    let mut candidate_body_sources = BTreeMap::new();
    let mut expected_generalizations = BTreeSet::new();
    let mut entries = BTreeSet::new();
    let mut failures = Vec::new();
    for path in paths {
        check_cancellation()?;
        let selected = std::path::absolute(path).map_err(|error| format!("{path}: {error}"))?;
        let relative = selected.strip_prefix(&candidate_root_spelling)
            .or_else(|_| selected.strip_prefix(&candidate_root))
            .map_err(|_| format!("{} must be an entry inside {}", selected.display(), candidate_root.display()))?;
        let original = bounded_file(&original_root.join(relative), &original_root)?;
        let candidate = bounded_file(&selected, &candidate_root)?;
        if original.strip_prefix(&original_root).expect("bounded original entry")
            != candidate.strip_prefix(&candidate_root).expect("bounded candidate entry")
        {
            return Err(format!("{}: candidate entry resolution differs from the corresponding original entry", selected.display()));
        }
        if !entries.insert(original.clone()) { continue; }
        let config = config_for_file(path_text(&original)?)?;
        let old = check_contracts(&original, &original_root, &candidate_root, None, config.module_roots(), timings)?;
        let new = check_contracts(&original, &original_root, &candidate_root, Some(&overrides), config.module_roots(), timings)?;
        for (key, contract) in &old.interfaces {
            match contract {
                DeclarationContract::Callable { .. } => { callable_declarations.insert(key.clone()); }
                DeclarationContract::Cli(_) => { cli_declarations.insert(key.clone()); }
            }
        }
        candidate_has_declarations |= !new.interfaces.is_empty();
        compare_public_type_names(relative, &old.public_types, &new.public_types, &mut failures)?;
        compare_contracts(relative, &original, &old.interfaces, &new.interfaces, &mut expected_generalizations, &mut failures)?;
        merge_body_sources(&mut original_body_sources, old.body_sources);
        merge_body_sources(&mut candidate_body_sources, new.body_sources);
        merge_body_contracts(&mut original_bodies, old.bodies)?;
        merge_body_contracts(&mut candidate_bodies, new.bodies)?;
    }
    if (callable_declarations.is_empty() && cli_declarations.is_empty()) || !candidate_has_declarations {
        failures.push("selected programs must contain callable declarations on both sides".into());
    }
    if original_bodies.is_empty() || candidate_bodies.is_empty() {
        failures.push("selected programs must publish checked body contracts on both sides".into());
    }
    for (key, old) in &original_bodies {
        check_cancellation()?;
        match candidate_bodies.get(key) {
            None => failures.push(format!("entry {}: {}::{}: missing candidate checked body contract", key.entry_path.display(), key.source_path.display(), key.owner.label())),
            Some(new) if old.preserved_by(new) => {}
            Some(_) => failures.push(format!("entry {}: {}::{}: checked body contract mismatch [{}]",
                key.entry_path.display(), key.source_path.display(), key.owner.label(),
                body_classification(key, &expected_generalizations, &original_body_sources, &candidate_body_sources))),
        }
    }
    for key in candidate_bodies.keys() {
        if !original_bodies.contains_key(key) {
            failures.push(format!("entry {}: {}::{}: extra candidate checked body contract", key.entry_path.display(), key.source_path.display(), key.owner.label()));
        }
    }
    if failures.is_empty() {
        Ok((callable_declarations.len(), cli_declarations.len()))
    } else { Err(failures.join("\n")) }
}

fn checked_public_type_names(program: &ArenaProgram, checked: &CheckOutput, sources: &SourceMap, root: &Path) -> Result<PublicTypeNames, String> {
    program.symbol_owner().with_current(|| {
        let mut names = PublicTypeNames::new();
        let ranges = std::iter::once(program.statements).chain(program.modules.iter().filter(|module| !module.internal).map(|module| module.statements));
        for range in ranges {
            for statement in program.arena.stmt_ids(range) {
                check_cancellation()?;
                let ArenaStmtKind::Export(exported) = program.arena.stmt(statement).kind else { continue };
                let exported = program.arena.stmt(exported);
                let name = match exported.kind {
                    ArenaStmtKind::TypeDef(id) => {
                        let name = program.arena.type_def(id).name;
                        let declaration = checked.checked_declarations.types.get(&id).ok_or_else(|| format!("missing checked exported type {name}"))?;
                        if declaration.internal { continue; }
                        if declaration.name != name || declaration.info.is_none() { return Err(format!("exported type {name} has no matching checked definition")); }
                        declaration.name
                    }
                    ArenaStmtKind::ErrorDef(id) => {
                        let name = program.arena.error_def(id).name;
                        let declaration = checked.checked_declarations.errors.get(&id).ok_or_else(|| format!("missing checked exported error family {name}"))?;
                        if declaration.namespace.is_some_and(|namespace| program.is_internal_namespace(namespace)) { continue; }
                        if declaration.name != name { return Err(format!("exported error family {name} has no matching checked definition")); }
                        declaration.name
                    }
                    _ => continue,
                };
                let source = sources.get(exported.span.source_id).ok_or_else(|| "exported type has no source".to_owned())?;
                if loader::library_by_key(source.name()).is_some() { continue; }
                let path = bounded_file(Path::new(source.name()), root)?;
                let relative = path.strip_prefix(root).expect("bounded exported type source").to_path_buf();
                names.insert((relative, name.to_string()));
            }
        }
        Ok(names)
    })
}

fn compare_public_type_names(entry: &Path, original: &PublicTypeNames, candidate: &PublicTypeNames, failures: &mut Vec<String>) -> Result<(), String> {
    for (path, name) in original.difference(candidate) {
        check_cancellation()?;
        failures.push(format!("entry {}: {}: public type name contract mismatch: missing candidate exported type {name}", entry.display(), path.display()));
    }
    for (path, name) in candidate.difference(original) {
        check_cancellation()?;
        failures.push(format!("entry {}: {}: public type name contract mismatch: extra candidate exported type {name}", entry.display(), path.display()));
    }
    Ok(())
}

fn comparison_error(error: ContractComparisonError) -> &'static str {
    match error {
        ContractComparisonError::NonConcreteOriginal => "original contract is not concrete",
        ContractComparisonError::UnsupportedContract => "contract shape is unsupported",
        ContractComparisonError::CannotEstablishConstraints => "joint type constraints could not be established",
        ContractComparisonError::UnresolvedInstance => "generic instance remains unresolved",
    }
}

fn compare_contracts(
    entry: &Path,
    entry_path: &Path,
    original: &Contracts,
    candidate: &Contracts,
    expected_generalizations: &mut BTreeSet<(PathBuf, PathBuf, String)>,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    for ((path, name), old) in original {
        check_cancellation()?;
        let Some(new) = candidate.get(&(path.clone(), name.clone())) else {
            failures.push(format!("entry {}: {}::{name}: missing candidate declaration", entry.display(), path.display()));
            continue;
        };
        match (old, new) {
            (DeclarationContract::Callable { exported: old_exported, .. }, DeclarationContract::Callable { exported: new_exported, .. }) if old_exported != new_exported => {
                failures.push(format!("entry {}: {}::{name}: export visibility mismatch [interface-drift]", entry.display(), path.display()));
            }
            (DeclarationContract::Callable { contract: old, exported: old_exported }, DeclarationContract::Callable { contract: new, .. }) => {
                let comparison = if old.equivalent_to(new) { Ok(true) } else if old.is_generic() { Ok(false) } else { old.is_instance_of(new) };
                let expected = !*old_exported
                    && (!matches!(comparison, Ok(true)) || !old.is_generic() && new.is_generic())
                    && old.generalized_by(new).unwrap_or(false);
                if expected { expected_generalizations.insert((entry_path.to_path_buf(), path.clone(), name.clone())); }
                if matches!(comparison, Ok(true)) { continue; }
                let classification = if expected { "expected-private-generalization" } else { "interface-drift" };
                match comparison {
                    Ok(false) => failures.push(format!("entry {}: {}::{name}: contract mismatch [{classification}]\n  original: {old}\n  candidate: {new}", entry.display(), path.display())),
                    Err(error) => failures.push(format!("entry {}: {}::{name}: cannot establish interface compatibility: {} [{classification}]", entry.display(), path.display(), comparison_error(error))),
                    Ok(true) => {}
                }
            }
            (DeclarationContract::Cli(old), DeclarationContract::Cli(new)) if old.equivalent_to(new) => {}
            (DeclarationContract::Cli(_), DeclarationContract::Cli(_)) => failures.push(format!("entry {}: {}::{name}: CLI parsing contract or declared effect bound mismatch [interface-drift]", entry.display(), path.display())),
            _ => failures.push(format!("entry {}: {}::{name}: declaration kind mismatch [interface-drift]", entry.display(), path.display())),
        }
    }
    for (path, name) in candidate.keys() {
        check_cancellation()?;
        if !original.contains_key(&(path.clone(), name.clone())) {
            failures.push(format!("entry {}: {}::{name}: extra candidate declaration", entry.display(), path.display()));
        }
    }
    Ok(())
}

fn merge_body_sources(target: &mut BTreeMap<(PathBuf, String), String>, sources: BTreeMap<(PathBuf, String), String>) {
    let mut inconsistent = Vec::new();
    for (key, text) in sources {
        match target.get(&key) {
            Some(previous) if previous != &text => inconsistent.push(key),
            Some(_) => {}
            None => { target.insert(key, text); }
        }
    }
    for key in inconsistent { target.remove(&key); }
}

fn body_classification(
    key: &BodyKey,
    expected_generalizations: &BTreeSet<(PathBuf, PathBuf, String)>,
    original_sources: &BTreeMap<(PathBuf, String), String>,
    candidate_sources: &BTreeMap<(PathBuf, String), String>,
) -> &'static str {
    let BodyOwner::Declaration(name) = &key.owner else { return "checked-body-drift"; };
    let declaration = (key.source_path.clone(), name.clone());
    if expected_generalizations.contains(&(key.entry_path.clone(), key.source_path.clone(), name.clone()))
        && original_sources.get(&declaration).is_some_and(|body| candidate_sources.get(&declaration) == Some(body))
    { "expected-private-generalization" } else { "checked-body-drift" }
}

fn merge_body_contracts(target: &mut BodyContracts, bodies: BodyContracts) -> Result<(), String> {
    for (key, body) in bodies {
        check_cancellation()?;
        if let Some(previous) = target.get(&key) {
            if !previous.preserved_by(&body) || !body.preserved_by(previous) {
                return Err(format!("entry {}: {}::{}: inconsistent checked body contract across entry programs", key.entry_path.display(), key.source_path.display(), key.owner.label()));
            }
        } else { target.insert(key, body); }
    }
    Ok(())
}

fn body_contract_error(error: CheckedBodyContractError, sources: &SourceMap) -> String {
    let (span, message) = match error {
        CheckedBodyContractError::Preparation(diagnostic) => return DiagnosticRenderer::new().render(&[diagnostic], sources),
        CheckedBodyContractError::Semantic(error) => match error {
            BodyContractError::MissingSource(source) => return format!("cannot capture checked body contract: missing source {source:?}"),
            BodyContractError::UnmappedFact(span) => (span, "checked fact has no canonical body site"),
            BodyContractError::DuplicateOwner(span) => (span, "body owner is duplicated"),
            BodyContractError::MissingReceiver(span) => (span, "selected operation has no checked receiver"),
            BodyContractError::MissingEffectFact(span) => (span, "body has no checked effect fact"),
            BodyContractError::UnsupportedSelection(span) => (span, "checked selection cannot be compared"),
            BodyContractError::AmbiguousSite(span) => (span, "checked fact has an ambiguous body site"),
        },
    };
    DiagnosticRenderer::new().render(&[
        Diagnostic::error("cannot capture checked body contract").with_label(Label::primary(span, message)),
    ], sources)
}

fn validate_candidate_imports(
    program: &ArenaProgram,
    sources: &SourceMap,
    original_root: &Path,
    candidate_root: &Path,
    module_roots: &[PathBuf],
) -> Result<(), String> {
    let candidate_module_roots = module_roots.iter().map(|root| {
        root.strip_prefix(original_root).map(|relative| candidate_root.join(relative)).unwrap_or_else(|_| root.clone())
    }).collect::<Vec<_>>();
    let ranges = std::iter::once(program.statements)
        .chain(program.modules.iter().filter(|module| !module.internal).map(|module| module.statements));
    program.symbol_owner().with_current(|| {
        for range in ranges {
            for statement in program.arena.stmt_ids(range) {
                check_cancellation()?;
                let statement = program.arena.stmt(statement);
                let ArenaStmtKind::Use(import) = statement.kind else { continue; };
                let import = program.arena.use_stmt(import);
                let Some(expected) = &import.resolved else { continue; };
                if loader::library_by_key(expected.split('\0').next().unwrap_or(expected)).is_some() { continue; }
                let importer = sources.get(statement.span.source_id).expect("loaded import source exists");
                let relative = Path::new(importer.name()).strip_prefix(original_root)
                    .map_err(|_| format!("importer is outside original root: {}", importer.name()))?;
                let candidate_importer = candidate_root.join(relative);
                let path = program.arena.names(import.path).collect::<Vec<_>>();
                let label = path.iter().map(|name| name.as_str().to_string()).collect::<Vec<_>>().join(".");
                let mismatch = || format!("{}: candidate import resolution differs for {label}", importer.name());
                let expected = bounded_file(Path::new(expected.as_ref()), original_root)?;
                match loader::resolve_user_module(&candidate_importer, &path, &candidate_module_roots)? {
                    loader::UserModuleResolution::Found { path, .. } => {
                        let candidate = bounded_file(&path, candidate_root)?;
                        let relative = candidate.strip_prefix(candidate_root).expect("bounded candidate import");
                        let mapped = bounded_file(&original_root.join(relative), original_root)?;
                        if mapped != expected { return Err(mismatch()); }
                    }
                    loader::UserModuleResolution::Standard
                    | loader::UserModuleResolution::Library(_)
                    | loader::UserModuleResolution::Missing(_) => return Err(mismatch()),
                }
            }
        }
        Ok(())
    })
}

fn check_contracts(
    entry: &Path,
    original_root: &Path,
    candidate_root: &Path,
    overrides: Option<&BTreeMap<PathBuf, Vec<u8>>>,
    module_roots: Vec<PathBuf>,
    timings: &StageTimings,
) -> Result<CheckedProgram, String> {
    check_cancellation()?;
    let file = path_text(entry)?;
    let bytes = match overrides {
        Some(overrides) => overrides.get(entry).cloned().ok_or_else(|| format!("missing candidate source for {}", entry.display()))?,
        None => fs::read(entry).map_err(|error| format!("{}: {error}", entry.display()))?,
    };
    let source_overrides = overrides.into_iter().flat_map(|overrides| overrides.iter())
        .map(|(path, bytes)| Ok((path_text(path)?.to_owned(), bytes.clone())))
        .collect::<Result<Vec<_>, String>>()?;
    let (sources, parsed) = timings.time(Stage::Load, || loader::parse_load_entry_source_arena_only_with_overrides(
        file, loader::entry_source_from_bytes(file, bytes), module_roots.clone(), loader::StdlibLinkage::Prepare, source_overrides,
        || xsh::process::cancellation_requested_signal().is_some(),
    )).map_err(|loader::LoadCancelled| "qualification cancelled during source loading".to_owned())?;
    check_cancellation()?;
    if !parsed.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&parsed.diagnostics, &sources));
    }
    for module in parsed.arena.modules.iter().filter(|module| !module.internal) {
        let physical = module.key.split('\0').next().unwrap_or(&module.key);
        if loader::library_by_key(physical).is_some() { continue; }
        let path = bounded_file(Path::new(physical), original_root)?;
        if overrides.is_some_and(|overrides| !overrides.contains_key(&path)) {
            return Err(format!("missing candidate source for {}", path.display()));
        }
    }
    if overrides.is_some() {
        validate_candidate_imports(&parsed.arena, &sources, original_root, candidate_root, &module_roots)?;
    }
    let source_id = sources.files().first().expect("entry source exists").id();
    let arena = Arc::new(parsed.arena);
    let sources = Arc::new(sources);
    let session = CheckSession::new(Arc::clone(&arena), Arc::clone(&sources));
    let view = session.view_for_root(arena.statements, source_id);
    let checked = timings.time(Stage::Check, || session.check_view(&view, CheckOptions::for_check_cli()));
    check_cancellation()?;
    if !checked.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&checked.diagnostics, &sources));
    }
    let public_types = checked_public_type_names(&arena, &checked, &sources, original_root)?;
    let mut contracts = Contracts::new();
    let cli_contracts = checked.checked_declarations.cli_entry_contracts(&arena, &sources).map_err(|error| {
        match error {
            CliContractError::MissingSource(span) => format!("missing source for checked CLI declaration at {span:?}"),
            CliContractError::InvalidSourceSpan(span) => format!("invalid source span for checked CLI declaration at {span:?}"),
        }
    })?;
    for contract in cli_contracts {
        let path = bounded_file(Path::new(contract.source_name()), original_root)?;
        let name = arena.symbol_owner().with_current(|| contract.name().as_str().to_string());
        if contracts.insert((path.clone(), name.clone()), DeclarationContract::Cli(contract)).is_some() {
            return Err(format!("{}::{name}: ambiguous declaration key", path.display()));
        }
    }
    let mut body_sources = BTreeMap::new();
    for (&definition, declaration) in checked.checked_declarations.functions.iter().filter(|(_, declaration)| !declaration.internal) {
        let source = sources.get(declaration.body.source_id).expect("checked declaration source exists");
        if loader::library_by_key(source.name()).is_some() { continue; }
        let path = bounded_file(Path::new(source.name()), original_root)?;
        let name = arena.symbol_owner().with_current(|| declaration.name.as_str().to_string());
        let body_text = source.text().get(declaration.body.start()..declaration.body.end()).unwrap_or_default().to_owned();
        body_sources.insert((path.clone(), name.clone()), body_text);
        if declaration.kind == CheckedFunctionKind::CliMain {
            if !contracts.contains_key(&(path.clone(), name.clone())) {
                return Err(format!("{}::{name}: missing checked CLI parsing contract", path.display()));
            }
            continue;
        }
        let contract = checked.callable_declaration_contract(definition)
            .ok_or_else(|| format!("{}::{name}: unsupported declaration contract", path.display()))?;
        if contracts.insert((path.clone(), name.clone()), DeclarationContract::Callable { contract, exported: declaration.is_exported() }).is_some() {
            return Err(format!("{}::{name}: ambiguous declaration key", path.display()));
        }
    }
    let captured = timings.time(Stage::Lower, || checked_body_contracts(checked, &arena, &sources, source_id))
        .map_err(|error| body_contract_error(error, &sources))?;
    check_cancellation()?;
    let mut bodies = BodyContracts::new();
    for body in captured {
        check_cancellation()?;
        let owner = arena.symbol_owner().with_current(|| match body.owner() {
            BodyContractOwner::Entry => BodyOwner::Entry,
            BodyContractOwner::Declaration(name) => BodyOwner::Declaration(name.as_str().to_string()),
        });
        if loader::library_by_key(body.source_name().split('\0').next().unwrap_or_default()).is_some() { continue; }
        let key = BodyKey::new(body.source_name(), owner, entry, original_root)?;
        if bodies.contains_key(&key) {
            return Err(format!("entry {}: {}::{}: ambiguous checked body owner", key.entry_path.display(), key.source_path.display(), key.owner.label()));
        }
        bodies.insert(key, body);
    }
    Ok(CheckedProgram { interfaces: contracts, public_types, bodies, body_sources })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_interfaces_are_compared_within_each_entry_context() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let original_model = "##! Nominal timestamp values.\n\
## A timestamp with whole seconds.\n\
export type Instant = {seconds: Int}\n\
## Return the input timestamp.\n\
export pure identity(value: Instant) -> Instant { value }\n\
## Accept a timestamp.\n\
export pure accepts(value: Instant) -> Bool { true }\n";
        let original_main = "use model\npure keep(value: model.Instant) -> model.Instant { model.identity(value) }\n";
        let write_sources = |directory: &Path, model: &str, main: &str| {
            fs::write(directory.join("model.xsh"), model).unwrap();
            fs::write(directory.join("main.xsh"), main).unwrap();
        };
        let qualify = |old: &Path, new: &Path, selected: &[&str]| {
            let paths = selected.iter().map(|entry| new.join(entry).to_str().unwrap().to_owned()).collect::<Vec<_>>();
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &paths, &StageTimings::start())
        };
        write_sources(&original, original_model, original_main);
        assert_eq!(qualify(&original, &original, &["main.xsh", "model.xsh"]), Ok((3, 0)));
        assert_eq!(qualify(&original, &original, &["model.xsh", "main.xsh", "main.xsh"]), Ok((3, 0)));
        write_sources(&original, original_model, &format!("use stdlib.git\n{original_main}proc top() -> Result[Str, Error] {{ git.text(p\".\", [\"version\"]) }}\n"));
        assert_eq!(qualify(&original, &original, &["main.xsh", "model.xsh"]), Ok((4, 0)));
        write_sources(&original, original_model, original_main);

        let cases = [
            (
                "removed public type name",
                original_model.replace("Instant", "Timestamp"),
                original_main.replace("model.Instant", "model.Timestamp"),
                "contract mismatch",
            ),
            (
                "callable return",
                original_model.replace(
                    "identity(value: Instant) -> Instant { value }",
                    "identity(value: Instant) -> Int { value.seconds }",
                ),
                "use model\npure keep(value: model.Instant) -> Int { model.identity(value) }\n".to_owned(),
                "contract mismatch",
            ),
            (
                "checked body",
                original_model.replace(
                    "identity(value: Instant) -> Instant { value }",
                    "identity(value: Instant) -> Instant { Instant(seconds: value.seconds) }",
                ),
                original_main.to_owned(),
                "checked body contract mismatch",
            ),
            (
                "callable domain",
                original_model.replace(
                    "accepts(value: Instant) -> Bool",
                    "accepts(value: Str) -> Bool",
                ),
                original_main.to_owned(),
                "contract mismatch",
            ),
        ];
        for (changed_fact, model, main, diagnostic) in cases {
            write_sources(&candidate, &model, &main);
            assert_eq!(qualify(&candidate, &candidate, &["main.xsh", "model.xsh"]), Ok((3, 0)), "candidate {changed_fact}");
            let error = qualify(&original, &candidate, &["main.xsh", "model.xsh"]).expect_err(changed_fact);
            assert!(error.contains(diagnostic), "{changed_fact}: {error}");
        }
    }

    #[test]
    fn paired_qualification_preserves_checked_public_type_names() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let model = r#"##! Public types.
type Hidden = {seconds: Int}
## Public number.
export type Public = Int
## Generic wrapper.
export type Box[T] = {value: T}
## Public choices.
export enum Choice { First, Second }
## Public failure.
export error Failure = Broken(message: Str)
## Public service.
export type Service = module { export pure read() -> Int }
## Return the value.
export pure identity(value: Hidden) -> Hidden { value }
"#;
        let main = "use model\npure keep(value: Int) -> Int { value }\n";
        let write = |directory: &Path, model: &str| {
            fs::write(directory.join("model.xsh"), model).unwrap();
            fs::write(directory.join("main.xsh"), main).unwrap();
        };
        let qualify = |old: &Path, new: &Path| {
            let paths = [new.join("main.xsh"), new.join("model.xsh")].map(|path| path.to_str().unwrap().to_owned());
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &paths, &StageTimings::start())
        };
        write(&original, model);
        write(&candidate, model);
        assert_eq!(qualify(&original, &candidate), Ok((2, 0)));
        let renamed_private = model.replace("Hidden", "PrivateHelper").replace("Box[T] = {value: T}", "Box[Item] = {value: Item}");
        write(&candidate, &renamed_private);
        assert_eq!(qualify(&original, &candidate), Ok((2, 0)));
        for (changed, model, expected) in [
            ("removed alias", model.replace("## Public number.\nexport type Public = Int\n", ""), "missing candidate exported type Public"),
            ("renamed alias", model.replace("export type Public = Int", "export type Renamed = Int"), "missing candidate exported type Public"),
            ("private alias", model.replace("## Public number.\nexport type Public = Int", "type Public = Int"), "missing candidate exported type Public"),
            ("renamed record", model.replace("export type Box[T]", "export type Container[T]"), "missing candidate exported type Box"),
            ("renamed enum", model.replace("export enum Choice", "export enum OtherChoice"), "missing candidate exported type Choice"),
            ("private error family", model.replace("## Public failure.\nexport error Failure", "error Failure"), "missing candidate exported type Failure"),
            ("private module contract", model.replace("## Public service.\nexport type Service", "type Service"), "missing candidate exported type Service"),
            ("added alias", format!("{model}## Added public text.\nexport type Added = Str\n"), "extra candidate exported type Added"),
        ] {
            write(&candidate, &model);
            assert_eq!(qualify(&candidate, &candidate), Ok((2, 0)), "{changed}");
            let error = qualify(&original, &candidate).expect_err(changed);
            assert!(error.contains(expected), "{changed}: {error}");
        }
    }

    #[test]
    fn paired_qualification_preserves_nominal_domains_with_unchanged_public_names() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let original_model = "##! Public choices.\n## Public choice.\nexport enum Choice { First, Second }\n## Return the choice.\nexport pure identity(value: Choice) -> Choice { value }\n";
        let candidate_model = "##! Public choices.\nenum HiddenChoice { First, Second }\n## Public choice.\nexport type Choice = HiddenChoice\n## Return the choice.\nexport pure identity(value: Choice) -> Choice { value }\n";
        for (directory, model) in [(&original, original_model), (&candidate, candidate_model)] {
            fs::write(directory.join("model.xsh"), model).unwrap();
        }
        let paths = [candidate.join("model.xsh").to_str().unwrap().to_owned()];
        assert_eq!(compare_paths(candidate.to_str().unwrap(), candidate.to_str().unwrap(), &paths, &StageTimings::start()), Ok((1, 0)));
        let error = compare_paths(original.to_str().unwrap(), candidate.to_str().unwrap(), &paths, &StageTimings::start()).unwrap_err();
        assert!(error.contains("contract mismatch"), "{error}");
    }

    #[test]
    fn public_type_availability_requires_checked_declaration_facts() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let root_path = canonical(root.path()).unwrap();
        let file = root_path.join("model.xsh");
        let source = "##! Public names.\n## Public number.\nexport type Public = Int\n## Public failure.\nexport error Failure = Broken(message: Str)\n";
        fs::write(&file, source).unwrap();
        let file = file.to_str().unwrap();
        let (sources, parsed) = loader::parse_load_entry_source_arena_only(file, loader::entry_source_from_text(file, source.to_owned()), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = sources.files().first().unwrap().id();
        let arena = Arc::new(parsed.arena);
        let sources = Arc::new(sources);
        let session = CheckSession::new(Arc::clone(&arena), Arc::clone(&sources));
        let checked = session.check_view(&session.view_for_root(arena.statements, source_id), CheckOptions::for_check_cli());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(checked_public_type_names(&arena, &checked, &sources, &root_path).unwrap().len(), 2);
        let mut missing = checked.clone();
        missing.checked_declarations.types.clear();
        assert!(checked_public_type_names(&arena, &missing, &sources, &root_path).is_err());
        let mut unresolved = checked.clone();
        for declaration in unresolved.checked_declarations.types.values_mut() { declaration.info = None; }
        assert!(checked_public_type_names(&arena, &unresolved, &sources, &root_path).is_err());
        let mut missing = checked;
        missing.checked_declarations.errors.clear();
        assert!(checked_public_type_names(&arena, &missing, &sources, &root_path).is_err());
    }

    #[test]
    fn paired_qualification_accepts_an_unchanged_returned_generic_callable() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let model = "##! Generic callable factory.\n\
## Provides a generic identity callable.\n\
export pure identity(value) { value }\n\
## Returns the identity callable.\n\
export pure get_identity() { let forwarded = identity; forwarded }\n";
        let main = "use model\nlet identity = model.get_identity()\nlet number: Int = identity(42)\nlet text: Str = identity(\"demo\")\nlet boolean: Bool = identity(false)\n";
        for directory in [&original, &candidate] {
            fs::write(directory.join("model.xsh"), model).unwrap();
            fs::write(directory.join("main.xsh"), main).unwrap();
        }
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };

        assert_eq!(qualify(&original, &original), Ok((2, 0)));
        assert_eq!(qualify(&original, &candidate), Ok((2, 0)));
    }

    #[test]
    fn paired_qualification_rejects_a_changed_returned_callable_target() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let original_model = "##! Generic callable factory.\n\
## Provides a generic identity callable.\n\
export pure identity(value) { value }\n\
## Returns the identity callable.\n\
export pure get_identity() { let forwarded = identity; forwarded }\n";
        let candidate_model = original_model.replace(
            "export pure identity(value) { value }",
            "export pure identity(value: Int) -> Int { value }",
        );
        let main = "use model\nlet identity = model.get_identity()\n";
        for (directory, model) in [(&original, original_model), (&candidate, candidate_model.as_str())] {
            fs::write(directory.join("model.xsh"), model).unwrap();
            fs::write(directory.join("main.xsh"), main).unwrap();
        }
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };

        assert_eq!(qualify(&candidate, &candidate), Ok((2, 0)));
        let error = qualify(&original, &candidate).unwrap_err();
        assert!(error.contains("model.xsh::get_identity"), "{error}");
        assert!(error.contains("contract mismatch"), "{error}");
        assert!(error.contains("pure(value: T0) -> T0"), "{error}");
        assert!(error.contains("pure(value: Int) -> Int"), "{error}");
    }

    #[test]
    fn paired_qualification_preserves_actual_checked_bodies() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let source = "pure copy(value: Int) -> Int { let copied: Int = value; copied }\n\
proc bounded(value: Int) [] -> Int { let checked: UInt = value; checked }\n\
pure aggregate(items: List[Int]) -> Int { items |> count() }\n\
proc observe() [time] -> Int { let _ = time.now(); 1 }\n";
        let safe = source.replace("let copied: Int = value", "let copied = value");
        fs::write(original.join("main.xsh"), source).unwrap();
        fs::write(candidate.join("main.xsh"), &safe).unwrap();
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };
        assert_eq!(qualify(&original, &original), Ok((4, 0)));
        assert_eq!(qualify(&candidate, &candidate), Ok((4, 0)));
        assert_eq!(qualify(&original, &candidate), Ok((4, 0)));
        for (mutated, owner) in [
            (safe.replace("let checked: UInt = value", "let checked = value"), "bounded"),
            (safe.replace("items |> count()", "items |> sum()"), "aggregate"),
            (safe.replace("let _ = time.now(); 1", "1"), "observe"),
        ] {
            fs::write(candidate.join("main.xsh"), mutated).unwrap();
            assert_eq!(qualify(&candidate, &candidate), Ok((4, 0)));
            let diagnostic = qualify(&original, &candidate).unwrap_err();
            assert!(diagnostic.contains("checked body contract mismatch"), "{diagnostic}");
            assert!(diagnostic.contains(&format!("main.xsh::{owner}")), "{diagnostic}");
        }
    }

    #[test]
    fn paired_qualification_preserves_known_collect_list_initializer_types() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let source = "pure keep(values: List[Str]) -> List[Str] { let kept: List[Str] = collect { for item in values { yield item } }; kept }\nassert keep([\"a\", \"b\"]) == [\"a\", \"b\"]\n";
        fs::write(original.join("main.xsh"), source).unwrap();
        fs::write(candidate.join("main.xsh"), source.replace("let kept: List[Str]", "let kept")).unwrap();
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };
        assert_eq!(qualify(&original, &original), Ok((1, 0)));
        assert_eq!(qualify(&candidate, &candidate), Ok((1, 0)));
        assert_eq!(qualify(&original, &candidate), Ok((1, 0)));
    }

    #[test]
    fn paired_qualification_checks_generic_operators_at_independent_instances() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let new = "pure keep(value) { value == value }\n";
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };
        for old in [
            "pure keep(value: Int) -> Bool { value == value }\n",
            "pure keep(value: Str) -> Bool { value == value }\n",
        ] {
            fs::write(original.join("main.xsh"), old).unwrap();
            fs::write(candidate.join("main.xsh"), new).unwrap();
            assert_eq!(qualify(&original, &original), Ok((1, 0)));
            assert_eq!(qualify(&candidate, &candidate), Ok((1, 0)));
            assert_eq!(qualify(&original, &candidate), Ok((1, 0)));
        }
    }

    #[test]
    fn paired_qualification_rejects_changed_folded_operations_under_containers() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        fs::create_dir_all(&original).unwrap();
        fs::create_dir_all(&candidate).unwrap();
        let qualify = |old: &Path, new: &Path| {
            let entries = [new.join("main.xsh").to_str().unwrap().to_owned()];
            compare_paths(old.to_str().unwrap(), new.to_str().unwrap(), &entries, &StageTimings::start())
        };
        let cases = [
            (
                "const values: List[Bool] = [1 == 1, 2 == 3]\npure keep(value: Int) -> Int { value }\n",
                "const values: List[Bool] = [1 <= 1, 2 == 3]\npure keep(value: Int) -> Int { value }\n",
                "operator",
            ),
            (
                "type Snapshot = {checks: List[Bool]}\nconst snapshot: Snapshot = {checks: [1 == 1]}\npure keep(value: Int) -> Int { value }\n",
                "type Snapshot = {checks: List[Bool]}\nconst snapshot: Snapshot = {checks: [1KiB == 1KiB]}\npure keep(value: Int) -> Int { value }\n",
                "operand domain",
            ),
            (
                "const snapshot = {values: [1s / 1s]}\npure keep(value: Int) -> Int { value }\n",
                "const snapshot = {values: [1s / 1]}\npure keep(value: Int) -> Int { value }\n",
                "operand domain and folded result type",
            ),
        ];
        for (old, new, changed_fact) in cases {
            fs::write(original.join("main.xsh"), old).unwrap();
            fs::write(candidate.join("main.xsh"), new).unwrap();
            assert_eq!(qualify(&original, &original), Ok((1, 0)), "original {changed_fact}");
            assert_eq!(qualify(&candidate, &candidate), Ok((1, 0)), "candidate {changed_fact}");
            let diagnostic = qualify(&original, &candidate).unwrap_err();
            assert!(diagnostic.contains("checked body contract mismatch"), "{changed_fact}: {diagnostic}");
            assert!(diagnostic.contains("main.xsh::<entry>"), "{changed_fact}: {diagnostic}");
        }

        fs::write(original.join("main.xsh"), cases[0].0).unwrap();
        fs::write(candidate.join("main.xsh"), "const values: List[Bool] = [1 == true]\npure keep(value: Int) -> Int { value }\n").unwrap();
        let invalid_candidate = qualify(&candidate, &candidate).unwrap_err();
        assert!(!invalid_candidate.contains("checked body contract mismatch"), "{invalid_candidate}");
        assert!(invalid_candidate.contains("err[check.const]"), "{invalid_candidate}");
    }

    #[test]
    fn public_cli_body_contracts_preserve_emitted_header_gates() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let entry = root.path().join("main.xsh");
        let capture = |source: &str| {
            fs::write(&entry, source).unwrap();
            let file = entry.to_str().unwrap();
            let input = loader::entry_source_from_bytes(file, fs::read(&entry).unwrap());
            let source_id = input.source_id;
            let (sources, parsed) = loader::parse_load_entry_source_arena_only(file, input, Vec::new());
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let program = Arc::new(parsed.arena);
            let sources = Arc::new(sources);
            let session = CheckSession::new(Arc::clone(&program), Arc::clone(&sources));
            let view = session.view_for_root(program.statements, source_id);
            let checked = session.check_view(&view, CheckOptions::for_check_cli());
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let contracts = checked_body_contracts(checked, &program, &sources, source_id)
                .unwrap_or_else(|error| panic!("cannot capture CLI body {source:?}: {error:?}"));
            program.symbol_owner().with_current(|| contracts.into_iter().map(|body| {
                let owner = match body.owner() {
                    BodyContractOwner::Entry => BodyOwner::Entry,
                    BodyContractOwner::Declaration(name) => BodyOwner::Declaration(name.as_str().to_string()),
                };
                ((body.source_name().to_owned(), owner), body)
            }).collect::<BTreeMap<_, _>>())
        };
        let original = capture("cli main build(value: Str) [] {}\n");
        let candidate = capture("cli main build(value: Int) [] {}\n");
        assert!(!original.is_empty());
        assert_eq!(original.keys().collect::<Vec<_>>(), candidate.keys().collect::<Vec<_>>());
        assert!(original.values().all(|body| body.preserved_by(body)));
        assert!(candidate.values().all(|body| body.preserved_by(body)));
        assert!(!original.iter().all(|(owner, body)| body.preserved_by(&candidate[owner])));
    }

    #[test]
    fn checked_body_keys_preserve_loaded_module_resolution_contexts() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let common = root.path().join("common");
        let first = root.path().join("first");
        let second = root.path().join("second");
        for directory in [&common, &first, &second] { fs::create_dir_all(directory).unwrap(); }
        let original_root = root.path().canonicalize().unwrap();
        let shared = common.join("shared.xsh");
        fs::write(&shared, "use nested\n").unwrap();
        fs::write(first.join("nested.xsh"), "export const value = 1\n").unwrap();
        fs::write(second.join("nested.xsh"), "export const value = 2\n").unwrap();
        let inputs = [
            ("one.xsh", vec![common.clone(), first.clone()]),
            ("two.xsh", vec![common.clone(), first]),
            ("three.xsh", vec![common, second]),
        ].into_iter().map(|(name, module_roots)| loader::ArenaEntryInput {
            path: None,
            file: root.path().join(name).to_str().unwrap().into(),
            bytes: b"use shared\n".to_vec(), module_roots,
        }).collect();
        let loaded = loader::parse_load_entries_shared_arena_only(inputs);
        assert!(loaded.entries.iter().all(|entry| entry.diagnostics.is_empty()));
        let physical_key = loader::module_key(&shared);
        let keys = loaded.program.modules.iter()
            .filter(|module| module.key.split('\0').next() == Some(physical_key.as_str()))
            .map(|module| BodyKey::new(&module.key, BodyOwner::Entry, root.path(), &original_root).unwrap())
            .collect::<BTreeSet<_>>();
        assert_eq!(keys.len(), 2);
        assert!(keys.iter().all(|key| key.source_path == shared.canonicalize().unwrap()));
        assert!(keys.iter().any(|key| key.module_key.contains('\0')));
    }

    #[test]
    fn qualification_cancellation_overrides_success() {
        const CHILD: &str = "XSHT_TEST_INTERFACE_CANCELLATION_CHILD";
        if std::env::var_os(CHILD).is_some() {
            xsh::process::clear_cancellation_request();
            let _signals = xsh::process::install_cancellation_signal_handlers().unwrap();
            assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
            let output = comparison_output(Ok((1, 0)));
            assert_eq!(output.status, 130);
            assert!(output.stdout.is_empty());
            assert!(String::from_utf8_lossy(&output.stderr).contains("interrupted by SIGINT"));
            return;
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "xsht::cli::check::compare::tests::qualification_cancellation_overrides_success", "--nocapture"])
            .env(CHILD, "1").output().expect("run isolated cancellation state test");
        assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stderr));
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
    }
}
