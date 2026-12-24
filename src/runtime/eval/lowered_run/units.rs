//! Units: the verified program of one imported module, prepared once per
//! process and linked into every dynamically loaded module that imports it,
//! or once per check and linked into every root that imports it.
//!
//! A unit holds every function of its module, and the functions of the
//! imports it does not link in turn. It is keyed by the content of its module
//! closure, so two loads that resolve the same files to the same text share
//! it whatever path spelling reached them. A unit is shared only within one
//! workspace: its names belong to that workspace's symbol owner.
//! Only stateless closures become units, so sharing the code shares no
//! module instance: a closure without top-level `let` has nothing to
//! initialize, and a program that never calls `utils.cache` keeps no memo
//! keyed by its identity.
//!
//! Building a unit reads its module, the imports it copies and the modules it
//! links, not what lies below a linked import, so a chain of imports costs
//! its length. An image lists the modules its program names. A unit offers its ground exports whose contracts carry no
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
//!
//! A unit is held to the parsed source the way a warm module is: each
//! offered export's verified contract must be the one its declaration
//! derives, and a unit decoded from an image must record the identities its
//! source derives for every schema it owns. An importer links a function
//! only at the contract its own checker gives the callee. A unit that fails a
//! comparison is not linked again by this process.

use super::super::indexed::full::{FullBuilder, FullProgram, LinkContract, LinkRequirement, LinkedFunction, link_plain_contract, link_plain_types};
use super::super::indexed::full::program_image::{ImageExtent, ModuleImageLayout, SourceDigests, encode_unit_image, load_module_image, unit_image_modules};
use super::super::lower::{CompactRootScope, DeclarationIndex, StdlibLowerLinkage};
use super::super::{ImageProof, LoweredFunctionKey, ProofPolicy};
use crate::prepared_cache::StoredImage;
use crate::prepared_cache::receipt::{self, Store, UnitLookup};
use crate::sema::check::{CheckedCallableContract, CheckedDeclarations, CheckedFunctionKind, CompactDeclOutput};
use crate::sema::types::CallableKind;
use crate::source::{SourceId, SourceMap};
use crate::symbol::{Name, QualifiedName, SymbolOwner};
use crate::syntax::arena::{ArenaProgram, ArenaStmtKind, ArenaUserModule, ExprId, TypeDefId};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

pub(super) struct PreparedUnit {
    key: [u8; 32],
    program: Arc<FullProgram>,
    exports: FxHashMap<QualifiedName, UnitExport>,
}

struct UnitExport {
    contract: LinkContract,
    checked: CheckedCallableContract,
    index: usize,
}

/// The checker's contract of each function of a checked workspace.
pub(in crate::runtime::eval) type CheckedContracts = FxHashMap<(Option<Name>, Name, CallableKind), CheckedCallableContract>;

/// The checked declarations of the workspace a preparation lowers.
#[derive(Clone, Copy)]
pub(super) struct Checked<'c> {
    pub(super) declarations: &'c CompactDeclOutput,
    pub(super) contracts: &'c CheckedContracts,
}

/// Where a unit program came from, which decides how its exports' contracts
/// are established.
#[derive(Clone, Copy)]
enum Origin<'c> {
    /// Decoded from an image: each contract is derived from the source and
    /// the verified program.
    Image,
    /// Lowered from the workspace this process checked: each contract is the
    /// checker's, offered only where it agrees with the contract a later
    /// decode would derive, independently of whether the unit is stored.
    Built { contracts: &'c CheckedContracts },
}

/// The functions an importer calls in one import, by member, and whether it
/// also names one of them as a value.
#[derive(Default)]
struct ImportCalls {
    members: FxHashMap<Name, crate::sema::check::CheckedFunctionTarget>,
    referenced: bool,
}

impl ImportCalls {
    /// Whether a unit could offer every called function: none is named as
    /// a value and each could be an export.
    fn offerable(&self, program: &ArenaProgram, declarations: &CompactDeclOutput) -> bool {
        !self.referenced && self.members.values().all(|target| offerable(program, declarations, target))
    }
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
    link_plain_types(signature.params.iter().map(|parameter| &parameter.ty).chain(std::iter::once(&signature.return_ty)))
}

