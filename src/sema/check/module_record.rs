use super::{
    CacheTrace, CheckBundleView, CheckOutput, Checker, Diagnostic, RecordConstructors,
    ResolvedBindings, ResourceTransferFacts, UserModuleSig,
    infer_return::{RecordShorthandIndex, ReturnInferenceIndex}, local_inference::LocalInference,
};
use crate::sema::constants::PreparedConstants;
use crate::syntax::arena::{ArenaProgram, ArenaStmtKind, ArenaUserModule, StmtId};
use rustc_hash::{FxHashMap, FxHashSet};
use crate::source::SourceId;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum ArgsDomain {
    Str,
    Bytes,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum ModuleRecordRole {
    Entry,
    User,
    Embedded,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct ModuleRecordKey {
    module_key: Arc<str>,
    source_id: SourceId,
    start: u32,
    len: u32,
    role: ModuleRecordRole,
    args_domain: ArgsDomain,
}

impl ModuleRecordKey {
    pub(super) fn is_entry_of(&self, source_id: SourceId) -> bool {
        self.role == ModuleRecordRole::Entry && self.source_id == source_id
    }

    fn trace_event(&self, trace: Option<&CacheTrace>, event: &'static str) {
        if let Some(trace) = trace {
            trace.event(
                event,
                &format!("{:?}", self.module_key),
                &format!("{:?}", self.source_id),
                self.start,
                self.len,
                match self.role {
                    ModuleRecordRole::Entry => "Entry",
                    ModuleRecordRole::User => "User",
                    ModuleRecordRole::Embedded => "Embedded",
                },
                match self.args_domain {
                    ArgsDomain::Str => "Str",
                    ArgsDomain::Bytes => "Bytes",
                },
            );
        }
    }
}

pub(super) struct ModuleRecord {
    key: ModuleRecordKey,
    statements: Arc<[StmtId]>,
    owner_facts: Arc<PreparedModuleFacts>,
    prepared_facts: Arc<PreparedModuleFacts>,
    checked: OnceLock<Arc<CheckedModuleFacts>>,
}

pub(super) struct CheckedModuleFacts {
    pub(super) signature: Option<UserModuleSig>,
    pub(super) output: CheckOutput,
    pub(super) module_diagnostic_position: usize,
    pub(super) suppressed_body_transfers: ResourceTransferFacts,
    pub(super) body_fact_rows: OnceLock<super::compact::BodyFactRows>,
}

impl ModuleRecord {
    pub(super) fn source_id(&self) -> SourceId {
        self.key.source_id
    }

    pub(super) fn is_embedded(&self) -> bool {
        self.key.role == ModuleRecordRole::Embedded
    }

    pub(super) fn args_domain(&self) -> ArgsDomain {
        self.key.args_domain
    }

    pub(super) fn statements(&self) -> &[StmtId] {
        &self.statements
    }

    pub(super) fn owner_facts(&self) -> &Arc<PreparedModuleFacts> {
        &self.owner_facts
    }

    pub(super) fn prepared_facts(&self) -> &Arc<PreparedModuleFacts> {
        &self.prepared_facts
    }

    pub(super) fn check_once(
        &self,
        trace: Option<&CacheTrace>,
        check: impl FnOnce() -> CheckedModuleFacts,
    ) -> Arc<CheckedModuleFacts> {
        let mut initialized = false;
        let checked = self.checked.get_or_init(|| {
            let facts = check();
            self.key.trace_event(trace, "checked");
            initialized = true;
            Arc::new(facts)
        });
        if !initialized {
            self.key.trace_event(trace, "check_hit");
        }
        checked.clone()
    }

}

pub(super) struct ModuleRecords {
    root: Arc<ModuleRecord>,
    modules: FxHashMap<Arc<str>, Arc<ModuleRecord>>,
    trace: Option<CacheTrace>,
}

impl ModuleRecords {
    fn prepare(
        view: &CheckBundleView<'_>,
        args_domain: ArgsDomain,
        shared: &Mutex<FxHashMap<ModuleRecordKey, Arc<ModuleRecord>>>,
        trace: Option<&CacheTrace>,
        #[cfg(test)] preparations: &Mutex<FxHashMap<ModuleRecordKey, usize>>,
    ) -> Self {
        let program = view.program;
        let mut prepared = FxHashMap::<Arc<str>, Arc<ModuleRecord>>::default();
        let shorthand_records = std::cell::OnceCell::new();
        let modules_by_key = std::cell::OnceCell::<FxHashMap<&str, &ArenaUserModule>>::new();
        for module in view.modules.iter().copied() {
            let source_id = module.source_id;
            let role = if module.internal {
                ModuleRecordRole::Embedded
            } else {
                ModuleRecordRole::User
            };
            let module_key: Arc<str> = Arc::from(module.key.as_str());
            let key = ModuleRecordKey {
                module_key: Arc::clone(&module_key),
                source_id,
                start: module.statements.start,
                len: module.statements.len,
                role,
                args_domain,
            };
            // Record the resolved module key before lookup so validation can detect missing cache events.
            key.trace_event(trace, "requested");
            let mut cache = shared.lock().expect("module record cache poisoned");
            let (record, created) = match cache.entry(key.clone()) {
                Entry::Occupied(entry) => (entry.get().clone(), false),
                Entry::Vacant(entry) => {
                    let by_key = modules_by_key.get_or_init(|| {
                        program.modules.iter().map(|module| (module.key.as_str(), module)).collect()
                    });
                    let dependency_keys = module_dependency_keys(program, by_key, module);
                    let dependency_facts = Self::module_dependency_facts(view, module, &dependency_keys, &prepared);
                    let module_view = CheckBundleView::for_module_owner(
                        program,
                        module,
                        view.sources,
                        source_id,
                    );
                    let owner_facts = PreparedModuleFacts::prepare_owner(
                        &module_view,
                        &dependency_facts,
                        shorthand_records.get_or_init(|| RecordShorthandIndex::build(program)),
                        !view.modules.iter().any(|dependency| {
                            dependency.key != module.key
                                && dependency_keys.contains(&dependency.key)
                                && module_view.contains_source(dependency.source_id)
                        }),
                    );
                    let owner_facts = Arc::new(owner_facts);
                    let mut visible_facts = dependency_facts;
                    visible_facts.merge_prepared_owner(&owner_facts);
                    #[cfg(test)]
                    {
                        record_test_preparation(preparations, key.clone());
                    }
                    let record = Arc::new(ModuleRecord {
                        key: key.clone(),
                        statements: program.module_statements(module).collect::<Vec<_>>().into(),
                        owner_facts,
                        prepared_facts: Arc::new(visible_facts),
                        checked: OnceLock::new(),
                    });
                    entry.insert(record.clone());
                    (record, true)
                }
            };
            drop(cache);
            key.trace_event(trace, if created { "prepared" } else { "reuse" });
            prepared.insert(Arc::clone(&module_key), record);
        }

        let root_source_id = view.root_source_id().unwrap_or_else(|| SourceId::new(0));
        let root_key = ModuleRecordKey {
            module_key: Arc::from("<entry>"),
            source_id: root_source_id,
            start: view.root_statements.start,
            len: view.root_statements.len,
            role: ModuleRecordRole::Entry,
            args_domain,
        };
        root_key.trace_event(trace, "requested");
        let root = {
            let mut cache = shared.lock().expect("module record cache poisoned");
            let (record, created) = match cache.entry(root_key.clone()) {
                Entry::Occupied(entry) => (entry.get().clone(), false),
                Entry::Vacant(entry) => {
                    let mut dependency_facts = PreparedModuleFacts::default();
                    let dependencies = view.modules.iter().map(|module| {
                        prepared
                            .get(module.key.as_str())
                            .expect("reachable module was prepared before entry facts")
                            .as_ref()
                    }).collect::<Vec<_>>();
                    dependency_facts.merge_dependencies(&dependencies);
                    let root_view = CheckBundleView::for_module(
                        program,
                        view.root_statements,
                        view.sources,
                        Some(root_source_id),
                    );
                    let owner_facts = PreparedModuleFacts::prepare_owner(
                        &root_view,
                        &dependency_facts,
                        shorthand_records.get_or_init(|| RecordShorthandIndex::build(program)),
                        !view.modules.iter().any(|dependency| root_view.contains_source(dependency.source_id)),
                    );
                    let owner_facts = Arc::new(owner_facts);
                    let mut wire_diagnostics = owner_facts.wire_diagnostics.clone();
                    wire_diagnostics.extend(dependency_facts.wire_diagnostics.iter().cloned());
                    let mut visible_facts = dependency_facts;
                    visible_facts.merge_prepared_owner(&owner_facts);
                    visible_facts.wire_diagnostics = wire_diagnostics;
                    // The legacy collector visited entry constants before module constants.
                    // Reassemble owner-local instances in that order for stable publication.
                    let mut ordered_instances = owner_facts.record_constructors.detached();
                    for module in view.modules.iter().copied() {
                        let record = prepared
                            .get(module.key.as_str())
                            .expect("reachable module was prepared before entry instances");
                        ordered_instances.merge_instance_facts(
                            &record.owner_facts.record_constructors,
                        );
                    }
                    visible_facts
                        .record_constructors
                        .replace_instance_facts(&ordered_instances);
                    #[cfg(test)]
                    record_test_preparation(preparations, root_key.clone());
                    let record = Arc::new(ModuleRecord {
                        key: root_key.clone(),
                        statements: view.statement_ids().collect::<Vec<_>>().into(),
                        owner_facts,
                        prepared_facts: Arc::new(visible_facts),
                        checked: OnceLock::new(),
                    });
                    entry.insert(record.clone());
                    (record, true)
                }
            };
            drop(cache);
            root_key.trace_event(trace, if created { "prepared" } else { "reuse" });
            record
        };
        Self {
            root,
            modules: prepared,
            trace: trace.cloned(),
        }
    }

    fn module_dependency_facts(
        view: &CheckBundleView<'_>,
        module: &ArenaUserModule,
        dependency_keys: &FxHashSet<String>,
        prepared: &FxHashMap<Arc<str>, Arc<ModuleRecord>>,
    ) -> PreparedModuleFacts {
        let mut facts = PreparedModuleFacts::default();
        let dependencies = view.modules.iter().copied()
            .filter(|dependency| dependency.key != module.key && dependency_keys.contains(&dependency.key))
            .map(|dependency| {
                prepared
                    .get(dependency.key.as_str())
                    .unwrap_or_else(|| {
                        panic!(
                            "module `{}` depends on `{}` before it is prepared; {} modules were prepared",
                            module.name.as_str(),
                            dependency.name.as_str(),
                            prepared.len(),
                        )
                    })
                    .as_ref()
            })
            .collect::<Vec<_>>();
        facts.merge_dependencies(&dependencies);
        facts
    }

    pub(super) fn root(&self) -> &Arc<ModuleRecord> {
        &self.root
    }

    pub(super) fn trace(&self) -> Option<&CacheTrace> {
        self.trace.as_ref()
    }

    pub(super) fn install(&self, checker: &mut Checker, program: &ArenaProgram) {
        self.root.prepared_facts.install(checker, program);
    }

    #[cfg(test)]
    fn facts(&self) -> &Arc<PreparedModuleFacts> {
        &self.root.prepared_facts
    }

    pub(super) fn module(&self, key: &str) -> Option<&Arc<ModuleRecord>> {
        self.modules.get(key)
    }

    #[cfg(test)]
    fn module_count(&self) -> usize {
        self.modules.len()
    }
}

fn module_import_keys<'a>(
    program: &'a ArenaProgram,
    module: &'a ArenaUserModule,
) -> impl Iterator<Item = String> + 'a {
    program.module_statements(module).filter_map(|statement| {
        let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement) else {
            return None;
        };
        program.arena.use_stmt(use_id).resolved.as_deref().map(str::to_owned)
    })
}

