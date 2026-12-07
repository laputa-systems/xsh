//! Units: the verified program of one imported module, prepared once per
//! process and linked into every dynamically loaded module that imports it.
//!
//! A unit holds every function of its module, and the functions of the
//! imports it does not link in turn. It is keyed by the content of its module
//! closure, so two loads that resolve the same files to the same text share
//! it whatever path spelling reached them. A unit is shared only within one
//! dynamic load workspace: its names belong to that workspace's symbol owner.
//! Only stateless closures become units, so sharing the code shares no
//! module instance: a closure without top-level `let` has nothing to
//! initialize. A unit offers its ground exports whose contracts carry no
//! callables, streams or resources; an importer that calls any other function
//! of the module keeps its own copy of the module.
//!
//! A link carries the schema expectations the importer assumed of the
//! function's parameters and result, and is installed only where they equal
//! the unit's verified ones. Both programs lower from one parsed workspace,
//! and an image names a schema declaration by its position in the
//! digest-pinned text of its closure, so equal declaration ids are one
//! declaration: equal expectations require the same declarations, fields,
//! defaults and validation, with the same arguments, at the same positions.
//! The identity each program records for those declarations must agree too.

use super::super::indexed::full::{FullBuilder, FullProgram, LinkContract, LinkRequirement, LinkedFunction, link_plain_contract};
use super::super::indexed::full::program_image::{ModuleImageLayout, decode_verified_module_image, encode_module_image};
use super::super::lower::{CompactRootScope, StdlibLowerLinkage};
use super::super::LoweredFunctionKey;
use crate::prepared_cache::receipt::{self, Store, UnitLookup};
use crate::sema::check::CompactDeclOutput;
use crate::sema::types::{CallableKind, CallableType};
use crate::source::{SourceId, SourceMap};
use crate::symbol::{Name, QualifiedName, SymbolOwner};
use crate::syntax::arena::{ArenaProgram, ArenaStmtKind, ArenaUserModule};
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) struct PreparedUnit {
    program: Arc<FullProgram>,
    exports: FxHashMap<QualifiedName, UnitExport>,
}

struct UnitExport {
    contract: LinkContract,
    index: usize,
}

struct ImportCalls {
    members: FxHashSet<Name>,
    offerable: bool,
}

/// Whether the checker's declaration of `definition` could be a unit export:
/// a ground function whose parameter and return types are plain. Effects,
/// schemas and the final contract are decided by the unit's verified program.
fn offerable(program: &ArenaProgram, declarations: &CompactDeclOutput, target: &crate::sema::check::CheckedFunctionTarget) -> bool {
    let function = program.arena.function_def(target.definition);
    let body = program.arena.span(program.arena.block(function.body).span);
    if declarations.scheme_bodies.contains_key(&body) { return false; }
    let Some(namespace) = target.namespace else { return false };
    let qualified = QualifiedName::new(namespace, target.name);
    let Some(signature) = declarations.qualified_pures.get(&qualified).or_else(|| declarations.qualified_procs.get(&qualified)) else { return false };
    let sig = CallableType {
        params: signature.params.clone(),
        return_ty: Box::new(signature.return_ty.clone()),
        effects: crate::sema::types::CallableEffects::from_clause(Some(Vec::<crate::syntax::node::Effect>::new())),
    };
    link_plain_contract(CallableKind::Proc, &sig)
}

struct UnitTable {
    owner: SymbolOwner,
    units: FxHashMap<[u8; 32], Option<Arc<PreparedUnit>>>,
}

fn unit_tables() -> &'static Mutex<FxHashMap<Arc<[PathBuf]>, UnitTable>> {
    static TABLES: std::sync::OnceLock<Mutex<FxHashMap<Arc<[PathBuf]>, UnitTable>>> = std::sync::OnceLock::new();
    TABLES.get_or_init(Default::default)
}

