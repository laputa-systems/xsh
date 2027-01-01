use crate::xsht::cli::check::load_workspace_inputs;
use crate::xsht::cli::{
    CliOutput, ConfigCache, DiscoveryFor, discover_scripts, load_config, text_bytes,
};
use crate::xsht::config::config_for_file;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xsh::api::{MethodReceiver, ModuleFnSig, api_spec};
use xsh::diagnostic::Diagnostic;
use xsh::execution::evaluator::Evaluator;
use xsh::frontend::check::{CheckOptions, CheckOutput, Checker, Type};
use xsh::frontend::load as loader;
use xsh::frontend::source::{SourceId, SourceMap};
use xsh::frontend::symbols::{Name, Symbol};
use xsh::frontend::syntax::arena::{
    ArenaAssignTargetKind, ArenaChild, ArenaCommand, ArenaExprKind, ArenaPatternKind, ArenaProgram,
    ArenaRange, ArenaStmtKind, ArenaTypeDefBody, ArenaTypeExprTag, BlockId, ExprId, PatternId,
    StmtId, SugarForm, SugarView, TypeExprId,
};
use xsh::frontend::syntax::node::{BinaryOp, Effect};
use xsh_registry::reference::language_references;
use xsh_registry::signature::{method_api_id, module_api_id, receiver_name};

pub fn surface_command(root: Option<&str>, files: &[String]) -> CliOutput {
    match surface_rows(root, files) {
        Ok(rows) => CliOutput {
            status: 0,
            stdout: text_bytes(encode_rows(&rows)),
            stderr: Vec::new(),
            trace_text: String::new(),
            syscall_summary: None,
        },
        Err(message) => CliOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xsht surface: {message}\n")),
            trace_text: String::new(),
            syscall_summary: None,
        },
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SurfaceDiagnostic {
    code: String,
    severity: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ApiEntry {
    id: String,
    kind: &'static str,
    count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LanguageEntry {
    id: String,
    kind: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SurfaceRow {
    file: String,
    status: &'static str,
    diagnostics: Vec<SurfaceDiagnostic>,
    imports: Vec<String>,
    deps: Vec<String>,
    api: Vec<ApiEntry>,
    language: Vec<LanguageEntry>,
    effects: Vec<String>,
    type_forms: Vec<String>,
}

impl SurfaceRow {
    fn to_json(&self) -> String {
        let mut out = String::from("{");
        push_json_string_field(&mut out, "file", &self.file, true);
        push_json_string_field(&mut out, "status", self.status, true);
        out.push_str("\"diagnostics\":[");
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('{');
            push_json_string_field(&mut out, "code", &diagnostic.code, true);
            push_json_string_field(&mut out, "severity", &diagnostic.severity, false);
            out.push('}');
        }
        out.push_str("],");
        push_string_array(&mut out, "imports", &self.imports, true);
        push_string_array(&mut out, "deps", &self.deps, true);
        out.push_str("\"api\":[");
        for (index, entry) in self.api.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('{');
            push_json_string_field(&mut out, "id", &entry.id, true);
            push_json_string_field(&mut out, "kind", entry.kind, true);
            out.push_str(&format!("\"count\":{}", entry.count));
            out.push('}');
        }
        out.push_str("],");
        out.push_str("\"language\":[");
        for (index, entry) in self.language.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('{');
            push_json_string_field(&mut out, "id", &entry.id, true);
            push_json_string_field(&mut out, "kind", entry.kind, false);
            out.push('}');
        }
        out.push_str("],");
        push_string_array(&mut out, "effects", &self.effects, true);
        push_string_array(&mut out, "type_forms", &self.type_forms, false);
        out.push('}');
        out
    }
}

fn encode_rows(rows: &[SurfaceRow]) -> String {
    let mut output = String::new();
    for row in rows {
        output.push_str(&row.to_json());
        output.push('\n');
    }
    output
}

fn push_json_string_field(out: &mut String, key: &str, value: &str, trailing_comma: bool) {
    push_json_string(out, key);
    out.push(':');
    push_json_string(out, value);
    if trailing_comma {
        out.push(',');
    }
}

fn push_string_array(out: &mut String, key: &str, values: &[String], trailing_comma: bool) {
    push_json_string(out, key);
    out.push_str(":[");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_json_string(out, value);
    }
    out.push(']');
    if trailing_comma {
        out.push(',');
    }
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character.is_control() => {
                out.push_str(&format!("\\u{:04x}", character as u32))
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

struct Catalog {
    api_ids: BTreeSet<String>,
    modules: BTreeSet<String>,
    method_receivers: BTreeMap<String, BTreeSet<String>>,
    methods_by_name: BTreeMap<String, BTreeSet<String>>,
    module_function_effects: BTreeMap<String, BTreeSet<String>>,
    method_effects: BTreeMap<String, BTreeSet<String>>,
    signature_module_calls: BTreeMap<usize, (String, String)>,
    records: BTreeSet<String>,
    enums: BTreeSet<String>,
    errors: BTreeSet<String>,
    language_refs: BTreeSet<String>,
}

impl Catalog {
    fn new() -> Self {
        let spec = api_spec();
        let mut catalog = Self {
            api_ids: BTreeSet::new(),
            modules: BTreeSet::new(),
            method_receivers: BTreeMap::new(),
            methods_by_name: BTreeMap::new(),
            module_function_effects: BTreeMap::new(),
            method_effects: BTreeMap::new(),
            signature_module_calls: BTreeMap::new(),
            records: BTreeSet::new(),
            enums: BTreeSet::new(),
            errors: BTreeSet::new(),
            language_refs: BTreeSet::new(),
        };
        for (module, signature) in spec.module_entries() {
            catalog.modules.insert(module.to_string());
            catalog.api_ids.insert(format!("module.{module}"));
            for function in &signature.functions {
                let id = module_api_id(module, function.name);
                catalog.api_ids.insert(id.clone());
                let mut effects = BTreeSet::new();
                for overload in &function.overloads {
                    for effect in overload.effects {
                        effects.insert(effect.as_str().to_string());
                    }
                    catalog.signature_module_calls.insert(
                        overload as *const ModuleFnSig as usize,
                        (module.to_string(), function.name.to_string()),
                    );
                }
                catalog.module_function_effects.insert(id, effects);
            }
        }
        for (receiver, methods) in spec.method_entries() {
            let receiver_name = receiver_name(receiver).to_string();
            for method in methods {
                let id = method_api_id(receiver, method.name);
                catalog.api_ids.insert(id.clone());
                catalog
                    .method_receivers
                    .entry(receiver_name.clone())
                    .or_default()
                    .insert(method.name.to_string());
                catalog
                    .methods_by_name
                    .entry(method.name.to_string())
                    .or_default()
                    .insert(id.clone());
                let mut effects = BTreeSet::new();
                for overload in &method.overloads {
                    for effect in overload.sig.effects {
                        effects.insert(effect.as_str().to_string());
                    }
                }
                catalog.method_effects.insert(id, effects);
            }
        }
        for name in xsh::frontend::check::record_schemas().keys() {
            catalog.records.insert(name.to_string());
            catalog.api_ids.insert(format!("record.{name}"));
        }
        for entry in xsh_registry::enums::builtin_enums() {
            catalog.enums.insert(entry.name.to_string());
            catalog.api_ids.insert(format!("enum.{}", entry.name));
        }
        for family in xsh_registry::errors::builtin_error_families() {
            catalog.errors.insert(family.name.to_string());
            catalog.api_ids.insert(format!("error.{}", family.name));
        }
        for reference in language_references() {
            catalog.language_refs.insert(reference.id.clone());
            catalog.api_ids.insert(format!("language.{}", reference.id));
        }
        catalog
    }
}

fn surface_rows(root: Option<&str>, files: &[String]) -> Result<Vec<SurfaceRow>, String> {
    let cwd_config = load_config()?;
    let config_cache = ConfigCache::default();
    let mut paths: Vec<String> = Vec::new();
    if let Some(root) = root {
        if !Path::new(root).is_dir() {
            return Err(format!("`xsht surface --root` expects a directory, not '{root}'"));
        }
        let discovered = discover_scripts(
            &[root.to_string()],
            &cwd_config,
            &config_cache,
            DiscoveryFor::Scripts,
        )?;
        for path in discovered {
            let file = path.to_string_lossy().into_owned();
            if !paths.contains(&file) {
                paths.push(file);
            }
        }
    } else {
        for file in files {
            if Path::new(file).is_dir() {
                let discovered =
                    discover_scripts(std::slice::from_ref(file), &cwd_config, &config_cache, DiscoveryFor::Scripts)?;
                for path in discovered {
                    let discovered_file = path.to_string_lossy().into_owned();
                    if !paths.contains(&discovered_file) {
                        paths.push(discovered_file);
                    }
                }
            } else if !paths.contains(file) {
                paths.push(file.clone());
            }
        }
    }

    struct Prepared {
        file: String,
        module_roots: Vec<PathBuf>,
        bytes: Option<Vec<u8>>,
    }
    let mut prepared = Vec::with_capacity(paths.len());
    for file in paths {
        let config = config_for_file(&file)?;
        let bytes = fs::read(&file).ok();
        prepared.push(Prepared {
            file,
            module_roots: config.module_roots(),
            bytes,
        });
    }

    let mut inputs = Vec::new();
    for item in &prepared {
        if let Some(bytes) = &item.bytes {
            inputs.push(loader::ArenaEntryInput {
                path: Some(PathBuf::from(&item.file)),
                file: item.file.clone(),
                bytes: bytes.clone(),
                module_roots: item.module_roots.clone(),
            });
        }
    }
    let workspace = load_workspace_inputs(inputs);
    let catalog = Catalog::new();
    let mut rows = Vec::with_capacity(prepared.len());
    for item in &prepared {
        if item.bytes.is_none() {
            rows.push(SurfaceRow {
                file: item.file.clone(),
                status: "parse_error",
                diagnostics: vec![SurfaceDiagnostic {
                    code: "io.read-error".to_string(),
                    severity: "error".to_string(),
                }],
                imports: Vec::new(),
                deps: Vec::new(),
                api: Vec::new(),
                language: Vec::new(),
                effects: Vec::new(),
                type_forms: Vec::new(),
            });
            continue;
        }
        let workspace = workspace
            .as_ref()
            .expect("readable inputs build a shared workspace");
        let entry = workspace
            .entries
            .get(&item.file)
            .expect("every readable input has an entry");
        let (imports, deps) = import_closure(
            &item.file,
            entry.statements,
            workspace.program.as_ref(),
            workspace.sources.as_ref(),
        );
        if !entry.diagnostics.is_empty() {
            let diagnostics = diagnostic_rows(&entry.diagnostics, &workspace.sources);
            let facts = Extractor::extract(
                workspace.program.as_ref(),
                entry.source_id,
                entry.statements,
                None,
                &catalog,
            );
            rows.push(row_from(
                &item.file,
                "parse_error",
                diagnostics,
                imports,
                deps,
                facts,
            ));
            continue;
        }
        let view = workspace
            .session
            .view_for_root(entry.statements, entry.source_id);
        let mut checked = workspace
            .session
            .check_view(&view, CheckOptions::for_check_cli());
        workspace.session.release_root_record(entry.source_id);
        checked.diagnostics.extend(view.program().symbol_owner().with_current(|| {
            Checker::check_public_module_docs_for(view.program(), view.root_statements())
        }));
        if !checked.diagnostics.is_empty() {
            loader::offer_missing_imports(
                &mut checked.diagnostics,
                &workspace.sources,
                &item.module_roots,
            );
        }
        let facts = Extractor::extract(
            workspace.program.as_ref(),
            entry.source_id,
            entry.statements,
            Some(&checked),
            &catalog,
        );
        if !checked.diagnostics.is_empty() {
            let diagnostics = diagnostic_rows(&checked.diagnostics, &workspace.sources);
            rows.push(row_from(
                &item.file,
                "check_error",
                diagnostics,
                imports,
                deps,
                facts,
            ));
            continue;
        }
        let lowering = Evaluator::compact_lowerability_diagnostics_with_view(
            &view,
            entry.source_id,
            Arc::clone(&workspace.sources),
            checked,
            workspace.units.as_ref(),
            Vec::new(),
            xsh::execution::script::script_command_name(&item.file),
        );
        if lowering.is_empty() {
            rows.push(row_from(&item.file, "ok", Vec::new(), imports, deps, facts));
        } else {
            let diagnostics = diagnostic_rows(&lowering, &workspace.sources);
            rows.push(row_from(
                &item.file,
                "check_error",
                diagnostics,
                imports,
                deps,
                facts,
            ));
        }
    }
    Ok(rows)
}

fn row_from(
    file: &str,
    status: &'static str,
    diagnostics: Vec<SurfaceDiagnostic>,
    imports: Vec<String>,
    deps: Vec<String>,
    facts: Facts,
) -> SurfaceRow {
    SurfaceRow {
        file: file.to_string(),
        status,
        diagnostics,
        imports,
        deps,
        api: facts
            .api
            .into_iter()
            .map(|(id, entry)| ApiEntry {
                id,
                kind: entry.kind,
                count: entry.count,
            })
            .collect(),
        language: facts
            .language
            .into_iter()
            .map(|(id, kind)| LanguageEntry { id, kind })
            .collect(),
        effects: facts.effects.into_iter().collect(),
        type_forms: facts.type_forms.into_iter().collect(),
    }
}

fn diagnostic_rows(diagnostics: &[Diagnostic], sources: &SourceMap) -> Vec<SurfaceDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let machine = diagnostic.to_machine(sources);
            SurfaceDiagnostic {
                code: machine
                    .code
                    .unwrap_or_else(|| "diagnostic.uncoded".to_string()),
                severity: machine.severity,
            }
        })
        .collect()
}