fn module_dependency_keys(
    program: &ArenaProgram,
    modules_by_key: &FxHashMap<&str, &ArenaUserModule>,
    module: &ArenaUserModule,
) -> FxHashSet<String> {
    let mut pending = module_import_keys(program, module).collect::<Vec<_>>();
    let mut dependencies = FxHashSet::default();
    while let Some(key) = pending.pop() {
        if !dependencies.insert(key.clone()) {
            continue;
        }
        if let Some(dependency) = modules_by_key.get(key.as_str()) {
            pending.extend(module_import_keys(program, dependency));
        }
    }
    dependencies
}

#[cfg(test)]
fn test_preparation_count(
    counts: &Mutex<FxHashMap<ModuleRecordKey, usize>>,
    key: &ModuleRecordKey,
) -> usize {
    counts
        .lock()
        .expect("module preparation counter poisoned")
        .get(key)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
fn record_test_preparation(
    counts: &Mutex<FxHashMap<ModuleRecordKey, usize>>,
    key: ModuleRecordKey,
) {
    *counts
        .lock()
        .expect("module preparation counter poisoned")
        .entry(key)
        .or_default() += 1;
}

#[derive(Clone, Default)]
pub(crate) struct SharedModuleRecords {
    records: Arc<Mutex<FxHashMap<ModuleRecordKey, Arc<ModuleRecord>>>>,
    prefix: Option<Arc<super::fact_slots::SlotRows>>,
}

/// A module's expression facts live in its immutable checked record unless
/// callable relationships needed rebasing into this execution image.
pub(super) enum CompactImport {
    Published(Arc<CheckedModuleFacts>),
    Rebased(Box<CheckOutput>),
}

impl CompactImport {
    pub(super) fn output(&self) -> &CheckOutput {
        match self {
            Self::Published(record) => &record.output,
            Self::Rebased(output) => output,
        }
    }

    pub(super) fn body_fact_rows(&self, program: &ArenaProgram) -> std::borrow::Cow<'_, super::compact::BodyFactRows> {
        match self {
            Self::Published(record) => std::borrow::Cow::Borrowed(
                record.body_fact_rows.get_or_init(|| super::compact::BodyFactRows::project(program, &record.output)),
            ),
            Self::Rebased(output) => std::borrow::Cow::Owned(super::compact::BodyFactRows::project(program, output)),
        }
    }
}

pub(crate) struct CheckedDynamicRoot {
    program: Arc<ArenaProgram>,
    checked: CheckOutput,
    imports: Vec<CompactImport>,
}

impl CheckedDynamicRoot {
    pub(crate) fn declarations(&self) -> &super::CheckedDeclarations {
        &self.checked.checked_declarations
    }

    pub(crate) fn errors(&self) -> Vec<crate::diagnostic::Diagnostic> {
        self.checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).cloned().collect()
    }

    pub(crate) fn into_runtime_declarations(self) -> super::CompactDeclOutput {
        Checker::compact_declarations_with_bodies(self.checked, Default::default())
    }

    pub(crate) fn into_compact(self) -> super::CompactDeclOutput {
        Checker::compact_declarations_with_imports(&self.program, self.checked, &self.imports)
    }
}