#[cfg(test)]
thread_local! {
    pub(super) static UNITS_VERIFIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static LINKS_REFUSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The units one preparation links, drawn from the process table, the cache,
/// or built from the importer's checked declarations.
pub(super) struct Units<'a> {
    program: &'a ArenaProgram,
    sources: &'a SourceMap,
    roots: &'a Arc<[PathBuf]>,
    owner: &'a SymbolOwner,
    byte_script_arguments: bool,
    cache: Option<&'a crate::prepared_cache::PreparedCache>,
    modules: FxHashMap<&'a str, &'a ArenaUserModule>,
}

impl<'a> Units<'a> {
    pub(super) fn new(
        program: &'a ArenaProgram, sources: &'a SourceMap, roots: &'a Arc<[PathBuf]>, owner: &'a SymbolOwner,
        byte_script_arguments: bool, cache: Option<&'a crate::prepared_cache::PreparedCache>,
    ) -> Self {
        let modules = program.modules.iter().filter(|module| !module.internal).map(|module| (module.key.as_str(), module)).collect();
        Self { program, sources, roots, owner, byte_script_arguments, cache, modules }
    }

    /// The user modules a statement range imports, in statement order.
    fn imports(&self, statements: impl Iterator<Item = crate::syntax::arena::StmtId>) -> Vec<&'a ArenaUserModule> {
        let mut imports = Vec::new();
        for statement in statements {
            let statement = self.program.arena.core_stmt_id(statement);
            let ArenaStmtKind::Use(use_id) = self.program.arena.stmt_kind(statement) else { continue };
            if let Some(module) = self.program.arena.use_stmt(use_id).resolved.as_deref().and_then(|key| self.modules.get(key))
                && !imports.iter().any(|known: &&ArenaUserModule| known.key == module.key)
            {
                imports.push(*module);
            }
        }
        imports
    }

    fn module_imports(&self, module: &ArenaUserModule) -> Vec<&'a ArenaUserModule> {
        self.imports(self.program.module_statements(module))
    }

    pub(super) fn root_imports(&self) -> Vec<&'a ArenaUserModule> {
        self.imports(self.program.arena.stmt_ids(self.program.statements))
    }

    fn closure(&self, root: &'a ArenaUserModule) -> Vec<&'a ArenaUserModule> {
        let mut closure = vec![root];
        let mut next = 0;
        while let Some(&module) = closure.get(next) {
            next += 1;
            for import in self.module_imports(module) {
                if !closure.iter().any(|known| known.key == import.key) {
                    closure.push(import);
                }
            }
        }
        closure
    }

    /// A closure has no module state when its modules declare only imports,
    /// constants, types, errors and functions.
    fn stateless(&self, closure: &[&ArenaUserModule]) -> bool {
        closure.iter().all(|module| self.program.module_statements(module).all(|statement| {
            let mut statement = self.program.arena.core_stmt_id(statement);
            if let ArenaStmtKind::Export(inner) = self.program.arena.stmt_kind(statement) {
                statement = self.program.arena.core_stmt_id(inner);
            }
            match self.program.arena.stmt_kind(statement) {
                ArenaStmtKind::Use(_) | ArenaStmtKind::Const { .. } | ArenaStmtKind::TypeDef(_) | ArenaStmtKind::ErrorDef(_)
                | ArenaStmtKind::ProcDef(_) | ArenaStmtKind::StreamDef(_) => true,
                ArenaStmtKind::PureDef(definition) => !self.program.arena.function_def(definition).test_declaration,
                _ => false,
            }
        }))
    }

    /// The content key of a closure: each module's key and text, and where
    /// each of its imports resolved.
    fn key(&self, closure: &[&ArenaUserModule]) -> Option<[u8; 32]> {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"xsh unit closure v1\0");
        hasher.update(&[u8::from(self.byte_script_arguments)]);
        for module in closure {
            let text = self.sources.get(module.source_id)?.text();
            hasher.update(&(module.key.len() as u64).to_le_bytes());
            hasher.update(module.key.as_bytes());
            hasher.update(blake3::hash(text.as_bytes()).as_bytes());
            for import in self.module_imports(module) {
                hasher.update(&(import.key.len() as u64).to_le_bytes());
                hasher.update(import.key.as_bytes());
            }
            hasher.update(&[0xff]);
        }
        Some(*hasher.finalize().as_bytes())
    }

    fn shared(&self, key: &[u8; 32]) -> Option<Option<Arc<PreparedUnit>>> {
        let mut tables = unit_tables().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let table = tables.get_mut(self.roots)?;
        if !table.owner.same_owner(self.owner) {
            tables.remove(self.roots);
            return None;
        }
        table.units.get(key).cloned()
    }

    fn publish(&self, key: [u8; 32], unit: Option<Arc<PreparedUnit>>) {
        let mut tables = unit_tables().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let table = tables.entry(Arc::clone(self.roots)).or_insert_with(|| UnitTable { owner: self.owner.clone(), units: FxHashMap::default() });
        if !table.owner.same_owner(self.owner) {
            *table = UnitTable { owner: self.owner.clone(), units: FxHashMap::default() };
        }
        table.units.insert(key, unit);
    }

    /// The unit of `module`. Without `declarations` only a shared or stored
    /// unit is available.
    pub(super) fn unit(&self, module: &'a ArenaUserModule, declarations: Option<&CompactDeclOutput>) -> Option<Arc<PreparedUnit>> {
        let closure = self.closure(module);
        if !self.stateless(&closure) { return None; }
        let key = self.key(&closure)?;
        if let Some(shared) = self.shared(&key) {
            if shared.is_some() { receipt::unit(UnitLookup::Shared, Store::Unattempted); }
            return shared;
        }
        let unit_sources = Arc::new(self.sources.subset(closure.iter().map(|module| module.source_id))?);
        let layout = Arc::new(ModuleImageLayout::for_unit(self.program, module, closure.iter().copied(), &unit_sources)?);
        let digests = layout.sources.iter().map(|&id| {
            let file = unit_sources.get(id)?;
            Some((file.name().to_owned(), *blake3::hash(file.text().as_bytes()).as_bytes()))
        }).collect::<Option<Vec<_>>>()?;
        let entry = self.cache.map(|cache| cache.unit_entry(&key, digests.clone()));
        if let Some(bytes) = entry.as_ref().and_then(|entry| entry.read_unit_image().ok())
            && let Ok((program, _)) = decode_verified_module_image(&bytes, Arc::clone(&unit_sources), &digests, self.owner.clone(), &layout)
            && let Some(unit) = self.finish(module, program, self.resolver(self.module_imports(module), declarations))
        {
            receipt::unit(UnitLookup::Hit, Store::Unattempted);
            self.publish(key, Some(Arc::clone(&unit)));
            return Some(unit);
        }
        let declarations = declarations?;
        let linked = self.linked(module.source_id, self.module_imports(module), declarations);
        let build = |linked: &[(&ArenaUserModule, Arc<PreparedUnit>)]| {
            let modules = linked.iter().map(|(import, _)| import.key.clone()).collect();
            let scope = CompactRootScope::unit(self.program, module, closure.clone(), Self::links(linked), modules, &declarations.bodies, self.sources)?;
            let text = unit_sources.get(module.source_id)?.text();
            FullBuilder::build_compact_with_scope(
                self.program, declarations, text, Arc::clone(&unit_sources), module.source_id, false, StdlibLowerLinkage::External, &scope,
            ).ok()
        };
        let built = build(&linked).or_else(|| if linked.is_empty() { None } else { build(&[]) });
        let Some(program) = built else {
            self.publish(key, None);
            return None;
        };
        let store = match &entry {
            Some(entry) => match encode_module_image(&program, &digests, Arc::clone(&layout), None) {
                Ok(bytes) if entry.store_unit_image(&bytes) => Store::Stored,
                Ok(_) => Store::Failed,
                Err(_) => Store::Declined,
            },
            None => Store::Unattempted,
        };
        let unit = self.finish(module, program, |namespace| linked.iter().find(|(import, _)| import.name == namespace).map(|(_, unit)| Arc::clone(unit)));
        if unit.is_some() { receipt::unit(UnitLookup::Built, store); }
        self.publish(key, unit.clone());
        unit
    }

    /// Links a verified unit program to its imports and collects the
    /// functions it offers to importers.
    fn finish(&self, module: &ArenaUserModule, program: FullProgram, unit_of: impl FnMut(Name) -> Option<Arc<PreparedUnit>>) -> Option<Arc<PreparedUnit>> {
        #[cfg(test)]
        UNITS_VERIFIED.with(|count| count.set(count.get() + 1));
        let program = Arc::new(program);
        if !install_links(&program, unit_of) {
            return None;
        }
        let mut exports = FxHashMap::default();
        for statement in self.program.module_statements(module) {
            let statement = self.program.arena.core_stmt_id(statement);
            let ArenaStmtKind::Export(inner) = self.program.arena.stmt_kind(statement) else { continue };
            let (definition, kind) = match self.program.arena.stmt_kind(self.program.arena.core_stmt_id(inner)) {
                ArenaStmtKind::PureDef(definition) => (definition, CallableKind::Pure),
                ArenaStmtKind::ProcDef(definition) => (definition, CallableKind::Proc),
                _ => continue,
            };
            let function = QualifiedName::new(module.name, self.program.arena.function_def(definition).name);
            let key = LoweredFunctionKey::Qualified(function);
            let Some(index) = program.function_view(key, kind).ok().flatten().map(|view| view.index()) else { continue };
            if !program.function_is_ground(index) { continue; }
            let Some((parameters, result)) = program.verified_ground_schemas(key, kind) else { continue };
            let Some(sig) = program.verified_callable_type(key, kind).filter(|sig| link_plain_contract(kind, sig) && sig.params.len() == parameters.len()) else { continue };
            exports.insert(function, UnitExport { contract: LinkContract { kind, sig, parameters, result }, index });
        }
        Some(Arc::new(PreparedUnit { program, exports }))
    }

    /// The functions `importer` calls in each module, and whether every one
    /// of them may be offered by that module's unit. A module `importer`
    /// names a function of as a value is never linked.
    fn calls(&self, importer: SourceId, declarations: &CompactDeclOutput) -> FxHashMap<Name, ImportCalls> {
        let mut calls = FxHashMap::<Name, ImportCalls>::default();
        for (&id, target) in &declarations.bodies.selected_function_calls {
            let Some(namespace) = target.namespace else { continue };
            if self.program.arena.expr_span(id).source_id != importer { continue; }
            let entry = calls.entry(namespace).or_insert_with(|| ImportCalls { members: FxHashSet::default(), offerable: true });
            entry.offerable &= offerable(self.program, declarations, target);
            entry.members.insert(target.name);
        }
        for (span, (target, _)) in &declarations.bodies.selected_function_references {
            if let Some(namespace) = target.namespace && span.source_id == importer {
                calls.entry(namespace).or_insert_with(|| ImportCalls { members: FxHashSet::default(), offerable: true }).offerable = false;
            }
        }
        calls
    }

    /// The units of the imports `importer` links: those it calls into whose
    /// every called function the unit offers. A unit is obtained only for an
    /// import some call could link.
    fn linked(&self, importer: SourceId, imports: Vec<&'a ArenaUserModule>, declarations: &CompactDeclOutput) -> Vec<(&'a ArenaUserModule, Arc<PreparedUnit>)> {
        let calls = self.calls(importer, declarations);
        imports.into_iter().filter_map(|import| {
            let called = calls.get(&import.name).filter(|called| called.offerable)?;
            let unit = self.unit(import, Some(declarations))?;
            called.members.iter().all(|member| unit.exports.contains_key(&QualifiedName::new(import.name, *member))).then_some((import, unit))
        }).collect()
    }

    /// Obtains the unit of an import by namespace, once per namespace.
    fn resolver(&self, imports: Vec<&'a ArenaUserModule>, declarations: Option<&'a CompactDeclOutput>) -> impl FnMut(Name) -> Option<Arc<PreparedUnit>> + '_ {
        let mut units = FxHashMap::default();
        move |namespace| units.entry(namespace).or_insert_with(|| {
            let module = imports.iter().find(|module| module.name == namespace)?;
            self.unit(module, declarations)
        }).clone()
    }

    fn links(imports: &[(&ArenaUserModule, Arc<PreparedUnit>)]) -> FxHashMap<QualifiedName, LinkContract> {
        imports.iter().flat_map(|(_, unit)| unit.exports.iter().map(|(function, export)| (*function, export.contract.clone()))).collect()
    }

    /// The units of a root's imports, built from its checked declarations
    /// where no shared or stored unit exists.
    pub(super) fn root_units(&self, root: SourceId, declarations: &CompactDeclOutput) -> RootUnits<'a> {
        RootUnits(self.linked(root, self.root_imports(), declarations))
    }

    /// Installs the targets of a root program's links from shared or stored
    /// units. False when a unit is unavailable or does not provide a
    /// function at the contract the program was verified against.
    pub(super) fn link_root(&self, program: &FullProgram) -> bool {
        !program.has_links() || install_links(program, self.resolver(self.root_imports(), None))
    }
}

