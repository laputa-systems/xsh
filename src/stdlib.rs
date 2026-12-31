//! Compile-time catalog of embedded XSH standard-library implementations.
//!
//! Public standard-module entries are declared in `xsh_registry`; an entry may
//! bind its implementation to one of the embedded modules catalogued here
//! instead of a native `RuntimeOp` body. The catalog is a fixed compile-time
//! table — it never scans a directory, reads the environment, or consults the
//! filesystem when the executable runs, and no installed stdlib tree is
//! required.
//!
//! `include_str!` embeds each source and makes Cargo rebuild tracking cover
//! every embedded file. [`CATALOG`] contains one entry per retained identity;
//! the tests below check binding reachability and uniqueness.

use crate::modules::api_spec;
use crate::modules::signature::RuntimeOp;
use crate::symbol::Name;
use crate::syntax::arena::{ArenaCommand, ArenaExprKind, AstArena, CommandStmtId, ExprId};
use std::collections::BTreeSet;

/// A function whose body the runtime provides as a private representation
/// operation.
///
/// The embedded source still declares the function, so its signature is
/// checked with the module and callers bind arguments against it normally.
/// Lowering replaces every call with the operation, and the declared body
/// exists only to give the signature a shape: it is written so that reaching
/// it raises, and it can never be reached because every call site is
/// rewritten.
///
/// Access is narrow by construction: a call is rewritten only when the
/// enclosing function belongs to this very module, and the module's namespace
/// is a spelling no XSH identifier can produce.
pub(crate) struct StdlibBridge {
    /// Function identity inside the owning implementation module.
    pub(crate) function: &'static str,
    /// The private runtime operation the function lowers to.
    pub(crate) op: RuntimeOp,
    pub(crate) contract: fn() -> crate::sema::types::TypedCallable,
}

/// One embedded implementation module.
pub(crate) struct StdlibModule {
    /// Stable internal identity used by registry implementation bindings.
    pub(crate) identity: &'static str,
    /// Presentation-only diagnostic label. Never identity or authority.
    pub(crate) label: &'static str,
    /// Embedded UTF-8 implementation source.
    pub(crate) source: &'static str,
    /// Functions in this module whose bodies the runtime provides.
    pub(crate) bridges: &'static [StdlibBridge],
}

pub(crate) const CATALOG: &[StdlibModule] = &[
    StdlibModule {
        identity: "hash",
        label: "<xsh-stdlib:hash>",
        bridges: &[],
        source: include_str!("../stdlib/hash.xsh"),
    },
    StdlibModule {
        identity: "json",
        label: "<xsh-stdlib:json>",
        source: include_str!("../stdlib/json.xsh"),
        bridges: &[StdlibBridge {
            function: "type_name",
            op: RuntimeOp::BridgeTypeName,
            contract: || crate::sema::types::TypedCallable {
                kind: crate::sema::types::CallableKind::Pure,
                sig: crate::sema::types::CallableType {
                    params: vec![crate::sema::types::CallableParamType {
                        name: Name::intern("value"),
                        ty: crate::sema::types::Type::Any,
                        defaulted: false,
                        rest: false,
                    }],
                    return_ty: Box::new(crate::sema::types::Type::Str),
                    effects: crate::sema::types::CallableEffects::unknown(),
                },
            },
        }],
    },
    StdlibModule {
        identity: "process",
        label: "<xsh-stdlib:process>",
        bridges: &[],
        source: include_str!("../stdlib/process.xsh"),
    },
    StdlibModule {
        identity: "sqlite",
        label: "<xsh-stdlib:sqlite>",
        bridges: &[],
        source: include_str!("../stdlib/sqlite.xsh"),
    },
    StdlibModule {
        identity: "template",
        label: "<xsh-stdlib:template>",
        bridges: &[],
        source: include_str!("../stdlib/template.xsh"),
    },
    StdlibModule {
        identity: "tui",
        label: "<xsh-stdlib:tui>",
        bridges: &[],
        source: include_str!("../stdlib/tui.xsh"),
    },
    StdlibModule {
        identity: "unix",
        label: "<xsh-stdlib:unix>",
        bridges: &[StdlibBridge {
            function: "replay_installed",
            op: RuntimeOp::BridgeUnixReplayInstalled,
            contract: || crate::sema::types::TypedCallable {
                kind: crate::sema::types::CallableKind::Proc,
                sig: crate::sema::types::CallableType {
                    params: vec![],
                    return_ty: Box::new(crate::sema::types::Type::Bool),
                    effects: crate::sema::types::CallableEffects::finite([]),
                },
            },
        }],
        source: include_str!("../stdlib/unix.xsh"),
    },
];