impl SharedModuleRecords {
    /// A copy whose checks publish nothing to the workspace.
    pub(crate) fn detached(&self) -> Self {
        let records = self.records.lock().expect("module record cache poisoned").clone();
        Self { records: Arc::new(Mutex::new(records)), prefix: self.prefix.clone() }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize { self.records.lock().expect("module record cache poisoned").len() }

    /// The loader resumes this exact arena when adding the next dynamic root.
    /// In-flight checks retain the index for the prefix they were parsed with.
    pub(crate) fn retain_arena_prefix(&mut self, program: &ArenaProgram) {
        program.arena.source_rows();
        self.prefix = Some(Arc::new(super::fact_slots::SlotRows::for_program(program)));
    }

    #[cfg(test)]
    pub(crate) fn check_root(
        &self,
        program: &Arc<ArenaProgram>,
        sources: &crate::source::SourceMap,
        root: crate::syntax::arena::ArenaRange,
        entry_id: SourceId,
    ) -> CheckOutput {
        self.check_workspace_root(program, sources, root, entry_id, None, None)
    }

    pub(crate) fn check_compact_root(
        &self,
        program: &Arc<ArenaProgram>,
        sources: &crate::source::SourceMap,
        root: crate::syntax::arena::ArenaRange,
        entry_id: SourceId,
        byte_script_arguments: bool,
    ) -> CheckedDynamicRoot {
        let mut imports = Vec::new();
        let args_domain = if byte_script_arguments { ArgsDomain::Bytes } else { ArgsDomain::Str };
        let checked = self.check_workspace_root(program, sources, root, entry_id, Some(&mut imports), Some(args_domain));
        CheckedDynamicRoot { program: Arc::clone(program), checked, imports }
    }

    fn check_workspace_root(
        &self,
        program: &Arc<ArenaProgram>,
        sources: &crate::source::SourceMap,
        root: crate::syntax::arena::ArenaRange,
        entry_id: SourceId,
        imports: Option<&mut Vec<CompactImport>>,
        args_domain: Option<ArgsDomain>,
    ) -> CheckOutput {
        let view = CheckBundleView::for_root(program, root, Some(sources), Some(entry_id));
        if let Some(prefix) = &self.prefix {
            view.fact_slots.get_or_init(|| Arc::new(super::fact_slots::FactSlots::extending(program, Arc::clone(prefix))));
        }
        let source = sources.get(entry_id).expect("entry source exists").text();
        let mut cache = ModuleRecordCache::with_shared(Arc::clone(&self.records), CacheTrace::shared());
        let output = Checker::check_bundle_for_publication(
            &view, source, super::CheckOptions::for_execution(), Arc::clone(program), Some(sources), &mut cache, imports, args_domain,
        );
        self.records.lock().expect("module record cache poisoned").retain(|key, _| {
            key.role != ModuleRecordRole::Entry || key.source_id != entry_id
        });
        output
    }
}

pub(super) struct ModuleRecordCache {
    shared: Arc<Mutex<FxHashMap<ModuleRecordKey, Arc<ModuleRecord>>>>,
    trace: Option<CacheTrace>,
    #[cfg(test)]
    preparations: Mutex<FxHashMap<ModuleRecordKey, usize>>,
}

impl Default for ModuleRecordCache {
    fn default() -> Self {
        Self {
            shared: Arc::new(Mutex::new(FxHashMap::default())),
            trace: CacheTrace::private(),
            #[cfg(test)]
            preparations: Mutex::new(FxHashMap::default()),
        }
    }
}

impl ModuleRecordCache {
    pub(super) fn with_shared(
        shared: Arc<Mutex<FxHashMap<ModuleRecordKey, Arc<ModuleRecord>>>>,
        trace: Option<CacheTrace>,
    ) -> Self {
        Self {
            shared,
            trace,
            #[cfg(test)]
            preparations: Mutex::new(FxHashMap::default()),
        }
    }

    /// Reuse a selected domain only after that entry has a checked record.
    pub(super) fn checked_entry_domain(
        &self,
        view: &CheckBundleView<'_>,
    ) -> Option<ArgsDomain> {
        let key = |args_domain| ModuleRecordKey {
            module_key: Arc::from("<entry>"),
            source_id: view.root_source_id().unwrap_or_else(|| SourceId::new(0)),
            start: view.root_statements.start,
            len: view.root_statements.len,
            role: ModuleRecordRole::Entry,
            args_domain,
        };
        let shared = self.shared.lock().expect("module record cache poisoned");
        [ArgsDomain::Str, ArgsDomain::Bytes]
            .into_iter()
            .find(|&domain| shared.get(&key(domain)).is_some_and(|record| record.checked.get().is_some()))
    }
}

impl ModuleRecordCache {
    pub(super) fn get_or_prepare(
        &mut self,
        view: &CheckBundleView<'_>,
        args_domain: ArgsDomain,
    ) -> ModuleRecords {
        ModuleRecords::prepare(
            view,
            args_domain,
            &self.shared,
            self.trace.as_ref(),
            #[cfg(test)]
            &self.preparations,
        )
    }

    #[cfg(test)]
    fn preparation_count(&self, key: &ModuleRecordKey) -> usize {
        test_preparation_count(&self.preparations, key)
    }
}

#[derive(Clone, Default)]
pub(super) struct PreparedModuleFacts {
    pub(super) resolved_bindings: Arc<ResolvedBindings>,
    pub(super) dependency_bindings: Vec<Arc<ResolvedBindings>>,
    pub(super) assignment_facts: super::assignment_facts::AssignmentFacts,
    pub(super) return_inference_index: Arc<ReturnInferenceIndex>,
    pub(super) local_inference: LocalInference,
    pub(super) record_constructors: RecordConstructors,
    pub(super) prepared_constants: PreparedConstants,
    regex_diagnostics: Vec<Diagnostic>,
    wire_diagnostics: Vec<Diagnostic>,
}

fn merge_visible_bindings(
    dependencies: &[Arc<ResolvedBindings>],
    owner: &ResolvedBindings,
) -> ResolvedBindings {
    let Some((first, rest)) = dependencies.split_first() else {
        return owner.clone();
    };
    let mut merged = (**first).merge_visible(owner);
    for dependency in rest {
        merged.merge_visible_in_place(dependency);
    }
    merged
}

impl PreparedModuleFacts {
    fn prepare_owner(
        view: &CheckBundleView<'_>,
        dependencies: &PreparedModuleFacts,
        shorthand_records: &RecordShorthandIndex,
        dependency_sources_disjoint: bool,
    ) -> Self {
        let program = view.program;
        let (owner_bindings, assignment_facts) =
            ResolvedBindings::collect_bundle_with_assignment_facts(view);
        let mut visible_bindings = merge_visible_bindings(&dependencies.dependency_bindings, &owner_bindings);
        let mut resolved_bindings = owner_bindings;
        visible_bindings.resolve_owner_module_fields(&mut resolved_bindings, program);
        let resolved_bindings = Arc::new(resolved_bindings);
        let return_inference_index = Arc::new(ReturnInferenceIndex::collect_with(view, shorthand_records));
        let local_inference = LocalInference::prepare(view);
        let regex_diagnostics = Checker::prepare_regex_literals(view);
        let mut record_constructors = RecordConstructors::collect_bundle(view);
        let mut visible_constructors = dependencies.record_constructors.clone();
        let owner_instances = visible_constructors.merge_visible(&record_constructors);
        let prepared_instance_start = visible_constructors.instance_count();
        let (mut prepared_for_owner, wire_diagnostics) =
            PreparedConstants::collect_bundle_with_visible_and_diagnostics(
                view,
                &visible_constructors,
                &visible_bindings,
                if dependency_sources_disjoint { &resolved_bindings } else { &visible_bindings },
                &dependencies.prepared_constants,
            );
        record_constructors.merge_instance_facts(&owner_instances);
        // Constant preparation may admit owner schemas through the shared visible index.
        // Transfer only its appended facts; dependency facts were already admitted separately.
        let prepared_instances = visible_constructors.instance_facts_since(prepared_instance_start);
        record_constructors.merge_instance_facts(&prepared_instances);
        record_constructors.apply_prepared_defaults_bundle(view, &prepared_for_owner);
        prepared_for_owner.retain_owner_source(
            program,
            view.root_source_id().unwrap_or_else(|| SourceId::new(0)),
            &visible_bindings,
        );
        Self {
            resolved_bindings,
            dependency_bindings: Vec::new(),
            assignment_facts,
            return_inference_index,
            local_inference,
            record_constructors,
            prepared_constants: prepared_for_owner,
            regex_diagnostics,
            wire_diagnostics,
        }
    }

    fn merge_prepared_owner(&mut self, owner: &Self) {
        self.resolved_bindings = Arc::clone(&owner.resolved_bindings);
        self.merge_owner_facts(&[owner]);
    }

    fn merge_dependencies(&mut self, dependencies: &[&ModuleRecord]) {
        self.dependency_bindings = dependencies
            .iter()
            .map(|record| Arc::clone(&record.owner_facts().resolved_bindings))
            .collect();
        let owners = dependencies.iter().map(|record| record.owner_facts().as_ref()).collect::<Vec<_>>();
        self.merge_owner_facts(&owners);
    }

    pub(super) fn visible_bindings(&self) -> Arc<ResolvedBindings> {
        if self.dependency_bindings.is_empty() {
            return Arc::clone(&self.resolved_bindings);
        }
        Arc::new(merge_visible_bindings(
            &self.dependency_bindings,
            &self.resolved_bindings,
        ))
    }

    fn merge_owner_facts(&mut self, owners: &[&Self]) {
        for owner in owners {
            self.assignment_facts.merge(&owner.assignment_facts);
            self.local_inference
                .merge_prepared_owner(&owner.local_inference);
            self.record_constructors
                .merge_visible(&owner.record_constructors);
            self.prepared_constants
                .merge_visible(&owner.prepared_constants);
            self.regex_diagnostics
                .extend(owner.regex_diagnostics.iter().cloned());
            self.wire_diagnostics
                .extend(owner.wire_diagnostics.iter().cloned());
        }
        Arc::make_mut(&mut self.return_inference_index)
            .merge_owners(owners.iter().map(|owner| owner.return_inference_index.as_ref()));
    }