pub(crate) fn import_closure(
    entry_file: &str,
    entry_statements: ArenaRange,
    program: &ArenaProgram,
    sources: &SourceMap,
) -> (Vec<String>, Vec<String>) {
    let cwd = std::env::current_dir().ok();
    let entry_normalized = normalize_import_path(entry_file, cwd.as_deref());
    let mut direct_keys = Vec::new();
    let mut pending = Vec::new();
    for statement in program.arena.stmt_ids(entry_statements) {
        if let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement)
            && let Some(key) = program.arena.use_stmt(use_id).resolved.as_ref()
        {
            direct_keys.push(key.to_string());
            pending.push(key.to_string());
        }
    }
    let mut direct = BTreeSet::new();
    let mut all = BTreeSet::new();
    let mut visited = BTreeSet::new();
    while let Some(key) = pending.pop() {
        if !visited.insert(key.clone()) {
            continue;
        }
        for module in program
            .modules
            .iter()
            .filter(|module| module.key.as_str() == key.as_str())
        {
            if module.internal {
                continue;
            }
            if let Some(source) = sources.get(module.source_id) {
                let name = source.name();
                if name.starts_with('<') {
                    continue;
                }
                let normalized = normalize_import_path(name, cwd.as_deref());
                let same_entry =
                    normalized == entry_normalized || same_file(name, entry_file, cwd.as_deref());
                if !same_entry {
                    all.insert(normalized.clone());
                    if direct_keys.iter().any(|direct_key| direct_key == &key) {
                        direct.insert(normalized);
                    }
                }
            }
            for statement in program.module_statements(module) {
                if let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement)
                    && let Some(next) = program.arena.use_stmt(use_id).resolved.as_ref()
                {
                    pending.push(next.to_string());
                }
            }
        }
    }
    (direct.into_iter().collect(), all.into_iter().collect())
}