type CallsBySource = FxHashMap<SourceId, FxHashMap<Name, ImportCalls>>;

/// The units of one workspace, by content key.
///
/// A slot is held while its unit is obtained, so threads that need one unit
/// obtain it once. Obtaining a unit takes only the slots of modules it
/// imports, and module imports are acyclic, so no two threads wait on each
/// other.
pub struct SharedUnits {
    owner: SymbolOwner,
    slots: Mutex<FxHashMap<[u8; 32], Arc<Mutex<UnitSlot>>>>,
}

/// Whether a module has a unit, once that is known.
#[derive(Default)]
enum UnitSlot {
    #[default]
    Unknown,
    Refused,
    Ready(Arc<PreparedUnit>),
}

impl SharedUnits {
    /// No units yet for the modules of `program`'s workspace.
    pub fn new(program: &ArenaProgram) -> Self {
        Self::for_owner(program.symbol_owner().clone())
    }

    fn for_owner(owner: SymbolOwner) -> Self {
        Self { owner, slots: Mutex::default() }
    }

    fn slot(&self, key: &[u8; 32]) -> Arc<Mutex<UnitSlot>> {
        Arc::clone(self.slots.lock().unwrap_or_else(PoisonError::into_inner).entry(*key).or_default())
    }
}

fn dynamic_units() -> &'static Mutex<FxHashMap<Arc<[PathBuf]>, Arc<SharedUnits>>> {
    static UNITS: std::sync::OnceLock<Mutex<FxHashMap<Arc<[PathBuf]>, Arc<SharedUnits>>>> = std::sync::OnceLock::new();
    UNITS.get_or_init(Default::default)
}

/// The units of the dynamic load workspace under `roots` whose names
/// `owner` holds. A workspace that was replaced has a new owner.
pub(super) fn shared_dynamic_units(roots: &Arc<[PathBuf]>, owner: &SymbolOwner) -> Arc<SharedUnits> {
    let mut workspaces = dynamic_units().lock().unwrap_or_else(PoisonError::into_inner);
    let units = workspaces.entry(Arc::clone(roots)).or_insert_with(|| Arc::new(SharedUnits::for_owner(owner.clone())));
    if !units.owner.same_owner(owner) { *units = Arc::new(SharedUnits::for_owner(owner.clone())); }
    Arc::clone(units)
}

/// The checker's contract of each function `declarations` gives one.
pub(in crate::runtime::eval) fn checked_contracts(declarations: &CheckedDeclarations) -> CheckedContracts {
    declarations.functions.values().filter_map(|declaration| {
        let kind = match declaration.kind {
            CheckedFunctionKind::Pure => CallableKind::Pure,
            CheckedFunctionKind::Proc => CallableKind::Proc,
            CheckedFunctionKind::Stream => CallableKind::Stream,
            CheckedFunctionKind::CliMain => return None,
        };
        Some(((declaration.namespace, declaration.name, kind), declaration.callable_contract()?))
    }).collect()
}

/// The program `build` gives for the root `scope` when its imports are the
/// units `shared` holds for every root of the workspace. Each function of an
/// import is verified in the import's unit, or in this program where the
/// import has none. `None` leaves the root to be built with its own copy of
/// every import.
pub(in crate::runtime::eval) fn build_sharing_units<E>(
    program: &ArenaProgram, sources: &Arc<SourceMap>, shared: &SharedUnits, byte_script_arguments: bool,
    declarations: &CompactDeclOutput, contracts: &CheckedContracts, root: SourceId, scope: &CompactRootScope<'_>,
    build: impl Fn(&CompactRootScope<'_>) -> Result<FullProgram, E>,
) -> Option<FullProgram> {
    let units = Units::new(program, sources, shared, byte_script_arguments, None);
    let checked = Checked { declarations, contracts };
    let whole = scope.user_modules()
        .filter(|key| units.modules.get(*key).is_none_or(|module| units.unit(module, Some(checked)).is_none()))
        .collect::<Vec<_>>();
    units.build_root(root, checked, scope, &whole, build).ok()
}

#[cfg(test)]
thread_local! {
    pub(super) static UNITS_VERIFIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static MODULES_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static LINKS_REFUSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The units one preparation links, drawn from the process table, the cache,
/// or built from the importer's checked declarations.
pub(super) struct Units<'a> {
    program: &'a ArenaProgram,
    sources: &'a Arc<SourceMap>,
    shared: &'a SharedUnits,
    byte_script_arguments: bool,
    cache: Option<&'a crate::prepared_cache::PreparedCache>,
    modules: FxHashMap<&'a str, &'a ArenaUserModule>,
    schemas: super::SourceSchemas<'a>,
    lookups: RefCell<Vec<UnitLookup>>,
    module_imports: RefCell<FxHashMap<&'a str, std::rc::Rc<[&'a ArenaUserModule]>>>,
    text_digests: RefCell<FxHashMap<SourceId, Option<[u8; 32]>>>,
    keys: RefCell<FxHashMap<&'a str, Option<[u8; 32]>>>,
    calls: std::cell::OnceCell<CallsBySource>,
    index: std::cell::OnceCell<std::rc::Rc<DeclarationIndex>>,
    declaring_modules: std::cell::OnceCell<DeclaringModules<'a>>,
}