    pub(super) fn install(&self, checker: &mut Checker, program: &ArenaProgram) {
        self.install_with_bindings(checker, program, self.visible_bindings());
    }

    pub(super) fn install_with_bindings(
        &self,
        checker: &mut Checker,
        program: &ArenaProgram,
        resolved_bindings: Arc<ResolvedBindings>,
    ) {
        checker.resolved_bindings = Arc::clone(&resolved_bindings);
        checker.prepared_bindings = Some(super::PreparedBindings::new(&resolved_bindings));
        checker.assignment_facts = self.assignment_facts.clone();
        checker.return_inference_index = Some(self.return_inference_index.clone());
        checker.local_inference = self.local_inference.clone();
        checker.record_constructors = self.record_constructors.clone();
        checker.prepared_constants = self.prepared_constants.clone();
        checker.wire_enums = self.prepared_constants.cli_wire_enums.clone();
        checker.diagnostics.extend(self.regex_diagnostics.iter().cloned());
        checker
            .diagnostics
            .extend(self.prepared_constants.diagnostics.iter().cloned());
        checker
            .diagnostics
            .extend(self.wire_diagnostics.iter().cloned());
        for (expression, fact) in &self.prepared_constants.record_constructor_instances {
            checker
                .record_constructor_instances
                .insert(program.arena.expr_span(*expression), fact.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaProgramBuilder;
    use crate::syntax::parser::Parser;

    #[test]
    fn trace_counts_prepare_reuse_and_check_once_per_cache_owner() {
        let source = "pure value() -> Int { 1 }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = parsed.arena;
        let _symbol_owner = program.symbol_owner().enter();
        let view = CheckBundleView::new(&program, None, Some(SourceId::new(0)));

        let (first_trace, first_bytes) = CacheTrace::capture(10, "private");
        let mut first_cache = ModuleRecordCache {
            trace: Some(first_trace.clone()),
            ..ModuleRecordCache::default()
        };
        let first = first_cache.get_or_prepare(&view, ArgsDomain::Str);
        let again = first_cache.get_or_prepare(&view, ArgsDomain::Str);
        assert!(Arc::ptr_eq(first.root(), again.root()));
        let checked = || CheckedModuleFacts {
            signature: None,
            output: CheckOutput::default(),
            module_diagnostic_position: 0,
            suppressed_body_transfers: ResourceTransferFacts::default(),
            body_fact_rows: OnceLock::new(),
        };
        first.root().check_once(first.trace(), checked);
        again.root().check_once(again.trace(), checked);

        let (second_trace, second_bytes) = CacheTrace::capture(11, "private");
        let mut second_cache = ModuleRecordCache {
            trace: Some(second_trace),
            ..ModuleRecordCache::default()
        };
        let second = second_cache.get_or_prepare(&view, ArgsDomain::Str);
        second.root().check_once(second.trace(), checked);

        let first_rows = String::from_utf8(
            first_bytes.lock().expect("first trace buffer").clone(),
        )
        .expect("first trace UTF-8");
        let second_rows = String::from_utf8(
            second_bytes.lock().expect("second trace buffer").clone(),
        )
        .expect("second trace UTF-8");
        for (event, expected) in [
            ("requested", 2),
            ("prepared", 1),
            ("reuse", 1),
            ("checked", 1),
            ("check_hit", 1),
        ] {
            assert_eq!(
                first_rows
                    .lines()
                    .filter(|line| line.split('\t').nth(6) == Some(event))
                    .count(),
                expected,
                "{event}: {first_rows}"
            );
        }
        assert_eq!(
            second_rows
                .lines()
                .filter(|line| line.split('\t').nth(6) == Some("requested"))
                .count(),
            1,
            "{second_rows}"
        );
        assert_eq!(
            second_rows
                .lines()
                .filter(|line| line.split('\t').nth(6) == Some("prepared"))
                .count(),
            1,
            "{second_rows}"
        );
        assert_eq!(
            second_rows
                .lines()
                .filter(|line| line.split('\t').nth(6) == Some("checked"))
                .count(),
            1,
            "{second_rows}"
        );
    }

    #[test]
    fn prepared_record_instances_follow_root_then_module_owner_order() {
        let root_source = "type RootSpec = {value: Int}\nconst root_spec: RootSpec = {value: 1}\n";
        let module_source = "##! Imported record values.\n## A module-owned schema.\nexport type ModuleSpec = {value: Int}\n## A typed module constant.\nexport const module_spec: ModuleSpec = {value: 2}\n";
        let mut builder = ArenaProgramBuilder::with_token_capacity(96);
        let root = Parser::parse_source_into_arena_builder(
            SourceId::new(0),
            root_source,
            &mut builder,
        );
        let module = Parser::parse_source_into_arena_builder(
            SourceId::new(1),
            module_source,
            &mut builder,
        );
        assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
        assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
        let module_name = builder.symbol_owner().intern("owned");
        builder.push_internal_arena_module("owned".to_string(), module_name, module.source_id(), module.statements);

        let program = builder.finish_with_statements(root.statements);
        let _symbol_owner = program.symbol_owner().enter();
        let view = CheckBundleView::for_root(
            &program,
            root.statements,
            None,
            Some(SourceId::new(0)),
        );
        let root_type = program
            .statement_ids()
            .find_map(|statement| match program.arena.stmt_kind(statement) {
                ArenaStmtKind::TypeDef(definition) => Some(definition),
                _ => None,
            })
            .expect("entry schema");
        let module = view.modules.first().expect("embedded module");
        let module_type = program
            .module_statements(module)
            .find_map(|statement| match program.arena.stmt_kind(statement) {
                ArenaStmtKind::Export(inner) => match program.arena.stmt_kind(inner) {
                    ArenaStmtKind::TypeDef(definition) => Some(definition),
                    _ => None,
                },
                _ => None,
            })
            .expect("module schema");
        let mut cache = ModuleRecordCache::default();
        let records = cache.get_or_prepare(&view, ArgsDomain::Str);
        let constructor_facts = format!("{:?}", records.root().prepared_facts.record_constructors);
        let root_instance = constructor_facts
            .find(&format!("({root_type:?}, [], Record"))
            .expect("entry type instance is prepared");
        let module_instance = constructor_facts
            .find(&format!("({module_type:?}, [], Record"))
            .expect("module type instance is prepared");
        assert!(
            root_instance < module_instance,
            "the entry owner's prepared instance must precede imported owner instances: {constructor_facts}"
        );
    }

    #[test]
    fn probe_rounds_reuse_one_record_per_reachable_module_and_argument_domain() {
        let mut builder = ArenaProgramBuilder::with_token_capacity(128);
        let root = Parser::parse_source_into_arena_builder(
            SourceId::new(0),
            "use left\nuse right\n",
            &mut builder,
        );
        let shared = Parser::parse_source_into_arena_builder(
            SourceId::new(1),
            "export pure identity(value: Int) -> Int { value }\n",
            &mut builder,
        );
        let left = Parser::parse_source_into_arena_builder(
            SourceId::new(2),
            "use shared\n",
            &mut builder,
        );
        let right = Parser::parse_source_into_arena_builder(
            SourceId::new(3),
            "use shared\n",
            &mut builder,
        );
        let alias_root = Parser::parse_source_into_arena_builder(
            SourceId::new(7),
            "use shared_alias\n",
            &mut builder,
        );
        let embedded_shared = Parser::parse_source_into_arena_builder(
            SourceId::new(6),
            "export pure identity(value: Int) -> Int { value }\n",
            &mut builder,
        );
        for parsed in [&root, &shared, &left, &right, &alias_root, &embedded_shared] {
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        }
        for (name, parsed) in [("shared", &shared), ("left", &left), ("right", &right)] {
            let symbol = builder.symbol_owner().intern(name);
            builder.push_arena_module(name.to_string(), symbol, parsed.source_id(), parsed.statements);
        }
        let alias = builder.symbol_owner().intern("shared_alias");
        builder.push_arena_module("shared_alias".to_string(), alias, shared.source_id(), shared.statements);
        let embedded_name = builder.symbol_owner().intern("shared");
        builder.push_internal_arena_module(
            "embedded-shared".to_string(),
            embedded_name,
            embedded_shared.source_id(),
            embedded_shared.statements,
        );
        for (statements, names) in [
            (root.statements, ["left", "right"].as_slice()),
            (left.statements, ["shared"].as_slice()),
            (right.statements, ["shared"].as_slice()),
            (alias_root.statements, ["shared_alias"].as_slice()),
        ] {
            let mut names = names.iter();
            for statement in builder.statement_ids(statements) {
                if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                    builder.set_use_resolved(use_id, Arc::from(*names.next().unwrap()));
                }
            }
        }
        let program = builder.finish_with_statements(root.statements);
        let _symbol_owner = program.symbol_owner().enter();
        let view = CheckBundleView::new(&program, None, Some(SourceId::new(0)));
        let (trace, trace_bytes) = CacheTrace::capture(20, "private");
        let mut cache = ModuleRecordCache {
            trace: Some(trace),
            ..ModuleRecordCache::default()
        };
        let first_probe = cache.get_or_prepare(&view, ArgsDomain::Str);
        let next_probe = cache.get_or_prepare(&view, ArgsDomain::Str);
        let byte_probe = cache.get_or_prepare(&view, ArgsDomain::Bytes);
        let trace_text = String::from_utf8(
            trace_bytes.lock().expect("trace capture buffer").clone(),
        )
        .expect("trace capture UTF-8");
        for (domain, expected) in [("Str", 2), ("Bytes", 1)] {
            assert_eq!(
                trace_text
                    .lines()
                    .filter(|line| {
                        let fields = line.split('\t').collect::<Vec<_>>();
                        fields[6] == "requested"
                            && fields[7] == "\"shared\""
                            && fields[11] == "User"
                            && fields[12] == domain
                    })
                    .count(),
                expected,
                "{domain}: {trace_text}"
            );
        }
        let shared = first_probe.module("shared").unwrap();
        assert_eq!(first_probe.module_count(), 4);
        assert!(Arc::ptr_eq(first_probe.root(), next_probe.root()));
        assert!(Arc::ptr_eq(shared, next_probe.module("shared").unwrap()));
        assert!(!Arc::ptr_eq(shared, byte_probe.module("shared").unwrap()));
        assert!(
            !Arc::ptr_eq(shared, first_probe.module("embedded-shared").unwrap()),
            "an embedded implementation has a separate record role from a user module"
        );
        assert_eq!(shared.args_domain(), ArgsDomain::Str);
        assert_eq!(byte_probe.module("shared").unwrap().args_domain(), ArgsDomain::Bytes);
        assert!(Arc::ptr_eq(first_probe.facts(), next_probe.facts()));
        assert!(!Arc::ptr_eq(first_probe.facts(), byte_probe.facts()));

        let shared_range = program
            .modules
            .iter()
            .find(|module| module.key == "shared")
            .expect("shared module registered")
            .statements;
        let shared_key = ModuleRecordKey {
            module_key: Arc::from("shared"),
            source_id: SourceId::new(1),
            start: shared_range.start,
            len: shared_range.len,
            role: ModuleRecordRole::User,
            args_domain: ArgsDomain::Str,
        };
        assert_eq!(cache.preparation_count(&shared_key), 1);
        let root_key = ModuleRecordKey {
            module_key: Arc::from("<entry>"),
            source_id: SourceId::new(0),
            start: root.statements.start,
            len: root.statements.len,
            role: ModuleRecordRole::Entry,
            args_domain: ArgsDomain::Str,
        };
        assert_eq!(cache.preparation_count(&root_key), 1);
        let byte_shared_key = ModuleRecordKey {
            args_domain: ArgsDomain::Bytes,
            ..shared_key.clone()
        };
        assert_eq!(cache.preparation_count(&byte_shared_key), 1);

        let left_view = CheckBundleView::for_root(
            &program,
            left.statements,
            None,
            Some(SourceId::new(2)),
        );
        let mut left_cache =
            ModuleRecordCache::with_shared(cache.shared.clone(), cache.trace.clone());
        let left_entry = left_cache.get_or_prepare(&left_view, ArgsDomain::Str);
        assert!(Arc::ptr_eq(shared, left_entry.module("shared").unwrap()));
        assert_eq!(left_cache.preparation_count(&shared_key), 0);
        assert_eq!(left_entry.module_count(), 2);
        let left_root_key = ModuleRecordKey {
            module_key: Arc::from("<entry>"),
            source_id: SourceId::new(2),
            start: left.statements.start,
            len: left.statements.len,
            role: ModuleRecordRole::Entry,
            args_domain: ArgsDomain::Str,
        };
        assert_eq!(left_cache.preparation_count(&left_root_key), 1);

        let right_view = CheckBundleView::for_root(
            &program,
            right.statements,
            None,
            Some(SourceId::new(3)),
        );
        let mut right_cache =
            ModuleRecordCache::with_shared(cache.shared.clone(), cache.trace.clone());
        let right_entry = right_cache.get_or_prepare(&right_view, ArgsDomain::Str);
        assert!(Arc::ptr_eq(shared, right_entry.module("shared").unwrap()));
        assert_eq!(right_cache.preparation_count(&shared_key), 0);

        let alias_view = CheckBundleView::for_root(
            &program,
            alias_root.statements,
            None,
            Some(SourceId::new(7)),
        );
        let mut alias_cache =
            ModuleRecordCache::with_shared(cache.shared.clone(), cache.trace.clone());
        let alias_entry = alias_cache.get_or_prepare(&alias_view, ArgsDomain::Str);
        let shared_alias = alias_entry.module("shared_alias").unwrap();
        assert!(!Arc::ptr_eq(shared, shared_alias));
        let alias_key = ModuleRecordKey {
            module_key: Arc::from("shared_alias"),
            ..shared_key.clone()
        };
        assert_eq!(alias_cache.preparation_count(&alias_key), 1);

        let mut other_builder = ArenaProgramBuilder::with_token_capacity(128);
        let other_root = Parser::parse_source_into_arena_builder(
            SourceId::new(4),
            "use shared\n",
            &mut other_builder,
        );
        let other_shared = Parser::parse_source_into_arena_builder(
            SourceId::new(5),
            "export pure identity(value: Int) -> Int { value }\n",
            &mut other_builder,
        );
        let other_name = other_builder.symbol_owner().intern("shared");
        other_builder.push_arena_module(
            "shared".to_string(),
            other_name,
            other_shared.source_id(),
            other_shared.statements,
        );
        for statement in other_builder.statement_ids(other_root.statements) {
            if let Some((use_id, _, _)) = other_builder.use_stmt_for_statement(statement) {
                other_builder.set_use_resolved(use_id, Arc::from("shared"));
            }
        }
        let other_program = other_builder.finish_with_statements(other_root.statements);
        let other_view = CheckBundleView::new(&other_program, None, Some(SourceId::new(4)));
        let other_module = other_program.symbol_owner().with_current(|| {
            ModuleRecordCache::with_shared(cache.shared.clone(), cache.trace.clone())
                .get_or_prepare(&other_view, ArgsDomain::Str)
                .module("shared")
                .unwrap()
                .clone()
        });
        assert!(!Arc::ptr_eq(shared, &other_module));
        assert_ne!(shared.source_id(), other_module.source_id());

    }

    struct Workspace {
        program: Arc<ArenaProgram>,
        sources: crate::source::SourceMap,
        root: crate::syntax::arena::ArenaRange,
        root_source: SourceId,
    }

    fn workspace(modules: &[(&str, &str)], root_text: &str) -> Workspace {
        let mut sources = crate::source::SourceMap::new();
        let mut builder = ArenaProgramBuilder::with_token_capacity(512);
        let root_source = sources.add_file("entry.xsh", root_text.to_owned());
        let root = Parser::parse_source_into_arena_builder(root_source, root_text, &mut builder);
        assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
        let mut parsed = vec![(root.statements, root_text)];
        for &(name, text) in modules {
            let source_id = sources.add_file(format!("{name}.xsh"), text.to_owned());
            let module = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
            assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
            let symbol = builder.symbol_owner().intern(name);
            builder.push_arena_module(name.to_string(), symbol, module.source_id(), module.statements);
            parsed.push((module.statements, text));
        }
        for (statements, text) in parsed {
            let mut imports = text.lines().filter_map(|line| line.strip_prefix("use "));
            for statement in builder.statement_ids(statements) {
                if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                    builder.set_use_resolved(use_id, Arc::from(imports.next().unwrap()));
                }
            }
        }
        Workspace {
            program: Arc::new(builder.finish_with_statements(root.statements)),
            sources,
            root: root.statements,
            root_source,
        }
    }

    const CHAIN_MODULES: [(&str, &str); 4] = [
        (
            "base",
            "##! Base values.\n## The base.\nexport const BASE = 10\n## Doubles.\nexport pure double(v: Int) -> Int { v * 2 }\n",
        ),
        ("limit", "##! Limits.\n## The limit.\nexport const LIMIT = 5\n"),
        (
            "left",
            "##! Left values.\nuse base\n## Left.\nexport const LEFT = base.BASE + 1\n## Row.\nexport pure row(n: Int) { let value = n; {value} }\n",
        ),
        (
            "right",
            "##! Right values.\nuse limit\n## Right.\nexport const RIGHT = limit.LIMIT\n## Binds.\nexport proc bind(binary: Str) { let flag = true\n  run echo flag\n  print $binary\n}\n",
        ),
    ];
    const CHAIN_ROOT: &str = "use left\nuse right\nlet total = left.LEFT + right.RIGHT\nlet shown = left.row(total)\nprint $total\n";

    fn check_workspace(workspace: &Workspace) -> (CheckOutput, SharedModuleRecords) {
        let records = SharedModuleRecords::default();
        let output = records.check_root(&workspace.program, &workspace.sources, workspace.root, workspace.root_source);
        (output, records)
    }

    #[test]
    fn compact_import_projection_matches_full_publication_including_errors() {
        let valid = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let invalid = workspace(&[("invalid", "##! Invalid module.\n## Returns an integer.\nexport pure broken() -> Int { false }\n")],
            "use invalid\nlet entry_bad: Bool = 3\n");
        for (workspace, succeeds) in [(valid, true), (invalid, false)] {
            let (full, records) = check_workspace(&workspace);
            let expected = Checker::compact_declarations(&workspace.program, full);
            let direct = records.check_compact_root(&workspace.program, &workspace.sources, workspace.root, workspace.root_source, false);
            assert!(!direct.imports.is_empty());
            if succeeds {
                assert!(direct.imports.iter().any(|import| matches!(import, CompactImport::Published(_))));
            }
            let actual = direct.into_compact();
            assert_eq!(actual.diagnostics, expected.diagnostics);
            assert_eq!(actual.diagnostics.is_empty(), succeeds);
            workspace.program.symbol_owner().with_current(|| {
                macro_rules! compare_maps {
                    ($($field:ident),+) => { $(
                        assert_eq!(actual.bodies.$field.len(), expected.bodies.$field.len());
                        for (site, value) in &expected.bodies.$field {
                            assert_eq!(format!("{:?}", actual.bodies.$field.get(site).unwrap()), format!("{value:?}"), "{}", stringify!($field));
                        }
                    )+ };
                }
                compare_maps!(expr_types, requirement_targets, api_calls, selected_function_calls, typed_callable_calls, call_instantiations,
                    record_constructor_fields, inferred_variants, error_constructors, from_end_indexes, conversions,
                    resource_scopes, selected_function_references, argument_bindings, statement_positions);
                assert_eq!(actual.bodies.projections, expected.bodies.projections);
                assert_eq!(actual.bodies.statically_resolved_calls, expected.bodies.statically_resolved_calls);
                assert_eq!(actual.bodies.path_literals, expected.bodies.path_literals);
                assert_eq!(actual.bodies.propagating_conditions, expected.bodies.propagating_conditions);
                assert_eq!(actual.bodies.plain_result_subjects, expected.bodies.plain_result_subjects);
                assert_eq!(actual.bodies.plain_propagations, expected.bodies.plain_propagations);
                assert_eq!(actual.bodies.proven_nonnull_fallback_receivers, expected.bodies.proven_nonnull_fallback_receivers);
                assert_eq!(actual.bodies.optional_binding_conditions, expected.bodies.optional_binding_conditions);
            });
        }
    }

    const SHARED_MODULE: &str = "##! Shared helpers.\n\n## A coded label.\nexport type Coded = {code: Int, label: Str}\n\n## Doubles a value.\nexport pure double(value: Int) -> Int { value * 2 }\n\n## Doubles each value.\nexport pure doubled(values: List[Int]) -> List[Int] {\n  collect {\n    for value in values {\n      yield double(value)\n    }\n  }\n}\n\n## Names a code.\nexport pure label(code: Int) -> Str {\n  match code {\n    0 => \"zero\"\n    else => \"other\"\n  }\n}\n\n## The value, or zero.\nexport pure first(value: Int?) -> Int {\n  guard let present = value else { return 0 }\n  present\n}\n\n## The operations this module offers.\nexport pure operations() {\n  let double = double\n  {double}\n}\n\n## Codes a value.\nexport pure coded(code: Int) -> Coded { Coded(code: code, label: label(code)) }\n";
    const OTHER_MODULE: &str = "##! Other helpers.\nuse shared\n\n## Sums doubled values.\nexport pure total(values: List[Int]) -> Int { shared.doubled(values) |> sum() }\n\n## Labels a value.\nexport pure first_label(value: Int?) -> Str { shared.label(shared.first(value)) }\n";
    const FIRST_ENTRY: &str = "use shared\nuse other\nlet values = shared.doubled([1, 2])\nlet coded = shared.coded(other.total(values))\nlet operations = shared.operations()\nprint f\"{other.first_label(null)}:{coded.label}\"\n";
    const SECOND_ENTRY: &str = "use other\nuse shared\nprint (shared.label(other.total([0])))\n";

    fn workspace_with_entries(modules: &[(&str, &str)], entries: &[&str]) -> (Arc<ArenaProgram>, crate::source::SourceMap, Vec<(crate::syntax::arena::ArenaRange, SourceId)>) {
        let mut sources = crate::source::SourceMap::new();
        let mut builder = ArenaProgramBuilder::with_token_capacity(1024);
        let mut parsed = Vec::new();
        let mut roots = Vec::new();
        for (index, &text) in entries.iter().enumerate() {
            let source_id = sources.add_file(format!("entry{index}.xsh"), text.to_owned());
            let root = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
            assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
            parsed.push((root.statements, text));
            roots.push((root.statements, source_id));
        }
        for &(name, text) in modules {
            let source_id = sources.add_file(format!("{name}.xsh"), text.to_owned());
            let module = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
            assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
            let symbol = builder.symbol_owner().intern(name);
            builder.push_arena_module(name.to_string(), symbol, module.source_id(), module.statements);
            parsed.push((module.statements, text));
        }
        for (statements, text) in parsed {
            let mut imports = text.lines().filter_map(|line| line.strip_prefix("use "));
            for statement in builder.statement_ids(statements) {
                if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                    builder.set_use_resolved(use_id, Arc::from(imports.next().unwrap()));
                }
            }
        }
        (Arc::new(builder.finish_with_statements(roots[0].0)), sources, roots)
    }