fn same_file(left: &str, right: &str, cwd: Option<&Path>) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => {
            let left = Path::new(left);
            let right = Path::new(right);
            let left = if left.is_absolute() { lexical_normalize(left) } else { cwd.map_or_else(|| lexical_normalize(left), |cwd| lexical_normalize(&cwd.join(left))) };
            let right = if right.is_absolute() { lexical_normalize(right) } else { cwd.map_or_else(|| lexical_normalize(right), |cwd| lexical_normalize(&cwd.join(right))) };
            left == right
        }
    }
}

fn normalize_import_path(name: &str, cwd: Option<&Path>) -> String {
    let path = Path::new(name);
    let cwd_normalized = cwd.map(lexical_normalize);
    let absolute = if path.is_absolute() {
        lexical_normalize(path)
    } else if let Some(cwd) = &cwd_normalized {
        lexical_normalize(&cwd.join(path))
    } else {
        return lexical_normalize(path).to_string_lossy().into_owned();
    };
    if let Some(cwd) = &cwd_normalized
        && let Ok(relative) = absolute.strip_prefix(cwd)
        && !relative.as_os_str().is_empty()
    {
        return relative.to_string_lossy().into_owned();
    }
    absolute.to_string_lossy().into_owned()
}

pub(crate) fn lexical_normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() && !normalized.has_root() {
                    normalized.push("..");
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

struct ApiUse {
    kind: &'static str,
    count: usize,
}

#[derive(Default)]
struct Facts {
    api: BTreeMap<String, ApiUse>,
    language: BTreeMap<String, &'static str>,
    effects: BTreeSet<String>,
    type_forms: BTreeSet<String>,
}

impl Facts {
    fn add_api(&mut self, id: String, kind: &'static str) {
        let entry = self.api.entry(id).or_insert(ApiUse { kind, count: 0 });
        entry.count += 1;
    }

    fn construct(&mut self, tag: &str) {
        self.language
            .insert(format!("language.{tag}"), "construct");
    }
}

#[derive(Clone)]
enum ModuleRef {
    Standard(String),
    User,
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
enum TypeName {
    Plain(String),
    Qualified(String, String),
}

struct Extractor<'a> {
    program: &'a ArenaProgram,
    catalog: &'a Catalog,
    checked: Option<&'a CheckOutput>,
    entry_source_id: SourceId,
    module_refs: BTreeMap<String, ModuleRef>,
    declared_records: BTreeSet<String>,
    declared_enums: BTreeSet<String>,
    declared_errors: BTreeSet<String>,
    declared_aliases: BTreeSet<String>,
    type_refs: Vec<TypeName>,
    facts: Facts,
}

impl<'a> Extractor<'a> {
    fn extract(
        program: &'a ArenaProgram,
        entry_source_id: SourceId,
        statements: ArenaRange,
        checked: Option<&'a CheckOutput>,
        catalog: &'a Catalog,
    ) -> Facts {
        let mut extractor = Self {
            program,
            catalog,
            checked,
            entry_source_id,
            module_refs: BTreeMap::new(),
            declared_records: BTreeSet::new(),
            declared_enums: BTreeSet::new(),
            declared_errors: BTreeSet::new(),
            declared_aliases: BTreeSet::new(),
            type_refs: Vec::new(),
            facts: Facts::default(),
        };
        extractor.collect_module_refs(statements);
        for statement in program.arena.stmt_ids(statements) {
            extractor.visit_stmt(statement);
        }
        if let Some(checked) = checked {
            extractor.collect_checked(checked);
        }
        extractor.finish()
    }

    fn collect_module_refs(&mut self, statements: ArenaRange) {
        let program = self.program;
        let mut pending: Vec<StmtId> = program.arena.stmt_ids(statements).collect();
        while let Some(statement) = pending.pop() {
            match program.arena.stmt_kind(statement) {
                ArenaStmtKind::Use(use_id) => {
                    let use_stmt = program.arena.use_stmt(use_id);
                    let path: Vec<Name> = program.arena.names(use_stmt.path).collect();
                    let Some(&last) = path.last() else {
                        continue;
                    };
                    let bind = use_stmt.alias.unwrap_or(last);
                    let bind = name_string(bind);
                    let module = if path.len() == 1 {
                        let path_name = name_string(last);
                        if self.catalog.modules.contains(&path_name) {
                            ModuleRef::Standard(path_name)
                        } else {
                            ModuleRef::User
                        }
                    } else {
                        ModuleRef::User
                    };
                    self.module_refs.insert(bind, module);
                }
                ArenaStmtKind::Export(inner) => pending.push(inner),
                _ => {}
            }
        }
    }

    fn collect_checked(&mut self, checked: &CheckOutput) {
        for (span, call) in &checked.api_calls {
            if span.source_id != self.entry_source_id || call.receiver.is_some() {
                continue;
            }
            if let Some((module, function)) =
                self.catalog.signature_module_calls.get(&(call.sig as *const ModuleFnSig as usize))
            {
                self.add_module_function_call(module, function);
            }
        }
        for (span, (module, function)) in &checked.standard_call_spans {
            if span.source_id != self.entry_source_id || checked.api_calls.contains_key(span) {
                continue;
            }
            self.add_module_function_call(module, function);
        }
        for (span, ty) in &checked.expr_types {
            if span.source_id != self.entry_source_id {
                continue;
            }
            insert_type_forms(ty, &mut self.facts.type_forms);
        }
    }

    fn finish(mut self) -> Facts {
        let catalog = self.catalog;
        let type_refs = std::mem::take(&mut self.type_refs);
        for reference in type_refs {
            match reference {
                TypeName::Plain(name) => {
                    if catalog.records.contains(&name) {
                        self.facts.type_forms.insert("record".to_string());
                        self.add_api(format!("record.{name}"), "record");
                    } else if catalog.enums.contains(&name) {
                        self.facts.type_forms.insert("enum".to_string());
                        self.add_api(format!("enum.{name}"), "enum");
                    } else if catalog.errors.contains(&name) {
                        self.facts.type_forms.insert("error".to_string());
                        self.add_api(format!("error.{name}"), "error");
                    } else if self.declared_records.contains(&name) {
                        self.facts.type_forms.insert("record".to_string());
                    } else if self.declared_enums.contains(&name) {
                        self.facts.type_forms.insert("enum".to_string());
                    } else if self.declared_errors.contains(&name) {
                        self.facts.type_forms.insert("error".to_string());
                    } else if self.declared_aliases.contains(&name) {
                        self.facts.type_forms.insert("alias".to_string());
                    } else {
                        let ty = Type::from_name(&name);
                        if !matches!(ty, Type::Unknown | Type::Invalid) {
                            insert_type_forms(&ty, &mut self.facts.type_forms);
                        }
                    }
                }
                TypeName::Qualified(namespace, member) => {
                    let full = format!("{namespace}.{member}");
                    if catalog.enums.contains(&full) {
                        self.facts.type_forms.insert("enum".to_string());
                        self.add_api(format!("enum.{full}"), "enum");
                    } else if catalog.records.contains(&full) {
                        self.facts.type_forms.insert("record".to_string());
                        self.add_api(format!("record.{full}"), "record");
                    } else if catalog.errors.contains(&full) {
                        self.facts.type_forms.insert("error".to_string());
                        self.add_api(format!("error.{full}"), "error");
                    } else if self.declared_records.contains(&full) {
                        self.facts.type_forms.insert("record".to_string());
                    } else if self.declared_enums.contains(&full) {
                        self.facts.type_forms.insert("enum".to_string());
                    } else if self.declared_errors.contains(&full) {
                        self.facts.type_forms.insert("error".to_string());
                    }
                }
            }
        }
        let effects: Vec<String> = self.facts.effects.iter().cloned().collect();
        for effect in effects {
            let reference = format!("effect.{effect}");
            if catalog.language_refs.contains(&reference) {
                self.add_api(format!("language.{reference}"), "language");
                self.facts
                    .language
                    .insert(format!("language.{reference}"), "effect");
            } else {
                self.facts
                    .language
                    .insert(format!("language.effect.{effect}"), "effect");
            }
        }
        self.facts
    }

    fn construct(&mut self, tag: &str) {
        self.facts.construct(tag);
    }

    fn add_api(&mut self, id: String, kind: &'static str) {
        if self.catalog.api_ids.contains(&id) {
            self.facts.add_api(id, kind);
        }
    }

    fn add_language_reference(&mut self, reference: &str) {
        if self.catalog.language_refs.contains(reference) {
            self.add_api(format!("language.{reference}"), "language");
        }
    }

    fn add_module_function_call(&mut self, module: &str, function: &str) {
        let id = module_api_id(module, function);
        if !self.catalog.api_ids.contains(&id) {
            return;
        }
        self.add_api(id.clone(), "module_function");
        self.add_api(format!("module.{module}"), "module");
        if let Some(effects) = self.catalog.module_function_effects.get(&id).cloned() {
            self.facts.effects.extend(effects);
        }
    }

    fn add_method_call(&mut self, id: String) {
        if !self.catalog.api_ids.contains(&id) {
            return;
        }
        self.add_api(id.clone(), "method");
        if let Some(effects) = self.catalog.method_effects.get(&id).cloned() {
            self.facts.effects.extend(effects);
        }
        self.construct("expr.method-call");
    }

    fn has_method(&self, receiver: &str, method: &str) -> bool {
        self.catalog
            .method_receivers
            .get(receiver)
            .is_some_and(|methods| methods.contains(method))
    }

    fn method_id(&self, receiver: MethodReceiver, method: &str) -> Option<String> {
        if !self.has_method(receiver_name(receiver), method) {
            return None;
        }
        let id = method_api_id(receiver, method);
        self.catalog.api_ids.contains(&id).then_some(id)
    }

    fn unique_method_id(&self, method: &str) -> Option<String> {
        let ids = self.catalog.methods_by_name.get(method)?;
        if ids.len() == 1 {
            ids.iter().next().cloned()
        } else {
            None
        }
    }

    fn receiver_for_method(&self, ty: &Type, method: &str) -> Option<MethodReceiver> {
        match ty {
            Type::Validated(validated) => {
                if let Some(receiver) = validated.validation().method_receiver()
                    && self.has_method(receiver_name(receiver), method)
                {
                    return Some(receiver);
                }
                self.receiver_for_method(validated.base(), method)
            }
            _ => {
                let receiver = receiver_for_type(ty)?;
                self.has_method(receiver_name(receiver), method)
                    .then_some(receiver)
            }
        }
    }

    fn resolve_method_call(&mut self, base: ExprId, method: &str) {
        let base_span = self.program.arena.expr_span(base);
        let typed = self
            .checked
            .and_then(|checked| checked.expr_types.get(&base_span));
        let id = match typed {
            Some(ty) if !matches!(ty, Type::Unknown | Type::Invalid | Type::Any) => self
                .receiver_for_method(ty, method)
                .and_then(|receiver| self.method_id(receiver, method)),
            _ => self.unique_method_id(method),
        };
        if let Some(id) = id {
            self.add_method_call(id);
        }
    }

    fn visit_call(&mut self, callee: ExprId) {
        let ArenaExprKind::Field { base, name } = self.program.arena.expr_kind(callee) else {
            return;
        };
        let method = name_string(name);
        let base_ident = match self.program.arena.expr_kind(base) {
            ArenaExprKind::Ident(ident) => Some(name_string(ident)),
            _ => None,
        };
        let mut resolved = None;
        if let Some(ident) = base_ident.as_deref() {
            if let Some(reference) = self.module_refs.get(ident) {
                resolved = Some(reference.clone());
            } else if self.catalog.modules.contains(ident) {
                resolved = Some(ModuleRef::Standard(ident.to_string()));
            }
        }
        match resolved {
            Some(ModuleRef::Standard(module)) => {
                self.construct("expr.module-call");
                if self.checked.is_none() {
                    self.add_module_function_call(&module, &method);
                }
            }
            Some(ModuleRef::User) => {
                self.construct("expr.module-call");
            }
            None => self.resolve_method_call(base, &method),
        }
    }

    fn collect_effect_range(&mut self, range: ArenaRange) {
        let effects: Vec<Effect> = self.program.arena.effects(range).collect();
        for effect in effects {
            self.facts.effects.insert(effect.as_str().to_string());
            self.construct("decl.effect-clause");
        }
    }

    fn visit_child(&mut self, child: ArenaChild) {
        match child {
            ArenaChild::Stmt(statement) => self.visit_stmt(statement),
            ArenaChild::Expr(expr) => self.visit_expr(expr),
            ArenaChild::Pattern(pattern) => self.visit_pattern(pattern),
            ArenaChild::Block(block) => self.visit_block(block),
            ArenaChild::BindingTarget(_) => {}
            ArenaChild::AssignTarget(target) => self.visit_assign_target(target),
            ArenaChild::TypeExpr(ty) => self.visit_type_expr(ty),
        }
    }

    fn visit_stmt(&mut self, statement: StmtId) {
        let program = self.program;
        match program.arena.stmt_kind(statement) {
            ArenaStmtKind::Use(_) => {
                self.construct("decl.use");
                return;
            }
            ArenaStmtKind::Export(inner) => {
                self.construct("decl.export");
                self.visit_stmt(inner);
                return;
            }
            ArenaStmtKind::TypeDef(id) => {
                let def = program.arena.type_def(id);
                let name = name_string(def.name);
                match &def.body {
                    ArenaTypeDefBody::Alias(_) => {
                        self.declared_aliases.insert(name);
                        self.construct("decl.type");
                    }
                    ArenaTypeDefBody::RecordSchema(_) => {
                        self.declared_records.insert(name);
                        self.construct("decl.record");
                        self.add_language_reference("core.records");
                    }
                    ArenaTypeDefBody::ModuleContract { entries, .. } => {
                        self.declared_aliases.insert(name);
                        self.construct("decl.module");
                        let entries = *entries;
                        let contract_effects: Vec<ArenaRange> = program
                            .arena
                            .module_contract_entries(entries)
                            .iter()
                            .filter_map(|entry| match &entry.kind {
                                xsh::frontend::syntax::arena::ArenaModuleContractEntryKind::Proc {
                                    effects: Some(effects),
                                    ..
                                } => Some(*effects),
                                _ => None,
                            })
                            .collect();
                        for effects in contract_effects {
                            self.collect_effect_range(effects);
                        }
                    }
                    ArenaTypeDefBody::TagUnion(_) => {
                        self.declared_enums.insert(name);
                        self.construct("decl.enum");
                        self.add_language_reference("core.enums");
                    }
                }
            }
            ArenaStmtKind::ErrorDef(id) => {
                let def = program.arena.error_def(id);
                self.declared_errors.insert(name_string(def.name));
                self.construct("decl.error");
                for variant in program.arena.error_variants(def.variants) {
                    for facet in program.arena.names(variant.facets) {
                        self.add_language_reference(&format!("facet.{}", name_string(facet)));
                    }
                }
            }
            ArenaStmtKind::ProcDef(id) => self.visit_function(id, "decl.proc", Some("core.procs")),
            ArenaStmtKind::PureDef(id) => {
                self.visit_function(id, "decl.pure", Some("core.pure-functions"))
            }
            ArenaStmtKind::StreamDef(id) => {
                self.visit_function(id, "decl.stream", Some("core.streams"))
            }
            ArenaStmtKind::CliMain(id) => {
                self.visit_function(id, "decl.cli-main", Some("core.cli-main"))
            }
            ArenaStmtKind::Const { .. } => {
                self.construct("decl.const");
                self.add_language_reference("core.constants");
            }
            ArenaStmtKind::Let { .. } => self.construct("decl.let"),
            ArenaStmtKind::Var { .. } => self.construct("decl.var"),
            ArenaStmtKind::Assign { .. } => self.construct("stmt.assign"),
            ArenaStmtKind::SignalHook(id) => {
                self.construct("decl.signal-hook");
                let effects = program.arena.signal_hook(id).effects;
                self.collect_effect_range(effects);
            }
            ArenaStmtKind::Return(_) => self.construct("control.return"),
            ArenaStmtKind::Yield(_) => self.construct("control.yield"),
            ArenaStmtKind::YieldDelegate(_) => self.construct("control.yield-delegate"),
            ArenaStmtKind::Defer(..) => {
                self.construct("stmt.defer");
                self.add_language_reference("core.defer");
            }
            ArenaStmtKind::If { .. } => self.construct("control.if"),
            ArenaStmtKind::While { .. } => self.construct("control.while"),
            ArenaStmtKind::For { .. } => self.construct("control.for"),
            ArenaStmtKind::Loop { .. } => self.construct("control.loop"),
            ArenaStmtKind::Guard { .. } => self.construct("control.guard"),
            ArenaStmtKind::Sugar { form, .. } => match form {
                SugarForm::When => {
                    self.construct("sugar.when");
                    self.add_language_reference("core.guarded-control");
                }
                SugarForm::Unless => {
                    self.construct("sugar.unless");
                    self.add_language_reference("core.guarded-control");
                }
                SugarForm::Guard => {
                    self.construct("sugar.guard");
                    self.add_language_reference("core.guarded-control");
                }
                SugarForm::Fail => {
                    self.construct("sugar.fail");
                    self.add_language_reference("core.fail");
                }
                SugarForm::Atomically => self.construct("sugar.atomically"),
                SugarForm::ForIndex => self.construct("sugar.for-index"),
                SugarForm::WaitUntil => self.construct("sugar.wait-until"),
            },
            ArenaStmtKind::Assert { .. } => {
                self.construct("stmt.assert");
                self.add_language_reference("core.assert");
            }
            ArenaStmtKind::Break { .. } => self.construct("control.break"),
            ArenaStmtKind::Continue => self.construct("control.continue"),
            ArenaStmtKind::Exit(_) => {
                self.construct("control.exit");
                self.add_language_reference("core.exit");
            }
            ArenaStmtKind::Match { .. } => self.construct("control.match"),
            ArenaStmtKind::Command(command) => {
                match &program.arena.command_stmt(command).command {
                    ArenaCommand::Run(_) => {
                        self.construct("expr.run");
                        self.add_language_reference("core.run");
                        self.facts.effects.insert("process".to_string());
                    }
                    ArenaCommand::Proc { .. } | ArenaCommand::Core { .. } => {
                        self.construct("stmt.command");
                    }
                }
            }
            ArenaStmtKind::TailBareIdent(_) => {}
            ArenaStmtKind::Expr(expr) => {
                self.visit_expr(expr);
                return;
            }
        }
        let program = self.program;
        program
            .arena
            .for_each_stmt_child(statement, SugarView::Core, |child| self.visit_child(child));
    }

    fn visit_function(
        &mut self,
        id: xsh::frontend::syntax::arena::FunctionDefId,
        tag: &str,
        reference: Option<&str>,
    ) {
        let def = self.program.arena.function_def(id);
        let test_declaration = def.test_declaration;
        let effects = def.effects;
        if test_declaration {
            self.construct("decl.test");
            self.add_language_reference("core.native-tests");
        } else {
            self.construct(tag);
            if let Some(reference) = reference {
                self.add_language_reference(reference);
            }
        }
        if let Some(effects) = effects {
            self.collect_effect_range(effects);
        }
    }

    fn visit_block(&mut self, block: BlockId) {
        let program = self.program;
        if !program.arena.block(block).params.is_empty() {
            self.construct("expr.lambda");
            self.add_language_reference("core.block-parameters");
        }
        if let Some(bound) = program.arena.block_effect_bound(block) {
            let effects = bound.effects;
            self.collect_effect_range(effects);
            self.construct("control.without");
        }
        program
            .arena
            .for_each_block_child(block, |child| self.visit_child(child));
    }

    fn visit_assign_target(&mut self, target: xsh::frontend::syntax::arena::AssignTargetId) {
        let program = self.program;
        if let ArenaAssignTargetKind::Env(_) = program.arena.assign_target(target).kind {
            self.construct("expr.env-assign");
            self.facts.effects.insert("env".to_string());
        }
        program
            .arena
            .for_each_assign_target_child(target, |child| self.visit_child(child));
    }

    fn visit_pattern(&mut self, pattern: PatternId) {
        let kind = self.program.arena.pattern(pattern).kind.clone();
        match &kind {
            ArenaPatternKind::ErrorVariant { family, .. } => {
                let family = name_string(*family);
                if !family.is_empty() && self.catalog.errors.contains(&family) {
                    self.facts.type_forms.insert("error".to_string());
                    self.add_api(format!("error.{family}"), "error");
                }
            }
            ArenaPatternKind::Facet(name) => {
                self.construct("expr.facet-pattern");
                self.add_language_reference(&format!("facet.{}", name_string(*name)));
            }
            ArenaPatternKind::Constructor { .. } => self.construct("pattern.constructor"),
            _ => {}
        }
        let program = self.program;
        program
            .arena
            .for_each_pattern_child(pattern, |child| self.visit_child(child));
    }

    fn visit_type_expr(&mut self, id: TypeExprId) {
        let program = self.program;
        let tag = program.arena.type_expr_tags[id.index()];
        let data = program.arena.type_expr_data[id.index()];
        match tag {
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                self.type_refs
                    .push(TypeName::Plain(name_string(name)));
            }
            ArenaTypeExprTag::Qualified => {
                let namespace = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                self.type_refs.push(TypeName::Qualified(
                    name_string(namespace),
                    name_string(name),
                ));
            }
            ArenaTypeExprTag::Applied => {
                self.facts.type_forms.insert("Applied".to_string());
            }
            ArenaTypeExprTag::List => {
                self.facts.type_forms.insert("List".to_string());
            }
            ArenaTypeExprTag::Map => {
                self.facts.type_forms.insert("Map".to_string());
            }
            ArenaTypeExprTag::Stream => {
                self.facts.type_forms.insert("Stream".to_string());
            }
            ArenaTypeExprTag::Module => {
                self.facts.type_forms.insert("Module".to_string());
            }
            ArenaTypeExprTag::Result => {
                self.facts.type_forms.insert("Result".to_string());
            }
            ArenaTypeExprTag::Optional => {
                self.facts.type_forms.insert("Optional".to_string());
            }
            ArenaTypeExprTag::Union => {
                self.facts.type_forms.insert("Union".to_string());
            }
            ArenaTypeExprTag::Callable => {
                self.facts.type_forms.insert("Callable".to_string());
                if let Some(effects) = program.arena.callable_type_expr(id).effects {
                    self.collect_effect_range(effects);
                }
            }
            ArenaTypeExprTag::NonEmpty => {
                self.facts.type_forms.insert("NonEmpty".to_string());
            }
            ArenaTypeExprTag::Set => {
                self.facts.type_forms.insert("Set".to_string());
            }
        }
        program
            .arena
            .for_each_type_expr_child(id, |child| self.visit_child(child));
    }

    fn visit_stream_stages(&mut self, stages: ArenaRange) {
        let program = self.program;
        let references: Vec<String> = program
            .arena
            .stream_stages(stages)
            .iter()
            .map(|stage| format!("stream.{}", stage.kind.as_str().replace('.', "-")))
            .collect();
        for reference in references {
            self.add_language_reference(&reference);
        }
    }

    fn visit_expr(&mut self, expr: ExprId) {
        let kind = self.program.arena.expr_kind(expr);
        match kind {
            ArenaExprKind::Null
            | ArenaExprKind::Bool(_)
            | ArenaExprKind::Int(_)
            | ArenaExprKind::Float(_)
            | ArenaExprKind::Duration(_)
            | ArenaExprKind::Str(_)
            | ArenaExprKind::Ident(_)
            | ArenaExprKind::Item => {}
            ArenaExprKind::PathStr(_) => {
                self.construct("expr.path-literal");
                self.add_language_reference("core.path-literals");
            }
            ArenaExprKind::GlobStr(_) => {
                self.construct("expr.glob-literal");
                self.add_language_reference("core.glob-literals");
            }
            ArenaExprKind::FmtString(_) => self.construct("expr.fmt-string"),
            ArenaExprKind::PathFmtString(_) => {
                self.construct("expr.path-fmt-string");
                self.add_language_reference("core.path-literals");
            }
            ArenaExprKind::Bytes(_) => self.construct("expr.bytes-literal"),
            ArenaExprKind::Regex(_) => {
                self.construct("expr.regex");
                self.add_language_reference("core.regex-literals");
            }
            ArenaExprKind::List(_) => self.construct("expr.list-literal"),
            ArenaExprKind::ListComp { .. } => {
                self.construct("expr.comprehension.list");
                self.add_language_reference("core.comprehensions");
            }
            ArenaExprKind::MapComp { .. } => {
                self.construct("expr.comprehension.map");
                self.add_language_reference("core.comprehensions");
            }
            ArenaExprKind::Record(_) => self.construct("expr.record-literal"),
            ArenaExprKind::If { .. } => self.construct("control.if"),
            ArenaExprKind::Match { .. } => {
                self.construct("control.match");
                self.construct("expr.match");
            }
            ArenaExprKind::PatternTest { .. } => {
                self.construct("expr.pattern-test");
                self.add_language_reference("core.pattern-tests");
            }
            ArenaExprKind::PatternCondition { .. } => {
                self.construct("expr.pattern-condition");
                self.add_language_reference("core.pattern-conditionals");
            }
            ArenaExprKind::Unary { .. } => self.construct("expr.unary"),
            ArenaExprKind::Binary { op, .. } => match op {
                BinaryOp::ResultFallback => {
                    self.construct("expr.fallback");
                    self.add_language_reference("core.fallback");
                }
                BinaryOp::In | BinaryOp::NotIn => {
                    self.construct("expr.membership");
                    self.add_language_reference("core.membership");
                }
                _ => self.construct("expr.binary"),
            },
            ArenaExprKind::Call { callee, .. } => {
                self.construct("expr.call");
                self.visit_call(callee);
            }
            ArenaExprKind::ValuePipelineCall { .. } => {
                self.construct("expr.pipe");
                self.add_language_reference("core.value-pipelines");
            }
            ArenaExprKind::Field { .. } | ArenaExprKind::NullSafeField { .. } => {}
            ArenaExprKind::Index { .. } => self.construct("expr.index"),
            ArenaExprKind::Slice { .. } => {
                self.construct("expr.slice");
                self.add_language_reference("core.slicing");
            }
            ArenaExprKind::EnvString(_) => {
                self.construct("expr.env-string");
                self.facts.effects.insert("env".to_string());
            }
            ArenaExprKind::EnvPathList => {
                self.construct("expr.env-path-list");
                self.facts.effects.insert("env".to_string());
            }
            ArenaExprKind::Pipeline { .. } => {
                self.construct("expr.pipe");
                self.add_language_reference("core.value-pipelines");
            }
            ArenaExprKind::StructuredPipeline { stages, .. } => {
                self.construct("expr.structured-pipeline");
                self.add_language_reference("core.streams");
                self.visit_stream_stages(stages);
            }
            ArenaExprKind::Run(_) => {
                self.construct("expr.run");
                self.add_language_reference("core.run");
                self.facts.effects.insert("process".to_string());
            }
            ArenaExprKind::Spawn(_) => {
                self.construct("expr.spawn");
                self.facts.effects.insert("process".to_string());
            }
            ArenaExprKind::Wait(_) => self.construct("expr.wait"),
            ArenaExprKind::Try(_) => {
                self.construct("expr.postfix-question");
                self.add_language_reference("core.postfix-question");
            }
            ArenaExprKind::Capture(_) => {
                self.construct("expr.try");
                self.add_language_reference("core.try");
            }
            ArenaExprKind::CodecSchema { .. } => {
                self.construct("expr.codec-schema");
                self.add_language_reference("core.schema-validation");
            }
            ArenaExprKind::JsonSchema(_) => {
                self.construct("expr.json-schema");
                self.add_language_reference("core.schema-validation");
            }
            ArenaExprKind::Require { .. } => {
                self.construct("expr.require");
                self.add_language_reference("core.schema-validation");
            }
            ArenaExprKind::Convert { .. } => self.construct("expr.convert"),
            ArenaExprKind::Collect { .. } => self.construct("expr.collect"),
            ArenaExprKind::Loop { .. } => self.construct("control.loop"),
            ArenaExprKind::Retry { .. } => self.construct("control.retry"),
            ArenaExprKind::ValueBlock(_) => self.construct("expr.block"),
            ArenaExprKind::ErrorContext { .. } => {
                self.construct("expr.error-context");
                self.add_language_reference("core.error-context");
            }
            ArenaExprKind::ContextScope { .. } => {
                self.construct("expr.context-scope");
                self.add_language_reference("core.context-scopes");
            }
            ArenaExprKind::TempDirScope { .. } => self.construct("expr.tempdir-scope"),
            ArenaExprKind::ResourceScope { .. } => self.construct("expr.resource-scope"),
        }
        let program = self.program;
        program
            .arena
            .for_each_expr_child(expr, |child| self.visit_child(child));
    }
}