/// A library whose source every executable carries and a program imports with
/// `use stdlib.NAME`. It is ordinary user-level XSH: unlike a [`CATALOG`]
/// module it binds no public entry and gets no private bridge.
pub struct StdlibLibrary {
    pub(crate) name: &'static str,
    /// Its source name and module key, which no file can have.
    pub key: &'static str,
    pub source: &'static str,
}

const LIBRARIES: &[StdlibLibrary] = &[
    StdlibLibrary {
        name: "fuzzy",
        key: "<xsh-library:fuzzy>",
        source: include_str!("../stdlib/fuzzy.xsh"),
    },
    StdlibLibrary {
        name: "git",
        key: "<xsh-library:git>",
        source: include_str!("../stdlib/git.xsh"),
    },
    StdlibLibrary {
        name: "github",
        key: "<xsh-library:github>",
        source: include_str!("../stdlib/github.xsh"),
    },
    StdlibLibrary {
        name: "html",
        key: "<xsh-library:html>",
        source: include_str!("../stdlib/html.xsh"),
    },
    StdlibLibrary {
        name: "redact",
        key: "<xsh-library:redact>",
        source: include_str!("../stdlib/redact.xsh"),
    },
    StdlibLibrary {
        name: "search",
        key: "<xsh-library:search>",
        source: include_str!("../stdlib/search.xsh"),
    },
    StdlibLibrary {
        name: "source_count",
        key: "<xsh-library:source_count>",
        source: include_str!("../stdlib/source_count.xsh"),
    },
    StdlibLibrary {
        name: "zip",
        key: "<xsh-library:zip>",
        source: include_str!("../stdlib/zip.xsh"),
    },
];

/// The library an import path names, if XSH ships it.
pub(crate) fn imported_library(path: &[Name]) -> Option<&'static StdlibLibrary> {
    let [root, name] = path else { return None };
    if *root != "stdlib" { return None; }
    LIBRARIES.iter().find(|library| *name == library.name)
}

/// Every library name, for tests that must cover the whole table.
#[cfg(test)]
pub(crate) fn library_names() -> impl Iterator<Item = &'static str> {
    LIBRARIES.iter().map(|library| library.name)
}

/// The library with this module key.
pub fn library_by_key(key: &str) -> Option<&'static StdlibLibrary> {
    LIBRARIES.iter().find(|library| library.key == key)
}

/// Look up an embedded module by its internal identity.
pub(crate) fn find(identity: &str) -> Option<&'static StdlibModule> {
    CATALOG.iter().find(|module| module.identity == identity)
}

/// Fixture coverage for the remaining embedded uptime text policy.
///
/// Test-only: the fixture drives the helper through the compiled catalog.
#[cfg(test)]
mod embedded_fixture_tests;

/// The embedded module a reserved internal namespace spelling names.
pub(crate) fn find_by_namespace(namespace: &str) -> Option<&'static StdlibModule> {
    let identity = namespace.strip_prefix("<xsh-stdlib:")?.strip_suffix('>')?;
    find(identity)
}

/// Whether an operation is a private embedded-module bridge.
///
/// These operations are not bound to any public entry; a program reaches one
/// only through the lowering rewrite inside the module that declares it.
pub(crate) fn is_private_bridge_op(op: RuntimeOp) -> bool {
    CATALOG.iter().any(|module| module.bridges.iter().any(|bridge| bridge.op == op))
}

pub(crate) fn bridge_contract(op: RuntimeOp) -> Option<crate::sema::types::TypedCallable> {
    CATALOG.iter().flat_map(|module| module.bridges).find(|bridge| bridge.op == op)
        .map(|bridge| (bridge.contract)())
}

/// Whether `module` declares a bridge that lowers to `op`.
pub(crate) fn declares_bridge_op(module: &'static StdlibModule, op: RuntimeOp) -> bool {
    module.bridges.iter().any(|bridge| bridge.op == op)
}

/// The private operation a bridge function in `module` lowers to.
pub(crate) fn bridge_op(module: &'static StdlibModule, function: &str) -> Option<RuntimeOp> {
    module
        .bridges
        .iter()
        .find(|bridge| bridge.function == function)
        .map(|bridge| bridge.op)
}

/// The internal arena namespace for an embedded module identity.
///
/// The spelling is deliberately unrepresentable as an XSH identifier so user
/// source, `use` paths, and module search roots cannot name an internal module
/// or capture its helpers.
pub(crate) fn namespace_text(identity: &str) -> String {
    format!("<xsh-stdlib:{identity}>")
}