    fn assert_same_bodies(actual: &super::super::CompactBodyFacts, expected: &super::super::CompactBodyFacts) {
        macro_rules! same_maps {
            ($($field:ident),+) => { $(
                assert_eq!(actual.$field.len(), expected.$field.len(), "{}", stringify!($field));
                for (site, value) in &expected.$field {
                    assert_eq!(format!("{:?}", actual.$field.get(site)), format!("{:?}", Some(value)), "{}", stringify!($field));
                }
            )+ };
        }
        macro_rules! same_sets {
            ($($field:ident),+) => { $( assert_eq!(actual.$field, expected.$field, "{}", stringify!($field)); )+ };
        }
        same_maps!(expr_types, requirement_targets, api_calls, selected_function_calls, scheme_callable_calls, call_instantiations,
            selected_function_references, argument_bindings, statement_positions, handler_input_types, inferred_variants,
            record_constructor_fields, inferred_variant_patterns, error_constructors, collect_yields, typed_callable_calls,
            from_end_indexes, conversions, resource_scopes, resource_transfers, text_patterns);
        same_sets!(projections, proven_nonnull_fallback_receivers, propagating_conditions, plain_result_subjects, plain_propagations, statically_resolved_calls, path_literals,
            optional_binding_conditions, optional_binding_guards);
        let (actual_types, expected_types) = (&actual.resolved_type_expressions, &expected.resolved_type_expressions);
        assert_eq!(format!("{:?}", actual_types.annotations.iter().collect::<std::collections::BTreeMap<_, _>>()),
            format!("{:?}", expected_types.annotations.iter().collect::<std::collections::BTreeMap<_, _>>()));
        assert_eq!(format!("{:?}", actual_types.templates.iter().collect::<std::collections::BTreeMap<_, _>>()),
            format!("{:?}", expected_types.templates.iter().collect::<std::collections::BTreeMap<_, _>>()));
        assert_eq!(actual_types.instantiations.len(), expected_types.instantiations.len());
        for (site, value) in &expected_types.instantiations {
            assert_eq!(format!("{:?}", actual_types.instantiations.get(site)), format!("{:?}", Some(value)));
        }
        assert_eq!(format!("{:?}", actual.checked_control_flow), format!("{:?}", expected.checked_control_flow));
        assert!(actual.resolved_bindings.same_facts(&expected.resolved_bindings));
    }