fn name_string(name: Name) -> String {
    name.as_str().as_str().to_owned()
}

fn receiver_for_type(ty: &Type) -> Option<MethodReceiver> {
    Some(match ty {
        Type::Result(_, _) => MethodReceiver::Result,
        Type::EnvPathList => MethodReceiver::EnvPathList,
        Type::Path => MethodReceiver::Path,
        Type::Int | Type::UInt => MethodReceiver::Int,
        Type::Float => MethodReceiver::Float,
        Type::Stream(_) => MethodReceiver::Stream,
        Type::List(_) => MethodReceiver::List,
        Type::Set(_) => MethodReceiver::Set,
        Type::Map(_, _) => MethodReceiver::Map,
        Type::ErasedRecord | Type::Record(_) | Type::Module(_) => MethodReceiver::Record,
        Type::Str => MethodReceiver::Str,
        Type::Bytes => MethodReceiver::Bytes,
        Type::Status => MethodReceiver::Status,
        Type::ProcessHandle => MethodReceiver::ProcessHandle,
        Type::NetJob => MethodReceiver::NetJob,
        Type::FsRoot => MethodReceiver::FsRoot,
        Type::FsFile => MethodReceiver::FsFile,
        Type::SharedMap => MethodReceiver::SharedMap,
        Type::SqliteDb => MethodReceiver::SqliteDb,
        Type::TcpListener => MethodReceiver::TcpListener,
        Type::TcpConnection => MethodReceiver::TcpConnection,
        Type::UdpSocket => MethodReceiver::UdpSocket,
        Type::HttpStream => MethodReceiver::HttpStream,
        Type::Http2Connection => MethodReceiver::Http2Connection,
        Type::Digest => MethodReceiver::Digest,
        Type::FsTree => MethodReceiver::FsTree,
        Type::Regex => MethodReceiver::Regex,
        _ => return None,
    })
}