pub(super) struct RootUnits<'a>(Vec<(&'a ArenaUserModule, Arc<PreparedUnit>)>);

impl RootUnits<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The functions a root may call through links, at their verified contracts.
    pub(super) fn links(&self) -> FxHashMap<QualifiedName, LinkContract> {
        Units::links(&self.0)
    }

    /// The modules whose functions a root reaches only through links.
    pub(super) fn linked_modules(&self) -> FxHashSet<String> {
        self.0.iter().map(|(import, _)| import.key.clone()).collect()
    }

    pub(super) fn install(&self, program: &FullProgram) -> bool {
        install_links(program, |namespace| self.0.iter().find(|(import, _)| import.name == namespace).map(|(_, unit)| Arc::clone(unit)))
    }
}

/// Resolves each link of `program` to a function of the unit its namespace
/// names, comparing the contract the program assumed with the one the unit
/// verified: kind, signature, schema expectations, and the identity both
/// programs record for each schema declaration those name.
fn install_links(program: &FullProgram, mut unit_of: impl FnMut(Name) -> Option<Arc<PreparedUnit>>) -> bool {
    let Ok(requirements) = program.link_requirements() else { return false };
    let mut targets = FxHashMap::default();
    for LinkRequirement { function, contract } in requirements {
        let Some(unit) = unit_of(function.namespace) else { return false };
        let Some(export) = unit.exports.get(&function).filter(|export| export.contract == contract) else {
            #[cfg(test)]
            LINKS_REFUSED.with(|count| count.set(count.get() + 1));
            return false;
        };
        let identities = contract.schema_definitions().into_iter().all(|definition| {
            program.owned_schema_identity(definition).is_some_and(|identity| unit.program.owned_schema_identity(definition) == Some(identity))
        });
        if !identities {
            #[cfg(test)]
            LINKS_REFUSED.with(|count| count.set(count.get() + 1));
            return false;
        }
        targets.insert(function, LinkedFunction {
            program: Arc::clone(&unit.program),
            function: LoweredFunctionKey::Qualified(function),
            kind: contract.kind,
            index: export.index,
        });
    }
    program.install_links(targets)
}