    #[test]
    fn loads_sharing_module_records_match_their_rows_once_and_match_full_publication() {
        let (program, sources, entries) = workspace_with_entries(
            &[("shared", SHARED_MODULE), ("other", OTHER_MODULE)],
            &[FIRST_ENTRY, SECOND_ENTRY],
        );
        let records = SharedModuleRecords::default();
        let mut matched = None;
        for &(root, entry) in &entries {
            let direct = records.check_compact_root(&program, &sources, root, entry, false);
            assert!(direct.imports.iter().all(|import| matches!(import, CompactImport::Published(_))));
            let actual = direct.into_compact();
            assert!(actual.diagnostics.is_empty(), "{:?}", actual.diagnostics);
            let full = SharedModuleRecords::default().check_root(&program, &sources, root, entry);
            let expected = Checker::compact_declarations(&program, full);
            program.symbol_owner().with_current(|| assert_same_bodies(&actual.bodies, &expected.bodies));
            assert!(!actual.bodies.collect_yields.is_empty());
            assert!(!actual.bodies.optional_binding_guards.is_empty());
            assert!(!actual.bodies.selected_function_references.is_empty());
            let cached = records.records.lock().unwrap().values()
                .filter(|record| record.key.role == ModuleRecordRole::User)
                .map(|record| {
                    let checked = record.checked.get().expect("every imported module is checked");
                    std::ptr::from_ref(checked.body_fact_rows.get().expect("a compact load matches each import's rows once"))
                })
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(cached.len(), 2);
            assert_eq!(*matched.get_or_insert_with(|| cached.clone()), cached, "later loads reuse each module's rows");
        }
    }