/// Preparation counters for the standard-library architecture tests.
///
/// The counters observe only crate-internal preparation work, so they are
/// compiled behind the existing `native-tests` feature rather than shipped as a
/// public instrumentation switch.
#[cfg(feature = "native-tests")]
pub mod counters {
    use std::cell::Cell;

    thread_local! {
        static PARSED_MODULES: Cell<usize> = const { Cell::new(0) };
    }

    /// Embedded modules parsed on this thread since the last [`reset`].
    ///
    /// The count is thread-local because preparation happens on the calling
    /// thread and the architecture tests run in parallel with each other.
    pub fn parsed_modules() -> usize {
        PARSED_MODULES.with(Cell::get)
    }

    /// Restart the count. Tests that measure one preparation call this first.
    pub fn reset() {
        PARSED_MODULES.with(|count| count.set(0));
    }

    pub(crate) fn record_parsed_module() {
        PARSED_MODULES.with(|count| count.set(count.get() + 1));
    }
}

/// Embedded implementation modules a parsed program can reach.
///
/// Selection is conservative and syntactic: any mention of a public spelling
/// that a script-backed entry owns counts, including dead code, callable
/// references, and command forms. Over-selection only prepares an
/// implementation that the program never calls; under-selection would be a
/// preparation defect.
///
/// A referenced user-code loading route can reach any standard entry after
/// execution starts, so it forces the complete applicable set.
pub(crate) fn required_modules(arena: &AstArena) -> Vec<&'static str> {
    let mut needed: BTreeSet<&'static str> = BTreeSet::new();
    if arena_uses_dynamic_module_load(arena) {
        // The catalog includes sources for other targets. A module loaded at
        // runtime can reach every binding on this target, but it cannot reach
        // an embedded source with no target-bound public entry.
        return api_spec()
            .script_impls()
            .into_iter()
            .map(|(_, _, script)| script.module)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    // An identifier that qualifies a field is resolved through that field, so
    // it is not also a bare mention of the module: `env.get` is the native
    // `get`, and must not select the module for its script-backed neighbours.
    let mut qualified_bases: BTreeSet<usize> = BTreeSet::new();
    for index in 0..arena.expr_tags.len() {
        if let ArenaExprKind::Field { base, .. } = arena.expr(ExprId::from_index(index)).kind {
            qualified_bases.insert(base.index());
        }
    }
    for index in 0..arena.expr_tags.len() {
        let id = ExprId::from_index(index);
        let expr = arena.expr(id);
        match expr.kind {
            ArenaExprKind::Ident(module) => {
                if qualified_bases.contains(&index) {
                    continue;
                }
                collect_module_mentions(&mut needed, &module.as_str());
            }
            ArenaExprKind::Field { base, name } => {
                if let ArenaExprKind::Ident(module) = arena.expr(base).kind {
                    collect_qualified_mention(&mut needed, &module.as_str(), &name.as_str());
                }
            }
            _ => {}
        }
    }
    for index in 0..arena.command_stmts.len() {
        let ArenaCommand::Proc { name, .. } =
            arena.command_stmt(CommandStmtId::from_index(index)).command
        else {
            continue;
        };
        match name.as_str().as_str().split_once('.') {
            Some((module, api)) => collect_qualified_mention(&mut needed, module, api),
            None => collect_module_mentions(&mut needed, &name.as_str()),
        }
    }
    needed.into_iter().collect()
}

/// Whether the program can load user code after execution starts.
///
/// Only the `module.load` entry is a loading route, and only under a spelling
/// that names the `module` standard module: the program's own binding for that
/// name, whether written directly or introduced by `use module as …`. A local
/// variable or a record field that happens to be called `load` or `module` is
/// not a loading route, and treating one as such charges the program for the
/// whole embedded catalog.
fn arena_uses_dynamic_module_load(arena: &AstArena) -> bool {
    let mut loaders: BTreeSet<Name> = BTreeSet::new();
    loaders.insert(Name::intern("module"));
    for use_stmt in &arena.use_stmts {
        // `use module as alias` binds another spelling for the same module.
        let mut names = arena.names(use_stmt.path);
        match names.next() {
            Some(name) if name == "module" => {}
            _ => continue,
        }
        if let Some(alias) = use_stmt.alias.as_ref() {
            loaders.insert(*alias);
        }
    }
    for index in 0..arena.expr_tags.len() {
        let ArenaExprKind::Field { base, name } = arena.expr(ExprId::from_index(index)).kind else {
            continue;
        };
        if name != "load" {
            continue;
        }
        if let ArenaExprKind::Ident(module) = arena.expr(base).kind
            && loaders.contains(&module)
        {
            return true;
        }
    }
    false
}