/// The module that owns each source and schema declaration.
struct DeclaringModules<'a> {
    sources: FxHashMap<SourceId, &'a ArenaUserModule>,
    schemas: FxHashMap<TypeDefId, &'a ArenaUserModule>,
}

impl<'a> Units<'a> {
    pub(super) fn new(
        program: &'a ArenaProgram, sources: &'a Arc<SourceMap>, shared: &'a SharedUnits,
        byte_script_arguments: bool, cache: Option<&'a crate::prepared_cache::PreparedCache>,
    ) -> Self {
        let modules = program.modules.iter().filter(|module| !module.internal).map(|module| (module.key.as_str(), module)).collect();
        let schemas = super::SourceSchemas { source: program, constructors: std::cell::OnceCell::new(), wire_enums: std::cell::OnceCell::new(), verified: std::cell::RefCell::default() };
        Self { program, sources, shared, byte_script_arguments, cache, modules, schemas, lookups: RefCell::default(),
            module_imports: RefCell::default(), text_digests: RefCell::default(), keys: RefCell::default(), calls: std::cell::OnceCell::new(),
            index: std::cell::OnceCell::new(), declaring_modules: std::cell::OnceCell::new() }
    }

    /// Counts the units this preparation obtained, once it has succeeded.
    pub(super) fn record(&self) {
        receipt::units(self.lookups.take());
    }

    /// Keeps a unit that failed a link comparison from being linked again.
    fn refuse(&self, unit: &PreparedUnit) {
        #[cfg(test)]
        LINKS_REFUSED.with(|count| count.set(count.get() + 1));
        *self.shared.slot(&unit.key).lock().unwrap_or_else(PoisonError::into_inner) = UnitSlot::Refused;
    }