    const GENERIC_MODULE: &str = "##! Generic helpers.\n\n## Returns its argument.\nexport pure same(value) { value }\n\n## Keeps each value.\nexport pure each(values: List[Int]) -> List[Int] {\n  collect {\n    for value in values {\n      yield same(value)\n    }\n  }\n}\n";
    const INT_MODULE: &str = "##! Integer users.\nuse generic\n\n## An integer.\nexport pure int_value() -> Int { generic.same(1) }\n\n## Each integer.\nexport pure ints(values: List[Int]) -> List[Int] {\n  collect {\n    for value in generic.each(values) {\n      yield value\n    }\n  }\n}\n";
    const STR_MODULE: &str = "##! String users.\nuse generic\n\n## A string.\nexport pure str_value() -> Str { generic.same(\"s\") }\n\n## Each string.\nexport pure strs() -> List[Int] { generic.each([1]) }\n";
    const INT_ENTRY: &str = "use generic\nuse int\nuse str\nprint f\"{int.int_value()}{str.str_value()}{int.ints([1]).len()}\"\n";
    const STR_ENTRY: &str = "use str\nuse int\nuse generic\nprint f\"{str.str_value()}{int.int_value()}{str.strs().len()}\"\n";

    /// One workspace grown the way the dynamic loader grows it: each load
    /// resumes the previous arena and appends its entry and any new modules.
    struct GrowingWorkspace {
        program: Arc<ArenaProgram>,
        sources: crate::source::SourceMap,
        module_sources: Vec<SourceId>,
        entries: usize,
    }

    impl GrowingWorkspace {
        fn new() -> Self {
            Self { program: Arc::new(ArenaProgram::default()), sources: crate::source::SourceMap::new(), module_sources: Vec::new(), entries: 0 }
        }

        fn load(&mut self, entry: &str, modules: &[(&str, &str)]) -> (crate::syntax::arena::ArenaRange, SourceId) {
            let mut sources = self.sources.clone();
            let mut builder = ArenaProgramBuilder::resume((*self.program).clone());
            let mut parsed = Vec::new();
            let entry_id = sources.add_file(format!("entry{}.xsh", self.entries), entry.to_owned());
            self.entries += 1;
            let root = Parser::parse_source_into_arena_builder(entry_id, entry, &mut builder);
            assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
            parsed.push((root.statements, entry));
            for &(name, text) in modules {
                let source_id = sources.add_file(format!("{name}.xsh"), text.to_owned());
                let module = Parser::parse_source_into_arena_builder(source_id, text, &mut builder);
                assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
                let symbol = builder.symbol_owner().intern(name);
                builder.push_arena_module(name.to_string(), symbol, module.source_id(), module.statements);
                parsed.push((module.statements, text));
                self.module_sources.push(source_id);
            }
            for (statements, text) in parsed {
                let mut imports = text.lines().filter_map(|line| line.strip_prefix("use "));
                for statement in builder.statement_ids(statements) {
                    if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                        builder.set_use_resolved(use_id, Arc::from(imports.next().unwrap()));
                    }
                }
            }
            self.program = Arc::new(builder.finish_with_statements(root.statements));
            self.sources = sources;
            (root.statements, entry_id)
        }

        fn rows(&self, source: SourceId) -> Vec<crate::syntax::arena::ExprId> {
            self.program.arena.source_rows().expr_ids(source).collect()
        }
    }

    #[test]
    fn cached_module_rows_replay_against_a_grown_arena_and_match_full_publication() {
        let mut workspace = GrowingWorkspace::new();
        let (first_root, first_entry) = workspace.load(INT_ENTRY, &[("generic", GENERIC_MODULE), ("int", INT_MODULE), ("str", STR_MODULE)]);
        let mut records = SharedModuleRecords::default();
        let first_rows = workspace.module_sources.iter().map(|&source| (source, workspace.rows(source))).collect::<Vec<_>>();
        let mut pointers = None;
        for round in 0..3 {
            let (root, entry) = if round == 0 {
                (first_root, first_entry)
            } else {
                let (root, entry) = workspace.load(if round == 1 { STR_ENTRY } else { INT_ENTRY }, &[]);
                if round == 2 {
                    records.retain_arena_prefix(&workspace.program);
                }
                (root, entry)
            };
            for (source, rows) in &first_rows {
                assert_eq!(&workspace.rows(*source), rows, "the arena only grows: round {round} left a module's rows in place");
            }
            if round > 0 {
                assert!(!workspace.rows(entry).is_empty(), "round {round} appended its entry's rows");
            }
            let direct = records.check_compact_root(&workspace.program, &workspace.sources, root, entry, false);
            assert!(direct.imports.iter().all(|import| matches!(import, CompactImport::Published(_))), "round {round}");
            let actual = direct.into_compact();
            assert!(actual.diagnostics.is_empty(), "round {round}: {:?}", actual.diagnostics);
            let full = SharedModuleRecords::default().check_root(&workspace.program, &workspace.sources, root, entry);
            let expected = Checker::compact_declarations(&workspace.program, full);
            workspace.program.symbol_owner().with_current(|| assert_same_bodies(&actual.bodies, &expected.bodies));
            let shared = records.records.lock().unwrap();
            let users = shared.values().filter(|record| record.key.role == ModuleRecordRole::User).collect::<Vec<_>>();
            for record in &users {
                let output = &record.checked.get().expect("every imported module is checked").output;
                let named = output.expr_types.keys().map(|span| span.source_id)
                    .chain(output.selected_function_calls.keys().map(|span| span.source_id))
                    .chain(output.call_instantiations.keys().map(|site| site.source.source_id))
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(named, std::collections::BTreeSet::from([record.key.source_id]), "round {round}: {} names rows outside its own source", record.key.module_key);
            }
            let mut collect_sources = std::collections::BTreeSet::new();
            for record in &users {
                let output = &record.checked.get().expect("every imported module is checked").output;
                for (statement, collect) in &output.collect_yields {
                    assert_eq!(statement.source_id, record.key.source_id, "yield belongs to its checked module");
                    assert_eq!(collect.source_id, record.key.source_id, "collect belongs to its checked module");
                    collect_sources.insert(record.key.source_id);
                }
            }
            assert_eq!(collect_sources.len(), 2, "the two imported collects both contribute facts");
            let now = users.iter().map(|record| {
                (record.key.module_key.clone(), std::ptr::from_ref(record.checked.get().unwrap().body_fact_rows.get().expect("matched on first load")))
            }).collect::<std::collections::BTreeMap<_, _>>();
            assert_eq!(now.len(), 3);
            assert_eq!(*pointers.get_or_insert_with(|| now.clone()), now, "round {round} reuses each module's rows");
        }
    }