fn insert_type_forms(ty: &Type, forms: &mut BTreeSet<String>) {
    match ty {
        Type::BuiltinParameter(_)
        | Type::Inference(_)
        | Type::Any
        | Type::Unknown
        | Type::Invalid => {}
        Type::Null => {
            forms.insert("Null".to_string());
        }
        Type::Bool => {
            forms.insert("Bool".to_string());
        }
        Type::Int => {
            forms.insert("Int".to_string());
        }
        Type::UInt => {
            forms.insert("UInt".to_string());
        }
        Type::Float => {
            forms.insert("Float".to_string());
        }
        Type::Duration => {
            forms.insert("Duration".to_string());
        }
        Type::Str => {
            forms.insert("Str".to_string());
        }
        Type::Bytes => {
            forms.insert("Bytes".to_string());
        }
        Type::Digest => {
            forms.insert("Digest".to_string());
        }
        Type::FsTree => {
            forms.insert("FsTree".to_string());
        }
        Type::Regex => {
            forms.insert("Regex".to_string());
        }
        Type::Path => {
            forms.insert("Path".to_string());
        }
        Type::List(inner) => {
            forms.insert("List".to_string());
            insert_type_forms(inner, forms);
        }
        Type::Map(key, value) => {
            forms.insert("Map".to_string());
            insert_type_forms(key, forms);
            insert_type_forms(value, forms);
        }
        Type::Stream(inner) => {
            forms.insert("Stream".to_string());
            insert_type_forms(inner, forms);
        }
        Type::Set(inner) => {
            forms.insert("Set".to_string());
            insert_type_forms(inner, forms);
        }
        Type::ErasedRecord | Type::Record(_) => {
            forms.insert("record".to_string());
        }
        Type::Module(_) | Type::DynamicModule => {
            forms.insert("Module".to_string());
        }
        Type::Result(ok, error) => {
            forms.insert("Result".to_string());
            insert_type_forms(ok, forms);
            insert_type_forms(error, forms);
        }
        Type::Status => {
            forms.insert("Status".to_string());
        }
        Type::EnvPathList => {
            forms.insert("EnvPathList".to_string());
        }
        Type::Error
        | Type::ErrorFamily(_)
        | Type::ErrorVariant { .. }
        | Type::ErrorFacet(_)
        | Type::ProcessError => {
            forms.insert("error".to_string());
        }
        Type::Function(_) | Type::Callable(_) | Type::SchemeCallable(_) => {
            forms.insert("Callable".to_string());
        }
        Type::Command => {
            forms.insert("Command".to_string());
        }
        Type::ProcessHandle => {
            forms.insert("ProcessHandle".to_string());
        }
        Type::NetJob => {
            forms.insert("NetJob".to_string());
        }
        Type::FsRoot => {
            forms.insert("FsRoot".to_string());
        }
        Type::FsLock => {
            forms.insert("FsLock".to_string());
        }
        Type::FsFile => {
            forms.insert("FsFile".to_string());
        }
        Type::SharedMap => {
            forms.insert("SharedMap".to_string());
        }
        Type::SshSession => {
            forms.insert("SshSession".to_string());
        }
        Type::SqliteDb => {
            forms.insert("SqliteDb".to_string());
        }
        Type::TcpListener => {
            forms.insert("TcpListener".to_string());
        }
        Type::TcpConnection => {
            forms.insert("TcpConnection".to_string());
        }
        Type::UdpSocket => {
            forms.insert("UdpSocket".to_string());
        }
        Type::HttpStream => {
            forms.insert("HttpStream".to_string());
        }
        Type::Http2Connection => {
            forms.insert("Http2Connection".to_string());
        }
        Type::Unit => {
            forms.insert("Unit".to_string());
        }
        Type::Tag(_) => {
            forms.insert("enum".to_string());
        }
        Type::Optional(inner) => {
            forms.insert("Optional".to_string());
            insert_type_forms(inner, forms);
        }
        Type::Union(members) => {
            forms.insert("Union".to_string());
            for member in members {
                insert_type_forms(member, forms);
            }
        }
        Type::Validated(validated) => {
            if let Some(receiver) = validated.validation().method_receiver() {
                forms.insert(receiver_name(receiver).to_string());
            }
            insert_type_forms(validated.base(), forms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const SAMPLE: &str = "let value: Int? = bytes.read_le(b\"\\x01\\x00\", 2)\nlet trimmed = \"  row  \".trim()\ntype Item = {name: Str}\npure item_name(item: Item) -> Str { item.name }\nproc describe(entry: FsEntry, format: archive.Format, failure: SshError) [fs, error] -> Str {\n  entry.name\n}\n";

    fn fixture(files: &[(&str, &str)]) -> TempDir {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scratch = repository.join(".work/tmp");
        fs::create_dir_all(&scratch).expect("create repository scratch directory");
        let directory = tempfile::Builder::new()
            .prefix("xsht-surface-")
            .tempdir_in(&scratch)
            .expect("create surface fixture");
        for (name, source) in files {
            let path = directory.path().join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create fixture directory");
            }
            fs::write(&path, source).expect("write fixture source");
        }
        directory
    }

    fn rows(files: &[String]) -> Vec<SurfaceRow> {
        surface_rows(None, files).expect("surface rows")
    }

    fn api_ids(row: &SurfaceRow) -> BTreeSet<String> {
        row.api.iter().map(|entry| entry.id.clone()).collect()
    }

    fn api_count(row: &SurfaceRow, id: &str) -> usize {
        row.api
            .iter()
            .find(|entry| entry.id == id)
            .map_or(0, |entry| entry.count)
    }

    fn language_kind(row: &SurfaceRow, id: &str) -> Option<&'static str> {
        row.language
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.kind)
    }

    #[derive(deser::Deserialize)]
    struct DecodedRow {
        file: String,
        status: String,
        diagnostics: Vec<DecodedDiagnostic>,
        imports: Vec<String>,
        deps: Vec<String>,
        api: Vec<DecodedApi>,
        language: Vec<DecodedLanguage>,
        effects: Vec<String>,
        type_forms: Vec<String>,
    }

    #[derive(deser::Deserialize)]
    struct DecodedDiagnostic {
        code: String,
        severity: String,
    }

    #[derive(deser::Deserialize)]
    struct DecodedApi {
        id: String,
        kind: String,
        count: u64,
    }

    #[derive(deser::Deserialize)]
    struct DecodedLanguage {
        id: String,
        kind: String,
    }

    #[test]
    fn extracts_module_calls_methods_records_and_effects() {
        let directory = fixture(&[("main.xsh", SAMPLE)]);
        let file = directory.path().join("main.xsh").to_string_lossy().into_owned();
        let rows = rows(&[file.clone()]);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.file, file);
        assert_eq!(row.status, "ok", "{:?}", row.diagnostics);
        assert!(row.diagnostics.is_empty());
        let ids = api_ids(row);
        for expected in [
            "module.bytes",
            "module.bytes.read_le",
            "method.Str.trim",
            "record.FsEntry",
            "enum.archive.Format",
            "error.SshError",
            "language.effect.fs",
            "language.effect.error",
            "language.core.procs",
            "language.core.pure-functions",
            "language.core.records",
        ] {
            assert!(ids.contains(expected), "missing {expected}: {ids:?}");
        }
        assert_eq!(api_count(row, "module.bytes.read_le"), 1);
        assert_eq!(api_count(row, "method.Str.trim"), 1);
        assert_eq!(api_count(row, "record.FsEntry"), 1);
        assert!(row.api.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert!(row.language.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert!(row.effects.contains(&"fs".to_string()));
        assert!(row.effects.contains(&"error".to_string()));
        for form in ["record", "enum", "error", "Optional", "Int", "Str"] {
            assert!(row.type_forms.contains(&form.to_string()), "missing type form {form}: {:?}", row.type_forms);
        }
        assert_eq!(language_kind(row, "language.decl.proc"), Some("construct"));
        assert_eq!(language_kind(row, "language.decl.record"), Some("construct"));
        assert_eq!(language_kind(row, "language.effect.fs"), Some("effect"));
        assert!(row.language.iter().any(|entry| entry.id == "language.expr.bytes-literal"));

        let encoded = encode_rows(&rows);
        let decoded: DecodedRow = deser_json::from_str(encoded.trim_end()).expect("decode row");
        assert_eq!(decoded.file, file);
        assert_eq!(decoded.status, "ok");
        assert!(decoded.diagnostics.is_empty());
        assert!(decoded.imports.is_empty());
        assert!(decoded.deps.is_empty());
        assert!(decoded.api.iter().any(|entry| entry.id == "module.bytes.read_le" && entry.kind == "module_function" && entry.count == 1));
        assert!(decoded.language.iter().any(|entry| entry.id == "language.effect.fs" && entry.kind == "effect"));
        assert!(decoded.effects.contains(&"fs".to_string()));
        assert!(decoded.type_forms.contains(&"record".to_string()));
    }

    fn import_files() -> [(&'static str, &'static str); 3] {
        [
            ("util.xsh", "##! Shared arithmetic.\n## Double a value.\nexport pure double(value: Int) -> Int { value * 2 }\n"),
            ("inner.xsh", "##! Composition helper.\nuse util\n## Apply double twice.\nexport pure twice(value: Int) -> Int { util.double(util.double(value)) }\n"),
            ("main.xsh", "use inner\nlet result = inner.twice(21)\n"),
        ]
    }

    #[test]
    fn resolves_imports_deps_and_sorted_root_discovery() {
        let directory = fixture(&import_files());
        let main = directory.path().join("main.xsh").to_string_lossy().into_owned();
        let rows = rows(&[main]);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.status, "ok", "{:?}", row.diagnostics);
        assert_eq!(row.imports.len(), 1, "{:?}", row.imports);
        assert!(row.imports[0].ends_with("inner.xsh"), "{:?}", row.imports);
        assert_eq!(row.deps.len(), 2, "{:?}", row.deps);
        assert!(row.deps.iter().any(|path| path.ends_with("inner.xsh")), "{:?}", row.deps);
        assert!(row.deps.iter().any(|path| path.ends_with("util.xsh")), "{:?}", row.deps);
        assert!(row.deps.iter().all(|path| !path.ends_with("main.xsh")), "{:?}", row.deps);
        let ids = api_ids(row);
        assert!(!ids.iter().any(|id| id.starts_with("module.inner") || id.starts_with("module.util")), "{ids:?}");
        assert!(row.language.iter().any(|entry| entry.id == "language.expr.module-call"));

        let root = directory.path().to_string_lossy().into_owned();
        let discovered = surface_rows(Some(&root), &[]).expect("discover root");
        assert_eq!(discovered.len(), 3);
        let files: Vec<String> = discovered.iter().map(|row| row.file.clone()).collect();
        let mut sorted = files.clone();
        sorted.sort();
        assert_eq!(files, sorted);
        for row in &discovered {
            assert_eq!(row.status, "ok", "{}: {:?}", row.file, row.diagnostics);
        }
    }

    #[test]
    fn reports_parse_and_check_errors_and_still_exits_zero() {
        let directory = fixture(&[
            ("broken.xsh", "let =\n"),
            ("bad.xsh", "let value: Int = \"wrong\"\n"),
        ]);
        let broken = directory.path().join("broken.xsh").to_string_lossy().into_owned();
        let bad = directory.path().join("bad.xsh").to_string_lossy().into_owned();
        let rows = rows(&[broken.clone(), bad.clone()]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].file, broken);
        assert_eq!(rows[0].status, "parse_error");
        assert!(
            rows[0].diagnostics.iter().any(|diagnostic| diagnostic.code.starts_with("parse.")),
            "{:?}",
            rows[0].diagnostics
        );
        assert_eq!(rows[1].file, bad);
        assert_eq!(rows[1].status, "check_error");
        assert!(
            rows[1].diagnostics.iter().any(|diagnostic| diagnostic.code == "check.type-mismatch" && diagnostic.severity == "error"),
            "{:?}",
            rows[1].diagnostics
        );
        let output = surface_command(None, &[broken.clone(), bad.clone()]);
        assert_eq!(output.status, 0);
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
        assert_eq!(stdout.lines().count(), 2);
        let decoded: Vec<DecodedRow> = stdout
            .lines()
            .map(|line| deser_json::from_str(line).expect("decode row"))
            .collect();
        assert_eq!(decoded[0].status, "parse_error");
        assert_eq!(decoded[1].status, "check_error");

        let missing = directory.path().join("missing.xsh").to_string_lossy().into_owned();
        let output = surface_command(None, &[missing]);
        assert_eq!(output.status, 0);
        let missing_row: DecodedRow = deser_json::from_str(String::from_utf8(output.stdout).unwrap().trim_end()).expect("decode missing row");
        assert_eq!(missing_row.status, "parse_error");
        assert_eq!(missing_row.diagnostics.len(), 1);
        assert_eq!(missing_row.diagnostics[0].code, "io.read-error");
        assert_eq!(missing_row.diagnostics[0].severity, "error");
        assert!(missing_row.api.is_empty());
        assert!(missing_row.language.is_empty());
    }

    #[test]
    fn records_specialized_module_factories() {
        let directory = fixture(&[(
            "sets.xsh",
            "use set\nuse map\n\nproc empty() -> Set[Str] { set.empty() }\nproc none() -> Map[Str, Int] { map.empty() }\n",
        )]);
        let file = directory.path().join("sets.xsh").to_string_lossy().into_owned();
        let rows = rows(&[file]);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.status, "ok", "{:?}", row.diagnostics);
        let ids = api_ids(row);
        for expected in ["module.set", "module.set.empty", "module.map", "module.map.empty"] {
            assert!(ids.contains(expected), "missing {expected}: {ids:?}");
        }
        assert!(row.api.iter().any(|entry| entry.id == "module.set.empty" && entry.kind == "module_function"));
    }

    #[test]
    fn rejects_a_root_that_is_not_a_directory() {
        let directory = fixture(&[("main.xsh", SAMPLE)]);
        let missing = directory.path().join("missing").to_string_lossy().into_owned();
        let error = surface_rows(Some(&missing), &[]).expect_err("missing root is rejected");
        assert!(error.contains("expects a directory"), "{error}");
    }

    #[test]
    fn every_emitted_api_id_exists_in_the_catalog() {
        let directory = fixture(&[("main.xsh", SAMPLE)]);
        let file = directory.path().join("main.xsh").to_string_lossy().into_owned();
        let rows = rows(&[file]);
        let spec = api_spec();
        let mut catalog = BTreeSet::new();
        for (module, signature) in spec.module_entries() {
            catalog.insert(format!("module.{module}"));
            for function in &signature.functions {
                catalog.insert(module_api_id(module, function.name));
            }
        }
        for (receiver, methods) in spec.method_entries() {
            for method in methods {
                catalog.insert(method_api_id(receiver, method.name));
            }
        }
        for name in xsh::frontend::check::record_schemas().keys() {
            catalog.insert(format!("record.{name}"));
        }
        for entry in xsh_registry::enums::builtin_enums() {
            catalog.insert(format!("enum.{}", entry.name));
        }
        for family in xsh_registry::errors::builtin_error_families() {
            catalog.insert(format!("error.{}", family.name));
        }
        for reference in language_references() {
            catalog.insert(format!("language.{}", reference.id));
        }
        assert!(!rows[0].api.is_empty());
        for entry in &rows[0].api {
            assert!(catalog.contains(&entry.id), "unknown api id {}", entry.id);
            assert!(entry.count > 0, "zero count for {}", entry.id);
        }
    }
}