    /// The user modules a statement range imports, in statement order.
    fn imports(&self, statements: impl Iterator<Item = crate::syntax::arena::StmtId>) -> Vec<&'a ArenaUserModule> {
        let mut imports = Vec::new();
        for statement in statements {
            let statement = self.program.arena.core_stmt_id(statement);
            let ArenaStmtKind::Use(use_id) = self.program.arena.stmt_kind(statement) else { continue };
            if let Some(module) = self.program.arena.use_stmt(use_id).resolved.as_deref().and_then(|key| self.modules.get(key))
                && !imports.iter().any(|known: &&ArenaUserModule| std::ptr::eq(*known, *module))
            {
                imports.push(*module);
            }
        }
        imports
    }

    fn imports_of(&self, module: &'a ArenaUserModule) -> std::rc::Rc<[&'a ArenaUserModule]> {
        if let Some(imports) = self.module_imports.borrow().get(module.key.as_str()) { return std::rc::Rc::clone(imports); }
        let imports: std::rc::Rc<[_]> = self.imports(self.program.module_statements(module)).into();
        self.module_imports.borrow_mut().insert(module.key.as_str(), std::rc::Rc::clone(&imports));
        imports
    }

    fn declaring_modules(&self) -> &DeclaringModules<'a> {
        self.declaring_modules.get_or_init(|| {
            let mut declaring = DeclaringModules { sources: FxHashMap::default(), schemas: FxHashMap::default() };
            for &module in self.modules.values() {
                declaring.sources.insert(module.source_id, module);
                for definition in ModuleImageLayout::for_unit(self.program, &[module]).definitions() { declaring.schemas.insert(definition, module); }
            }
            declaring
        })
    }

    /// The digests and layout of an image over `modules`.
    fn image_closure(&self, modules: &[&'a ArenaUserModule]) -> Option<(SourceDigests, ModuleImageLayout)> {
        let digests = modules.iter().map(|module| Some((module.key.clone(), self.text_digest(module.source_id)?))).collect::<Option<Vec<_>>>()?;
        Some((digests, ModuleImageLayout::for_unit(self.program, modules)))
    }

    /// The modules a unit program of `root` names, `root` first and the rest
    /// by key. `None` when one is outside the closure the unit's key covers.
    fn named_modules(&self, root: &'a ArenaUserModule, extent: &ImageExtent) -> Option<Vec<&'a ArenaUserModule>> {
        let declaring = self.declaring_modules();
        let mut named = FxHashMap::default();
        for module in extent.sources.iter().map(|source| declaring.sources.get(source))
            .chain(extent.definitions.iter().map(|definition| declaring.schemas.get(definition)))
        {
            let module = *module?;
            named.insert(module.key.as_str(), module);
        }
        named.remove(root.key.as_str());
        let imports = self.imports_of(root);
        if !named.values().all(|module| imports.iter().any(|import| std::ptr::eq(*import, *module))) {
            let closure = self.closure(root, &FxHashSet::default()).into_iter().map(std::ptr::from_ref).collect::<FxHashSet<_>>();
            if !named.values().all(|module| closure.contains(&std::ptr::from_ref(*module))) { return None; }
        }
        let mut modules = named.into_values().collect::<Vec<_>>();
        modules.sort_unstable_by(|left, right| left.key.cmp(&right.key));
        modules.insert(0, root);
        Some(modules)
    }

    /// The stored program of `module`'s unit, over the modules its image names.
    fn decode(&self, module: &'a ArenaUserModule, stored: &StoredImage, policy: ProofPolicy<'_>) -> Option<(FullProgram, ImageProof)> {
        let modules = unit_image_modules(stored.image()).ok()?.into_iter().map(|key| self.modules.get(key).copied()).collect::<Option<Vec<_>>>()?;
        if !modules.first().is_some_and(|root| std::ptr::eq(*root, module)) { return None; }
        let (digests, layout) = self.image_closure(&modules)?;
        load_module_image(stored.image(), stored.proof(), self.sources, &digests, &self.shared.owner, &Arc::new(layout), policy)
    }

    /// The schemas the checked contracts of `module`'s functions name.
    fn exported_schemas(&self, module: &ArenaUserModule, contracts: &CheckedContracts) -> FxHashSet<TypeDefId> {
        let mut schemas = FxHashSet::default();
        for statement in self.program.module_statements(module) {
            let statement = self.program.arena.core_stmt_id(statement);
            let ArenaStmtKind::Export(inner) = self.program.arena.stmt_kind(statement) else { continue };
            let (definition, kind) = match self.program.arena.stmt_kind(self.program.arena.core_stmt_id(inner)) {
                ArenaStmtKind::PureDef(definition) => (definition, CallableKind::Pure),
                ArenaStmtKind::ProcDef(definition) => (definition, CallableKind::Proc),
                _ => continue,
            };
            let Some(contract) = contracts.get(&(Some(module.name), self.program.arena.function_def(definition).name, kind)) else { continue };
            schemas.extend(crate::sema::check::scheme_schema_definitions(contract.scheme()));
        }
        schemas
    }

    fn module_imports(&self, module: &'a ArenaUserModule) -> Vec<&'a ArenaUserModule> {
        self.imports_of(module).to_vec()
    }

    fn text_digest(&self, source: SourceId) -> Option<[u8; 32]> {
        *self.text_digests.borrow_mut().entry(source)
            .or_insert_with(|| self.sources.get(source).map(|file| *blake3::hash(file.text().as_bytes()).as_bytes()))
    }

    pub(super) fn root_imports(&self) -> Vec<&'a ArenaUserModule> {
        self.imports(self.program.arena.stmt_ids(self.program.statements))
    }

    /// `root` and every module it reaches through imports without passing
    /// through a module of `linked`.
    fn closure(&self, root: &'a ArenaUserModule, linked: &FxHashSet<String>) -> Vec<&'a ArenaUserModule> {
        let mut closure = vec![root];
        let mut seen = FxHashSet::from_iter([std::ptr::from_ref(root)]);
        let mut next = 0;
        while let Some(&module) = closure.get(next) {
            next += 1;
            #[cfg(test)]
            MODULES_VISITED.with(|count| count.set(count.get() + 1));
            if linked.contains(&module.key) { continue; }
            for &import in self.imports_of(module).iter() {
                if seen.insert(std::ptr::from_ref(import)) {
                    closure.push(import);
                }
            }
        }
        closure
    }

    /// A module has no module state when it declares only imports,
    /// constants, types, errors and functions.
    fn stateless(&self, module: &ArenaUserModule) -> bool {
        self.program.module_statements(module).all(|statement| {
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
        })
    }

    /// The content key of a module's closure, or `None` where some module of
    /// the closure has module state: the module's key and text, and the key
    /// and closure key of each of its imports. Module imports are acyclic, so
    /// the key determines the key, text and import resolution of every
    /// module in the closure.
    fn key(&self, module: &'a ArenaUserModule) -> Option<[u8; 32]> {
        if let Some(key) = self.keys.borrow().get(module.key.as_str()) { return *key; }
        let key = self.stateless(module).then(|| {
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"xsh unit closure v2\0");
            hasher.update(&[u8::from(self.byte_script_arguments)]);
            hasher.update(&(module.key.len() as u64).to_le_bytes());
            hasher.update(module.key.as_bytes());
            hasher.update(&self.text_digest(module.source_id)?);
            for &import in self.imports_of(module).iter() {
                hasher.update(&(import.key.len() as u64).to_le_bytes());
                hasher.update(import.key.as_bytes());
                hasher.update(&self.key(import)?);
            }
            Some(*hasher.finalize().as_bytes())
        }).flatten();
        self.keys.borrow_mut().insert(module.key.as_str(), key);
        key
    }

    /// The unit of `module`. Without `checked` only a shared or stored unit
    /// is available.
    pub(super) fn unit(&self, module: &'a ArenaUserModule, checked: Option<Checked<'_>>) -> Option<Arc<PreparedUnit>> {
        let key = self.key(module)?;
        let slot = self.shared.slot(&key);
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        match &*slot {
            UnitSlot::Ready(unit) => {
                self.lookups.borrow_mut().push(UnitLookup::Shared);
                return Some(Arc::clone(unit));
            }
            UnitSlot::Refused => return None,
            UnitSlot::Unknown => {}
        }
        let entry = self.cache.map(|cache| cache.unit_entry(&key));
        if let Some(entry) = &entry
            && let Ok(stored) = entry.read_unit_image()
            && let Some((program, proof)) = self.decode(module, &stored, entry.proof_policy())
            && let Some((unit, true)) = self.finish(key, module, program, Origin::Image, self.resolver(self.module_imports(module), checked))
        {
            entry.keep_proof(&stored, proof);
            self.lookups.borrow_mut().push(UnitLookup::Hit);
            *slot = UnitSlot::Ready(Arc::clone(&unit));
            return Some(unit);
        }
        let checked = checked?;
        let declarations = checked.declarations;
        let unlinked = CompactRootScope::unit(
            self.exported_schemas(module, checked.contracts),
            std::rc::Rc::clone(self.index.get_or_init(|| std::rc::Rc::new(DeclarationIndex::new(self.program, declarations)))),
        );
        let reach = |candidates| unlinked.clone().reachable_linking(
            self.program, &declarations.bodies, self.sources, &[&module.key], Some(&|linked: &FxHashSet<String>| self.closure(module, linked)), candidates,
        );
        let (linked, reached) = self.linked(module.source_id, self.module_imports(module), checked, None, reach);
        let build = |scope: CompactRootScope<'_>| {
            let text = self.sources.get(module.source_id)?.text();
            FullBuilder::build_compact_with_scope(
                self.program, declarations, text, Arc::clone(self.sources), module.source_id, false, StdlibLowerLinkage::External, &scope,
            ).ok()
        };
        let built = build(reached.with_links(Self::links(&linked)))
            .or_else(|| if linked.is_empty() { None } else { build(reach(FxHashSet::default())) });
        let finished = built.and_then(|program| {
            self.finish(key, module, program, Origin::Built { contracts: checked.contracts }, |namespace| linked.iter().find(|(import, _)| import.name == namespace).map(|(_, unit)| Arc::clone(unit)))
        });
        let Some((unit, held)) = finished else {
            *slot = UnitSlot::Refused;
            return None;
        };
        let store = match &entry {
            Some(_) if !held => Store::Declined,
            Some(entry) => match encode_unit_image(&unit.program, |extent| self.image_closure(&self.named_modules(module, extent)?)) {
                Ok(bytes) if entry.store_unit_image(&bytes) => Store::Stored,
                Ok(_) => Store::Failed,
                Err(_) => Store::Declined,
            },
            None => Store::Unattempted,
        };
        self.lookups.borrow_mut().push(UnitLookup::Built(store));
        *slot = UnitSlot::Ready(Arc::clone(&unit));
        Some(unit)
    }

    /// Links a verified unit program to its imports and collects the
    /// functions it offers to importers: those whose verified contract is the
    /// one their declaration derives. Also says whether every candidate export
    /// was held to its declaration; a unit decoded from an image that is not,
    /// or whose schema identities its source does not derive, is refused.
    fn finish(
        &self, key: [u8; 32], module: &ArenaUserModule, program: FullProgram, origin: Origin<'_>,
        unit_of: impl FnMut(Name) -> Option<Arc<PreparedUnit>>,
    ) -> Option<(Arc<PreparedUnit>, bool)> {
        #[cfg(test)]
        UNITS_VERIFIED.with(|count| count.set(count.get() + 1));
        if program.calls_utils_cache() { return None; }
        if matches!(origin, Origin::Image) && self.schemas.identities(&program, program.owned_schema_definitions()).is_none() { return None; }
        let program = Arc::new(program);
        if !self.install(&program, unit_of) {
            return None;
        }
        let mut exports = FxHashMap::default();
        let mut held = true;
        for statement in self.program.module_statements(module) {
            let statement = self.program.arena.core_stmt_id(statement);
            let ArenaStmtKind::Export(inner) = self.program.arena.stmt_kind(statement) else { continue };
            let (definition, kind) = match self.program.arena.stmt_kind(self.program.arena.core_stmt_id(inner)) {
                ArenaStmtKind::PureDef(definition) => (definition, CallableKind::Pure),
                ArenaStmtKind::ProcDef(definition) => (definition, CallableKind::Proc),
                _ => continue,
            };
            let definition = self.program.arena.function_def(definition);
            let function = QualifiedName::new(module.name, definition.name);
            let key = LoweredFunctionKey::Qualified(function);
            let Some(index) = program.function_view(key, kind).ok().flatten().map(|view| view.index()) else {
                held = false;
                continue;
            };
            if !program.function_is_ground(index) { continue; }
            let Some((parameters, result)) = program.verified_ground_schemas(key, kind) else { continue };
            let Some(sig) = program.verified_callable_type(key, kind).filter(|sig| link_plain_contract(kind, sig) && sig.params.len() == parameters.len()) else { continue };
            let derived = || super::derived_ground_contract(&program, &self.schemas, key, Some(module.name), kind, definition);
            let checked = match origin {
                Origin::Image => derived(),
                Origin::Built { contracts } => contracts.get(&(Some(module.name), definition.name, kind)).cloned()
                    .filter(|checked| derived().as_ref() == Some(checked)),
            };
            let Some(checked) = checked else {
                held = false;
                continue;
            };
            exports.insert(function, UnitExport { contract: LinkContract { kind, sig, parameters, result }, checked, index });
        }
        Some((Arc::new(PreparedUnit { key, program, exports }), held))
    }

    /// The functions each source of the checked workspace calls in each
    /// module, and whether every one of them may be offered by that module's
    /// unit. A module a source names a function of as a value is never linked.
    /// The dynamic root may discard demand from tests it will not lower. Its
    /// filtered calls never enter the workspace table used by recursive units.
    fn collect_calls(&self, declarations: &CompactDeclOutput, root: Option<(SourceId, &FxHashSet<ExprId>)>) -> CallsBySource {
        let mut calls = CallsBySource::default();
        for (&id, target) in &declarations.bodies.selected_function_calls {
            let Some(namespace) = target.namespace else { continue };
            let source = self.program.arena.expr_span(id).source_id;
            if root.is_some_and(|(root, omitted)| source != root || omitted.contains(&id)) { continue; }
            calls.entry(source).or_default().entry(namespace).or_default().members.insert(target.name, *target);
        }
        for (span, (target, _)) in &declarations.bodies.selected_function_references {
            if root.is_some_and(|(root, _)| span.source_id != root) { continue; }
            if let Some(namespace) = target.namespace {
                calls.entry(span.source_id).or_default().entry(namespace).or_default().referenced = true;
            }
        }
        calls
    }

    /// The units of the imports `importer` links: those it calls into whose
    /// every called function the unit offers at the contract the checker
    /// gives that function. A unit is obtained only for a stateless import
    /// whose called functions could be offered and that the scope `reach`
    /// links, given the keys of all such imports: one the importer's
    /// reachable code never names as a value. The scope returned links
    /// exactly the imports returned.
    fn linked<'s>(
        &self, importer: SourceId, imports: Vec<&'a ArenaUserModule>, checked: Checked<'_>,
        omitted_root_calls: Option<&FxHashSet<ExprId>>,
        reach: impl Fn(FxHashSet<String>) -> CompactRootScope<'s>,
    ) -> (Vec<(&'a ArenaUserModule, Arc<PreparedUnit>)>, CompactRootScope<'s>) {
        let root_calls;
        let calls = if let Some(omitted) = omitted_root_calls.filter(|calls| !calls.is_empty()) {
            root_calls = self.collect_calls(checked.declarations, Some((importer, omitted)));
            &root_calls
        } else {
            self.calls.get_or_init(|| self.collect_calls(checked.declarations, None))
        };
        let Some(calls) = calls.get(&importer) else { return (Vec::new(), reach(FxHashSet::default())) };
        let offered = imports.into_iter().filter_map(|import| {
            let called = calls.get(&import.name).filter(|called| called.offerable(self.program, checked.declarations))?;
            self.key(import).map(|_| (import, called))
        }).collect::<Vec<_>>();
        if offered.is_empty() { return (Vec::new(), reach(FxHashSet::default())); }
        let reached = reach(offered.iter().map(|(import, _)| import.key.clone()).collect());
        let mut linked = offered.into_iter().filter(|(import, _)| reached.linked_modules().contains(&import.key)).filter_map(|(import, called)| {
            let unit = self.unit(import, Some(checked))?;
            let exports = called.members.keys().map(|member| unit.exports.get(&QualifiedName::new(import.name, *member)).map(|export| (*member, export)))
                .collect::<Option<Vec<_>>>()?;
            if !exports.iter().all(|(member, export)| checked.contracts.get(&(Some(import.name), *member, export.contract.kind)) == Some(&export.checked)) {
                self.refuse(&unit);
                return None;
            }
            Some((import, unit))
        }).collect::<Vec<_>>();
        if linked.len() == reached.linked_modules().len() { return (linked, reached); }
        let reached = reach(linked.iter().map(|(import, _)| import.key.clone()).collect());
        linked.retain(|(import, _)| reached.linked_modules().contains(&import.key));
        (linked, reached)
    }

    /// Obtains the unit of an import by namespace, once per namespace.
    fn resolver<'c>(&'c self, imports: Vec<&'a ArenaUserModule>, checked: Option<Checked<'c>>) -> impl FnMut(Name) -> Option<Arc<PreparedUnit>> + 'c {
        let mut units = FxHashMap::default();
        move |namespace| units.entry(namespace).or_insert_with(|| {
            let module = imports.iter().find(|module| module.name == namespace)?;
            self.unit(module, checked)
        }).clone()
    }

    fn links(imports: &[(&ArenaUserModule, Arc<PreparedUnit>)]) -> FxHashMap<QualifiedName, LinkContract> {
        imports.iter().flat_map(|(_, unit)| unit.exports.iter().map(|(function, export)| (*function, export.contract.clone()))).collect()
    }

    /// The program `build` gives for the functions a root reaches and all
    /// those of the modules `whole`, by key. It calls the units of the
    /// root's imports, built from its checked declarations where no shared or
    /// stored unit exists, and copies an import no unit can serve.
    pub(super) fn build_root<E>(
        &self, root: SourceId, checked: Checked<'_>, scope: &CompactRootScope<'_>, whole: &[&str],
        build: impl Fn(&CompactRootScope<'_>) -> Result<FullProgram, E>,
    ) -> Result<FullProgram, E> {
        let bodies = &checked.declarations.bodies;
        let reach = |candidates| scope.clone().reachable_linking(self.program, bodies, self.sources, whole, None, candidates);
        let imports = self.imports(self.program.arena.stmt_ids(scope.root_statements()));
        let omitted = scope.omitted_root_test_calls(self.program, bodies);
        let (linked, reached) = self.linked(root, imports, checked, Some(&omitted), reach);
        if linked.is_empty() { return build(&reached); }
        if let Ok(program) = build(&reached.with_links(Self::links(&linked)))
            && self.install(&program, |namespace| linked.iter().find(|(import, _)| import.name == namespace).map(|(_, unit)| Arc::clone(unit)))
        {
            return Ok(program);
        }
        build(&reach(FxHashSet::default()))
    }

    /// Installs the targets of a root program's links from shared or stored
    /// units. False when a unit is unavailable or does not provide a
    /// function at the contract the program was verified against.
    pub(super) fn link_root(&self, program: &FullProgram) -> bool {
        !program.has_links() || self.install(program, self.resolver(self.root_imports(), None))
    }

    /// Resolves each link of `program` to a function of the unit its
    /// namespace names, comparing the contract the program assumed with the
    /// one the unit verified: kind, signature, schema expectations, and the
    /// identity both programs record for each schema declaration those name.
    /// A unit that disagrees is refused.
    fn install(&self, program: &FullProgram, mut unit_of: impl FnMut(Name) -> Option<Arc<PreparedUnit>>) -> bool {
        let Ok(requirements) = program.link_requirements() else { return false };
        let mut targets = FxHashMap::default();
        for LinkRequirement { function, contract } in requirements {
            let Some(unit) = unit_of(function.namespace) else { return false };
            let export = unit.exports.get(&function).filter(|export| export.contract == contract && contract.schema_definitions().into_iter().all(|definition| {
                program.owned_schema_identity(definition).is_some_and(|identity| unit.program.owned_schema_identity(definition) == Some(identity))
            }));
            let Some(export) = export else {
                self.refuse(&unit);
                return false;
            };
            targets.insert(function, LinkedFunction {
                program: Arc::clone(&unit.program),
                function: LoweredFunctionKey::Qualified(function),
                kind: contract.kind,
                index: export.index,
            });
        }
        program.install_links(targets)
    }
}

/// Gives each export of every unit shared under `roots` the checked contract
/// of the next export of its unit, in name order.
#[cfg(test)]
pub(super) fn forge_shared_contracts(roots: &Arc<[PathBuf]>) {
    let workspaces = dynamic_units().lock().unwrap_or_else(PoisonError::into_inner);
    let slots = workspaces.get(roots).expect("units for the roots").slots.lock().unwrap_or_else(PoisonError::into_inner);
    for slot in slots.values() {
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let UnitSlot::Ready(unit) = &mut *slot else { continue };
        let mut names = unit.exports.keys().copied().collect::<Vec<_>>();
        names.sort_by(|left, right| left.member.as_str().cmp(&right.member.as_str()));
        assert!(names.len() > 1, "the unit offers two exports");
        let exports = names.iter().enumerate().map(|(position, name)| {
            let export = &unit.exports[name];
            let checked = unit.exports[&names[(position + 1) % names.len()]].checked.clone();
            (*name, UnitExport { contract: export.contract.clone(), checked, index: export.index })
        }).collect();
        *unit = Arc::new(PreparedUnit { key: unit.key, program: Arc::clone(&unit.program), exports });
    }
}