    #[test]
    fn compact_import_relationships_keep_their_destination_table() {
        let workspace = workspace(&[
            ("leaf", "##! Callable data.\n## Copy a value.\nexport pure identity(value) { value }\n## Retained operations.\nexport let actions = {apply: identity}\n"),
            ("bridge", "##! Forward callable data.\nuse leaf\n## Retained operations.\nexport let actions = leaf.actions\n"),
        ], "use bridge\nassert bridge.actions.apply(7) == 7\n");
        let records = SharedModuleRecords::default();
        let prepare = || {
            let checked = records.check_compact_root(&workspace.program, &workspace.sources, workspace.root, workspace.root_source, false);
            assert!(checked.imports.iter().any(|import| matches!(import, CompactImport::Rebased(_))));
            let compact = checked.into_compact();
            assert!(compact.diagnostics.is_empty(), "{:?}", compact.diagnostics);
            let call = *compact.bodies.scheme_callable_calls.iter().find(|(site, _)| site.role == crate::sema::schemes::InstantiationRole::Call).unwrap().1;
            assert!(compact.scheme_callables.get(call).is_ok());
            (compact, call)
        };
        let (first, first_call) = prepare();
        let (second, second_call) = prepare();
        assert_ne!(first_call, second_call);
        assert!(first.scheme_callables.get(second_call).is_err());
        assert!(second.scheme_callables.get(first_call).is_err());
    }

    #[test]
    fn module_outputs_that_extend_their_prepared_bindings_merge_only_their_published_sites() {
        let workspace = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let (output, records) = check_workspace(&workspace);
        let errors = output
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
            .collect::<Vec<_>>();
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            output.prepared_bindings.is_some(),
            "every module merged by its own entries, so the entry bindings still derive from their prepared base"
        );
        let records = records.records.lock().unwrap();
        let mut unchanged = 0;
        let mut extended = 0;
        for record in records.values().filter(|record| record.key.role == ModuleRecordRole::User) {
            let checked = record.checked.get().expect("every reachable module is checked");
            let prepared = checked.output.prepared_bindings.as_ref().expect("module checkers install prepared bindings");
            let base = prepared.base.upgrade().expect("the record owns its prepared bindings");
            assert!(Arc::ptr_eq(&base, &record.prepared_facts.resolved_bindings));
            if Arc::ptr_eq(&checked.output.resolved_bindings, &base) {
                unchanged += 1;
                assert!(prepared.command_sites.is_empty());
            } else {
                extended += 1;
                assert!(!prepared.command_sites.is_empty());
                assert!(checked.output.resolved_bindings.extends_with_command_sites(&base, &prepared.command_sites));
            }
            let mut merged = (*output.resolved_bindings).clone();
            merged.merge_visible_in_place(&checked.output.resolved_bindings);
            assert!(
                merged.same_facts(&output.resolved_bindings),
                "the entry bindings already hold everything module `{}` resolved",
                record.key.module_key
            );
        }
        assert_eq!(unchanged + extended, 4);
        assert!(unchanged >= 1);
    }

    #[test]
    fn merging_command_sites_matches_a_full_merge_and_rejects_conflicts() {
        let workspace = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let _symbol_owner = workspace.program.symbol_owner().enter();
        let base = Arc::new(ResolvedBindings::collect(&workspace.program));
        let (&(span, name), &binding) = base.value_sites.iter().next().expect("the entry reads a value");
        let other_name = super::super::Name::intern("published_site");
        let sites = std::collections::BTreeMap::from([((span, other_name), binding)]);
        let mut module = (*base).clone();
        module.value_sites.insert((span, other_name), binding);
        assert!(module.extends_with_command_sites(&base, &sites));
        assert!(!module.extends_with_command_sites(&base, &std::collections::BTreeMap::new()));
        let mut entry = (*base).clone();
        let mut full = (*base).clone();
        full.merge_visible_in_place(&module);
        entry.merge_command_sites(&sites);
        assert!(entry.same_facts(&full));
        assert!(entry.value_sites.contains_key(&(span, other_name)));
        assert_eq!(entry.value_sites.len(), base.value_sites.len() + 1);
        entry.merge_command_sites(&sites);
        assert_eq!(entry.value_sites.len(), base.value_sites.len() + 1);
        let conflicting = std::collections::BTreeMap::from([((span, name), super::super::BindingId::args())]);
        let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut entry = (*base).clone();
            entry.merge_command_sites(&conflicting);
        }));
        assert!(rejected.is_err());
    }

    #[test]
    fn module_preparation_reads_only_its_own_constants_in_a_multi_module_bundle() {
        let workspace = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let _symbol_owner = workspace.program.symbol_owner().enter();
        let view = CheckBundleView::for_root(
            &workspace.program,
            workspace.root,
            Some(&workspace.sources),
            Some(workspace.root_source),
        );
        let mut cache = ModuleRecordCache::default();
        let records = cache.get_or_prepare(&view, ArgsDomain::Str);
        let left = records.module("left").unwrap();
        let base = records.module("base").unwrap();
        let program = &workspace.program;
        let in_source = |facts: &PreparedModuleFacts, source: SourceId| {
            facts
                .prepared_constants
                .values
                .keys()
                .all(|&id| program.arena.expr_span(id).source_id == source)
        };
        assert!(!left.owner_facts().prepared_constants.values.is_empty());
        assert!(in_source(left.owner_facts(), left.source_id()));
        assert!(in_source(base.owner_facts(), base.source_id()));
        assert!(left.prepared_facts().prepared_constants.values.len()
            >= left.owner_facts().prepared_constants.values.len()
                + base.owner_facts().prepared_constants.values.len());
        assert!(
            records.root().prepared_facts().prepared_constants.values.len()
                >= records.root().owner_facts().prepared_constants.values.len()
                    + left.owner_facts().prepared_constants.values.len()
        );
    }

    #[test]
    fn prepared_module_facts_share_dependency_bindings_instead_of_copying_them() {
        let workspace = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let _symbols = workspace.program.symbol_owner().enter();
        let view = CheckBundleView::for_root(
            &workspace.program,
            workspace.root,
            Some(&workspace.sources),
            Some(workspace.root_source),
        );
        let mut cache = ModuleRecordCache::default();
        let records = cache.get_or_prepare(&view, ArgsDomain::Str);
        let left = records.module("left").unwrap();
        let base = records.module("base").unwrap();
        let base_declarations = &base.owner_facts().resolved_bindings.declarations;
        let base_declaration = base_declarations
            .iter()
            .find_map(|(&id, declaration)| {
                (declaration.span.source_id == base.source_id()).then_some(id)
            })
            .expect("base module declares bindings");
        assert!(
            !left
                .prepared_facts()
                .resolved_bindings
                .declarations
                .contains_key(&base_declaration),
            "dependency declarations are shared, not copied into the module record"
        );
        assert!(Arc::ptr_eq(
            &left.prepared_facts().resolved_bindings,
            &left.owner_facts().resolved_bindings,
        ));
    }

    #[test]
    fn releasing_a_root_record_keeps_shared_module_records_for_the_next_entry() {
        let workspace = workspace(&CHAIN_MODULES, CHAIN_ROOT);
        let _symbols = workspace.program.symbol_owner().enter();
        let session = crate::sema::check::CheckSession::new(
            Arc::clone(&workspace.program),
            Arc::new(workspace.sources.clone()),
        );
        let options = crate::sema::check::CheckOptions::for_check_cli();
        let first = session.check(workspace.root, workspace.root_source, options);
        assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
        let counts = |session: &crate::sema::check::CheckSession| {
            let records = session
                .records
                .lock()
                .expect("module record cache poisoned");
            (
                records
                    .keys()
                    .filter(|key| key.role == ModuleRecordRole::Entry)
                    .count(),
                records
                    .keys()
                    .filter(|key| key.role == ModuleRecordRole::User)
                    .count(),
            )
        };
        let (entries, modules) = counts(&session);
        assert_eq!(entries, 1);
        assert!(modules > 0);
        session.release_root_record(workspace.root_source);
        let (entries, after) = counts(&session);
        assert_eq!(entries, 0);
        assert_eq!(after, modules);
        let second = session.check(workspace.root, workspace.root_source, options);
        assert_eq!(second.diagnostics, first.diagnostics);
    }
}