/// A bare mention of a standard module name can be a callable reference,
/// module-level command form, or an opaque value handed to a callback; treat
/// every script-backed entry of that module as reachable.
fn collect_module_mentions(needed: &mut BTreeSet<&'static str>, module: &str) {
    let Some(entry) = api_spec().module(module) else {
        return;
    };
    for function in &entry.functions {
        for overload in &function.overloads {
            if let Some(script) = overload.script_impl() {
                needed.insert(script.module);
            }
        }
    }
}

fn collect_qualified_mention(needed: &mut BTreeSet<&'static str>, module: &str, function: &str) {
    let Some(overloads) = api_spec().module_overloads(module, function) else {
        return;
    };
    for overload in overloads {
        if let Some(script) = overload.script_impl() {
            needed.insert(script.module);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CATALOG, find, namespace_text};
    use crate::modules::api_spec;

    /// Every identity a binding names must exist in the catalog.
    ///
    /// The reverse direction is target-dependent: a binding for a Linux-only
    /// entry is native elsewhere, so a catalog entry can be unreferenced on the
    /// current target while still being required by the build that uses it.
    /// `catalog_is_reachable_on_this_target` covers the direction that does
    /// hold everywhere, and the Linux build checks the other one.
    #[test]
    fn every_script_binding_has_a_catalog_entry() {
        for (module, function, script) in api_spec().script_impls() {
            assert!(
                find(script.module).is_some(),
                "`{module}.{function}` binds the missing module `{}`",
                script.module
            );
        }
    }

    /// Validate every embedded source, used or not.
    ///
    /// The catalog is checked as a whole rather than only through the modules a
    /// particular program happens to reference, so a bad unused embedded source
    /// cannot escape every test. Each source is prepared the way the runtime
    /// will see it — parsed as an internal implementation module, never as a
    /// user entry — and then run through the full production gate: check
    /// declarations and bodies, lower, and verify the whole store.
    #[test]
    fn every_catalog_module_parses_checks_and_lowers() {
        for module in CATALOG {
            crate::symbol::SymbolOwner::new().with_current(|| {
                let (sources, parsed) =
                    crate::loader::prepare_stdlib_catalog_module(module.identity)
                        .expect("catalog identity resolves");
                assert!(
                    parsed.diagnostics.is_empty(),
                    "{}: {:?}",
                    module.label,
                    parsed.diagnostics
                );
                let source_id = parsed
                    .arena
                    .source_text_source_id()
                    .expect("catalog module source identity");
                let declarations =
                    crate::sema::check::Checker::check_compact_declarations(
                        &parsed.arena,
                        &sources,
                        source_id,
                    );
                assert!(
                    declarations.diagnostics.is_empty(),
                    "{}: {:?}",
                    module.label,
                    declarations.diagnostics
                );
                let text = sources
                    .get(source_id)
                    .expect("catalog module source exists")
                    .text()
                    .to_string();
                crate::runtime::eval::Evaluator::probe_embedded_module_lowering(
                    &parsed.arena,
                    &declarations,
                    &text,
                    std::sync::Arc::new(sources),
                    source_id,
                )
                .unwrap_or_else(|error| {
                    panic!("{}: indexed IR rejected the module: {error}", module.label)
                });
            });
        }
    }

    #[test]
    fn catalog_entries_are_unique_and_parse_as_modules() {
        for (index, module) in CATALOG.iter().enumerate() {
            assert!(
                !CATALOG[..index]
                    .iter()
                    .any(|earlier| earlier.identity == module.identity),
                "duplicate catalog identity `{}`",
                module.identity
            );
            assert!(
                !module.source.trim().is_empty(),
                "catalog entry `{}` has no source",
                module.identity
            );
        }
    }

    #[test]
    fn every_binding_names_an_implementation_the_catalog_provides() {
        for (module, function, script) in api_spec().script_impls() {
            let entry = find(script.module).unwrap_or_else(|| {
                panic!(
                    "`{module}.{function}` binds the missing module `{}`",
                    script.module
                )
            });
            assert!(!entry.source.trim().is_empty());
        }
    }

    #[test]
    fn labels_and_namespaces_are_unique_and_unrepresentable() {
        for module in CATALOG {
            let namespace = namespace_text(module.identity);
            assert!(
                !namespace
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'),
                "internal namespace must not be a valid XSH identifier"
            );
            assert!(find(module.identity).is_some());
        }
        for (index, module) in CATALOG.iter().enumerate() {
            assert!(
                !CATALOG[..index]
                    .iter()
                    .any(|earlier| earlier.label == module.label),
                "embedded module labels must be unique"
            );
        }
    }

    /// Diagnostic probe of cold-start preparation cost by phase.
    /// Run with `cargo test --features native-tests --lib cold_start_phase_profile
    /// -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cold_start_phase_profile() {
        use std::time::{Duration, Instant};

        let reps: usize = 20;
        let mut phases = [
            ("parse", Duration::ZERO),
            ("declarations", Duration::ZERO),
            ("lower+verify", Duration::ZERO),
        ];
        for identity in ["hash", "tui", "json"] {
            for entry in &mut phases {
                entry.1 = Duration::ZERO;
            }
            for _ in 0..reps {
                crate::symbol::SymbolOwner::new().with_current(|| {
                    let start = Instant::now();
                    let (sources, parsed) =
                        crate::loader::prepare_stdlib_catalog_module(identity).expect("identity");
                    phases[0].1 += start.elapsed();
                    let source_id = parsed
                        .arena
                        .source_text_source_id()
                        .expect("catalog module source identity");
                    let start = Instant::now();
                    let declarations = crate::sema::check::Checker::check_compact_declarations(
                        &parsed.arena,
                        &sources,
                        source_id,
                    );
                    phases[1].1 += start.elapsed();
                    let text = sources
                        .get(source_id)
                        .expect("catalog module source exists")
                        .text()
                        .to_string();
                    let start = Instant::now();
                    crate::runtime::eval::Evaluator::probe_embedded_module_lowering(
                        &parsed.arena,
                        &declarations,
                        &text,
                        std::sync::Arc::new(sources),
                        source_id,
                    )
                    .expect("lowering");
                    phases[2].1 += start.elapsed();
                });
            }
            let total: Duration = phases.iter().map(|(_, duration)| *duration).sum();
            println!(
                "{identity}: {:.2} ms total | {}",
                total.as_secs_f64() * 1000.0 / reps as f64,
                phases
                    .iter()
                    .map(|(name, duration)| format!(
                        "{name} {:.2} ms",
                        duration.as_secs_f64() * 1000.0 / reps as f64
                    ))
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
        }

        // The whole-program path a `module.load` reference takes: every
        // embedded module is prepared before execution, and the program's own
        // check and lowering cover their bodies too.
        let source = "use module\n\nproc main() [io, error] {\n  let m = module.load(p\"nothing.xsh\")?\n  print m\n}\n";
        let mut phases = [
            ("load+parse", Duration::ZERO),
            ("declarations", Duration::ZERO),
            ("lower+verify", Duration::ZERO),
        ];
        for _ in 0..reps {
            crate::symbol::SymbolOwner::new().with_current(|| {
                let start = Instant::now();
                let (sources, parsed) =
                    crate::loader::parse_load_entry_source_arena_only_with_linkage(
                        "profile.xsh",
                        crate::loader::entry_source_from_text("profile.xsh", source.to_string()),
                        Vec::new(),
                        crate::loader::StdlibLinkage::Prepare,
                    );
                phases[0].1 += start.elapsed();
                let source_id = parsed
                    .arena
                    .source_text_source_id()
                    .expect("profile entry source identity");
                let start = Instant::now();
                let declarations = crate::sema::check::Checker::check_compact_declarations(
                    &parsed.arena,
                    &sources,
                    source_id,
                );
                phases[1].1 += start.elapsed();
                let text = sources
                    .get(source_id)
                    .expect("profile entry source exists")
                    .text()
                    .to_string();
                let start = Instant::now();
                crate::runtime::eval::Evaluator::probe_embedded_module_lowering(
                    &parsed.arena,
                    &declarations,
                    &text,
                    std::sync::Arc::new(sources),
                    source_id,
                )
                .expect("lowering");
                phases[2].1 += start.elapsed();
            });
        }
        let total: Duration = phases.iter().map(|(_, duration)| *duration).sum();
        println!(
            "module.load program: {:.2} ms total | {}",
            total.as_secs_f64() * 1000.0 / reps as f64,
            phases
                .iter()
                .map(|(name, duration)| format!(
                    "{name} {:.2} ms",
                    duration.as_secs_f64() * 1000.0 / reps as f64
                ))
                .collect::<Vec<_>>()
                .join(" | ")
        );
    }
}
