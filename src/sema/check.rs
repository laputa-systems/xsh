pub(crate) use crate::diagnostic::{Diagnostic, FixHint, Label};
use crate::diagnostic::{DiagnosticCode, Severity};
pub(crate) use crate::modules::{ApiArgCheck, MethodReceiver, MethodSig, ModuleFnSig, api_spec};
use crate::runtime::signal::{normalize_hook_signal, signal_rejection_message};
pub(crate) use crate::sema::records::standard_record_type;
pub(crate) use crate::sema::types::{CallableParamType, CallableType, ModuleExportType, Type};
pub(crate) use crate::source::Span;
use crate::source::{SourceId, SourceMap};
pub(crate) use crate::symbol::{Name, QualifiedName};
use crate::syntax::lexer::RAW_QUOTE_NOTE;
use crate::syntax::literal::is_escaped;
use crate::syntax::arena::{ArenaCallArgKind, ArenaExprKind, ArenaProgram, ArenaRange, ArenaStmtKind, ArenaUserModule, ExprId, StmtId, TypeExprId};
pub(crate) use crate::syntax::node::{BinaryOp, CoreCommand, Effect, RunKind, UnaryOp};

use callable_alias::CallableAlias;
pub use callable_alias::StaticCallableAlias;
pub(crate) use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Borrowed reachable scopes keep preparation on the original stable arena IDs.
pub struct CheckBundleView<'a> {
    pub(super) program: &'a ArenaProgram,
    pub(super) sources: Option<&'a SourceMap>,
    pub(super) modules: Vec<&'a ArenaUserModule>,
    pub(super) root_statements: ArenaRange,
    pub(super) root_source_id: Option<SourceId>,
    pub(super) assignment_root_owner: Option<(SourceId, ArenaRange)>,
    source_ids: FxHashSet<SourceId>,
    all_sources: bool,
    pub(super) entry_context: Option<Arc<()>>,
    fact_slots: Arc<std::sync::OnceLock<Arc<fact_slots::FactSlots>>>,
}

impl<'a> CheckBundleView<'a> {
    fn fact_slots(&self) -> Arc<fact_slots::FactSlots> {
        Arc::clone(self.fact_slots.get_or_init(|| Arc::new(fact_slots::FactSlots::new(self.program))))
    }

    pub(super) fn new(
        program: &'a ArenaProgram,
        sources: Option<&'a SourceMap>,
        entry_source_id: Option<SourceId>,
    ) -> Self {
        Self::for_root(program, program.statements, sources, entry_source_id)
    }

    /// Select an entry range and its resolved dependency closure from one immutable arena.
    pub fn for_root(
        program: &'a ArenaProgram,
        root_statements: ArenaRange,
        sources: Option<&'a SourceMap>,
        entry_source_id: Option<SourceId>,
    ) -> Self {
        let mut modules = Vec::new();
        let mut visited = FxHashSet::default();
        for module in program.modules.iter().filter(|module| module.internal) {
            Self::order_module(
                program,
                &module.key,
                root_statements,
                &mut visited,
                &mut modules,
            );
        }
        let mut roots = Vec::new();
        let mut root_imports = FxHashSet::default();
        Self::enqueue_imports(
            program,
            program.arena.stmt_ids(root_statements),
            &mut root_imports,
            &mut roots,
        );
        roots.sort_unstable();
        for key in roots {
            Self::order_module(
                program,
                &key,
                root_statements,
                &mut visited,
                &mut modules,
            );
        }
        let source_ids = entry_source_id.into_iter()
            .chain(program.module_doc_for(root_statements).map(|span| span.source_id))
            .chain(program.arena.stmt_ids(root_statements).map(|id| program.arena.stmt_span(id).source_id))
            .chain(modules.iter().map(|module| module.source_id))
            .collect();
        Self {
            program,
            sources,
            modules,
            root_statements,
            root_source_id: entry_source_id.or_else(|| {
                program
                    .arena
                    .stmt_ids(root_statements)
                    .next()
                    .map(|statement| program.arena.stmt_span(statement).source_id)
                    .or_else(|| program.module_doc_for(root_statements).map(|span| span.source_id))
            }),
            assignment_root_owner: assignment_owner_for_root(program, root_statements),
            source_ids,
            all_sources: false,
            entry_context: None,
            fact_slots: Arc::new(std::sync::OnceLock::new()),
        }
    }

    /// Select one source range for linting against checked facts from its entry.
    pub fn for_module(
        program: &'a ArenaProgram,
        root_statements: ArenaRange,
        sources: Option<&'a SourceMap>,
        entry_source_id: Option<SourceId>,
    ) -> Self {
        let source_ids = entry_source_id
            .into_iter()
            .chain(program.module_doc_for(root_statements).map(|span| span.source_id))
            .chain(program.arena.stmt_ids(root_statements).map(|id| program.arena.stmt_span(id).source_id))
            .collect();
        Self {
            program,
            sources,
            modules: Vec::new(),
            root_statements,
            root_source_id: entry_source_id.or_else(|| {
                program
                    .arena
                    .stmt_ids(root_statements)
                    .next()
                    .map(|statement| program.arena.stmt_span(statement).source_id)
                    .or_else(|| program.module_doc_for(root_statements).map(|span| span.source_id))
            }),
            assignment_root_owner: assignment_owner_for_root(program, root_statements),
            source_ids,
            all_sources: false,
            entry_context: None,
            fact_slots: Arc::new(std::sync::OnceLock::new()),
        }
    }

    fn for_module_owner(
        program: &'a ArenaProgram,
        module: &'a ArenaUserModule,
        sources: Option<&'a SourceMap>,
        source_id: SourceId,
    ) -> Self {
        let source_ids = [module.source_id, source_id].into_iter().collect();
        Self {
            program,
            sources,
            modules: vec![module],
            root_statements: ArenaRange::default(),
            root_source_id: Some(source_id),
            assignment_root_owner: None,
            source_ids,
            all_sources: false,
            entry_context: None,
            fact_slots: Arc::new(std::sync::OnceLock::new()),
        }
    }

    pub(super) fn whole_program(program: &'a ArenaProgram) -> Self {
        Self {
            program,
            sources: None,
            modules: program.modules.iter().collect(),
            root_statements: program.statements,
            root_source_id: None,
            assignment_root_owner: assignment_owner_for_root(program, program.statements),
            source_ids: FxHashSet::default(),
            all_sources: true,
            entry_context: None,
            fact_slots: Arc::new(std::sync::OnceLock::new()),
        }
    }

    fn order_module(
        program: &'a ArenaProgram,
        key: &str,
        root_statements: ArenaRange,
        visited: &mut FxHashSet<Arc<str>>,
        ordered: &mut Vec<&'a ArenaUserModule>,
    ) {
        let Some(module) = program
            .modules
            .iter()
            .find(|module| module.key == key && module.statements != root_statements)
        else {
            return;
        };
        let module_key: Arc<str> = Arc::from(module.key.as_str());
        if !visited.insert(module_key) {
            return;
        }
        let mut dependencies = Vec::new();
        Self::enqueue_imports(
            program,
            program.module_statements(module),
            &mut FxHashSet::default(),
            &mut dependencies,
        );
        dependencies.sort_unstable();
        for dependency in dependencies {
            Self::order_module(
                program,
                &dependency,
                root_statements,
                visited,
                ordered,
            );
        }
        ordered.push(module);
    }

    fn enqueue_imports(
        program: &ArenaProgram,
        statements: impl IntoIterator<Item = StmtId>,
        reachable: &mut FxHashSet<Arc<str>>,
        pending: &mut Vec<Arc<str>>,
    ) {
        for statement in statements {
            let ArenaStmtKind::Use(use_id) = program.arena.stmt_kind(statement) else {
                continue;
            };
            if let Some(key) = program.arena.use_stmt(use_id).resolved.as_ref()
                && reachable.insert(key.clone())
            {
                pending.push(key.clone());
            }
        }
    }

    pub(super) fn contains_source(&self, source_id: SourceId) -> bool {
        self.all_sources || self.source_ids.contains(&source_id)
    }

    /// The expressions whose span lies in a source of this view, in table
    /// order. A pass over one module's rows must not cost the whole shared
    /// arena, so this reads the arena's per-source index.
    pub(super) fn expr_ids(&self) -> Vec<ExprId> {
        self.view_ids(self.program.arena.expr_tags.len(), ExprId::from_index, |rows, source, ids| {
            ids.extend(rows.expr_ids(source));
        })
    }

    /// The statements whose span lies in a source of this view, in table order.
    pub(super) fn stmt_ids(&self) -> Vec<StmtId> {
        self.view_ids(self.program.arena.stmt_tags.len(), StmtId::from_index, |rows, source, ids| {
            ids.extend(rows.stmt_ids(source));
        })
    }

    fn view_ids<I: Ord>(
        &self,
        table_len: usize,
        from_index: fn(usize) -> I,
        in_source: impl Fn(&crate::syntax::arena::SourceRows, SourceId, &mut Vec<I>),
    ) -> Vec<I> {
        if self.all_sources {
            return (0..table_len).map(from_index).collect();
        }
        let rows = self.program.arena.source_rows();
        // Each indexed source iterator can append directly to the result;
        // no temporary row vector is needed before the table-order sort.
        let mut ids = Vec::new();
        for &source in &self.source_ids {
            in_source(&rows, source, &mut ids);
        }
        ids.sort_unstable();
        ids
    }

    /// Return the immutable arena that owns every statement and module ID in this view.
    pub fn program(&self) -> &'a ArenaProgram {
        self.program
    }

    /// Return the entry statement range selected by this view.
    pub fn root_statements(&self) -> ArenaRange {
        self.root_statements
    }

    pub(super) fn root_source_id(&self) -> Option<SourceId> {
        self.root_source_id
    }

    /// Iterate the entry's top-level statements.
    pub fn statement_ids(&self) -> impl Iterator<Item = StmtId> + '_ {
        self.program.arena.stmt_ids(self.root_statements)
    }

    /// Iterate reachable user modules in dependency order and embedded modules.
    pub fn modules(&self) -> impl Iterator<Item = &'a ArenaUserModule> + '_ {
        self.modules.iter().copied()
    }
}

fn range_source_id(program: &ArenaProgram, statements: ArenaRange) -> Option<SourceId> {
    program
        .arena
        .stmt_ids(statements)
        .next()
        .map(|statement| program.arena.stmt_span(statement).source_id)
        .or_else(|| program.module_doc_for(statements).map(|span| span.source_id))
}

fn assignment_owner_for_root(
    program: &ArenaProgram,
    statements: ArenaRange,
) -> Option<(SourceId, ArenaRange)> {
    range_source_id(program, statements)
        .or_else(|| program.source_text_source_id())
        .map(|source_id| (source_id, statements))
}

#[path = "check/fact_slots.rs"]
mod fact_slots;
#[path = "check/args.rs"]
mod args;
#[path = "check/loop_back_edge.rs"]
mod loop_back_edge;
#[path = "check/assignment_facts.rs"]
mod assignment_facts;
pub use assignment_facts::assignment_target_root_name;
#[path = "check/cache_trace.rs"]
mod cache_trace;
use cache_trace::CacheTrace;
#[path = "check/call.rs"]
mod call;
pub(crate) use call::result_method_unwraps;
#[path = "check/callable_alias.rs"]
mod callable_alias;
mod collect;
mod checked_declarations;
mod callable_contract;
mod scheme_values;
pub use callable_contract::{CheckedCallableContract, ContractComparisonError};
pub(crate) use callable_contract::{SchemeBinderCorrespondence, instance_takes_contract_parameters};
mod body_contract;
pub use body_contract::{BodyContractError, BodyContractOwner};
pub(crate) use body_contract::{BodyContractSite, CanonicalBodyContractSite, PendingBodyContracts, SemanticBodyContract};
mod cli_contract;
pub use cli_contract::{CheckedCliEntryContract, CliContractError};
pub(crate) use callable_contract::{SchemaIdentity, module_requirement_contracts, module_requirement_schema_identities, schema_identities, scheme_schema_definitions};
pub(crate) use callable_contract::{SchemaContent, SchemaSemantics};
pub use checked_declarations::{CheckedDeclarations, CheckedErrorDeclaration, CheckedFunctionDeclaration,
    CheckedFunctionKind, CheckedTypeDeclaration, InstantiatedTypeExpressions, ResolvedTypeExpressions};
pub(crate) use checked_declarations::CheckedFunctionTarget;
mod scopecheck;
pub use scopecheck::{BindingDeclaration, BindingId, BindingKind, ResolvedBindings};
#[path = "check/command.rs"]
mod command;
#[path = "check/compact.rs"]
mod compact;
#[path = "check/decl.rs"]
mod decl;
pub(crate) use decl::{IMPORTED_CLI_MAIN, declared_parameter_schema, declared_return_schema, unknown_import};
#[path = "check/scheme_body.rs"]
mod scheme_body;
mod recursive_components;
#[path = "check/expected.rs"]
mod expected;
#[path = "check/expr.rs"]
mod expr;
mod equality_context;
mod record_require;
pub use expected::RequirementTarget;
pub use record_require::RecordRequireMigration;
#[path = "check/removed_fs.rs"]
mod removed_fs;
pub use removed_fs::call_receiver_text;
#[path = "check/effect_bounds.rs"]
mod effect_bounds;
#[path = "check/infer_effects.rs"]
mod infer_effects;
#[cfg(test)]
#[path = "check/effect_solver_conformance.rs"]
mod effect_solver_conformance;
#[path = "check/infer_param.rs"]
mod infer_param;
#[path = "check/infer_return.rs"]
mod infer_return;
pub(crate) use infer_return::binding_names;

pub(crate) fn join_guarded_output(left: &Type, right: &Type) -> Option<Type> {
    if left.contains_inference() || right.contains_inference() || left.contains_recovery() || right.contains_recovery() { return None; }
    infer_return::unify_return_shapes(left, right, true)
}

#[path = "check/inferred_variant.rs"]
mod inferred_variant;
#[path = "check/local_inference.rs"]
mod local_inference;
pub(crate) use local_inference::seeds_empty_list;
#[path = "check/script_lists.rs"]
mod script_lists;
#[path = "check/module_driver.rs"]
mod module_driver;
pub use module_driver::CheckSession;
pub(crate) use module_driver::UndeclaredNamespace;
#[path = "check/module_record.rs"]
mod module_record;
pub(crate) use module_record::SharedModuleRecords;
#[path = "check/method.rs"]
mod method;
pub(crate) use method::nearest_name;
#[path = "check/conversion.rs"]
mod conversion;
#[cfg(test)]
mod conversion_cases_tests;
#[path = "check/path_literal.rs"]
mod path_literal;
#[path = "check/pattern.rs"]
mod pattern;
#[path = "check/proof.rs"]
mod proof;
mod public_result;
#[path = "check/resource.rs"]
mod resource;
#[cfg(test)]
mod application_provenance_tests;
#[cfg(test)]
mod guard_control_tests;
#[cfg(test)]
mod ordinary_invocation_tests;
#[cfg(test)]
mod default_parameter_tests;
#[cfg(test)]
mod producer_callback_tests;
#[cfg(test)]
mod ordinary_iteration_tests;
#[cfg(test)]
mod result_control_tests;
#[cfg(test)]
mod return_domain_tests;
pub use resource::{ResourceTransferFacts, ResourceTransferSite};
#[path = "check/set.rs"]
mod set;
#[cfg(all(test, feature = "native-tests"))]
mod statement_position_tests;
#[path = "check/stmt.rs"]
mod stmt;
pub(crate) use stmt::{block_callable_body_cannot_fall_through_arena, proc_tail_requires_value_checking};
#[path = "check/stream.rs"]
mod stream;
mod stream_origins;
#[path = "check/typed_callable.rs"]
mod typed_callable;
mod storage_materialization;
#[path = "check/types.rs"]
mod types;
#[path = "check/validated.rs"]
mod validated;
pub use conversion::Conversion;
#[path = "check/text_pattern.rs"]
mod text_pattern;
pub use text_pattern::{TextHoleKind, TextHoleValue, TextPattern, split_text};

use self::args::{
    call_arg_expr_id_arena, call_arg_span_arena, common_module_overload_expected_arena,
    module_overload_matches_arena, module_sig_accepts_arg_name_at_arena, module_sig_accepts_arity,
    module_sig_accepts_names_arena,
};
use self::command::{command_stmt_asserts_success_arena, command_ty_auto_propagates};
pub use super::constants::RecordConstructors;
pub use super::projection::{CheckedProjection, ProjectionOperation};

pub use self::infer_effects::{EffectDeclarationId, FunctionEffectFact};
pub use crate::sema::effects::{CheckedEffectScope, CheckedEffects, UnresolvedCallableEffects};
use self::infer_effects::{DeferredEffectCheck, EffectGraph, EffectSummary};
use self::module_record::{ArgsDomain, ModuleRecordCache, ModuleRecords};

pub use self::compact::{
    CompactBodyFacts, CompactDeclOutput, CompactFunctionSig, CompactTypeDefInfo,
};
use self::expr::expr_ty_auto_propagates;
use self::types::{collection_item_ty, result_types};
use super::types::tail_type_matches_expected;

/// The checked purpose of a statement remains fixed when its value is unused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementPosition {
    Statement,
    Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CheckedBinaryOperator {
    pub(crate) operator: BinaryOp,
    pub(crate) operation: Option<super::constraints::SealedOperationId>,
}

/// A registered method or module function call's selected overload: its
/// registry signature, concrete parameter types, and each source argument
/// entry's parameter slot. Module functions have no receiver.
#[derive(Clone, Debug)]
pub struct CheckedApiCall {
    pub receiver: Option<MethodReceiver>,
    pub sig: &'static ModuleFnSig,
    pub params: Vec<Type>,
    pub argument_slots: Vec<usize>,
}

/// A user callable call's or structured stage's source argument entries bound
/// to parameter slots. A stage's `callable_entry` is its named callable
/// descriptor; its slots describe the remaining configuration entries.
#[derive(Clone, Debug, Default)]
pub struct CheckedArguments {
    pub callable_entry: Option<usize>,
    pub argument_slots: Vec<usize>,
}

/// A stage retains its checked input context and output contract independently
/// of the enclosing pipeline's final result.
#[derive(Clone, Debug)]
pub struct CheckedStreamStage {
    pub input: Type,
    pub output: Type,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum GroundKeyValidationBoundary { Fatal, ProcCompletion, PureReturn }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CheckedResultConstructor { Ok, Err }

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum CheckedBuiltinCall { Range, Path, PathParseBytes, Environment, ErrorFail, ErrorFailure }

/// Opaque checker proofs used by lowering to preserve checked control flow.
/// The carrier stays public so output structs remain constructible with
/// `..Default::default()` without allowing callers to forge individual proofs.
#[derive(Clone, Debug, Default)]
pub struct CheckedControlFlowFacts {
    complete: bool,
    pub(crate) builtin_calls: BTreeMap<Span, CheckedBuiltinCall>,
    pub(crate) result_constructors: BTreeMap<Span, CheckedResultConstructor>,
    pub(crate) cardinality_preserving_collection_calls: BTreeSet<Span>,
    pub(crate) propagating_error_spans: BTreeSet<Span>,
    pub(crate) latent_stream_error_spans: BTreeSet<Span>,
    pub(crate) fallible_pipeline_stage_spans: BTreeSet<Span>,
    pub(crate) propagating_stage_callback_spans: BTreeSet<Span>,
    pub(crate) exhaustive_match_spans: BTreeSet<Span>,
    pub(crate) key_validation_boundaries: BTreeMap<Span, GroundKeyValidationBoundary>,
}

/// Publish selected facts straight from an immutable module record. When the
/// destination is empty, cloning the ordered tree preserves its node layout.
trait PublishFacts {
    fn publish(&self, destination: &mut Self);
}

impl<K: Ord + Clone, V: Clone> PublishFacts for BTreeMap<K, V> {
    fn publish(&self, destination: &mut Self) {
        if destination.is_empty() {
            destination.clone_from(self);
        } else {
            destination.extend(self.iter().map(|(key, value)| (key.clone(), value.clone())));
        }
    }
}

impl<K: Ord + Clone> PublishFacts for BTreeSet<K> {
    fn publish(&self, destination: &mut Self) {
        if destination.is_empty() {
            destination.clone_from(self);
        } else {
            destination.extend(self.iter().cloned());
        }
    }
}

impl CheckedControlFlowFacts {
    pub(crate) fn is_complete(&self) -> bool {
        self.complete
    }

    fn merge_from(&mut self, other: &Self) {
        self.complete &= other.complete;
        other.builtin_calls.publish(&mut self.builtin_calls);
        other.result_constructors.publish(&mut self.result_constructors);
        other.cardinality_preserving_collection_calls.publish(&mut self.cardinality_preserving_collection_calls);
        other.propagating_error_spans.publish(&mut self.propagating_error_spans);
        other.latent_stream_error_spans.publish(&mut self.latent_stream_error_spans);
        other.fallible_pipeline_stage_spans.publish(&mut self.fallible_pipeline_stage_spans);
        other.propagating_stage_callback_spans.publish(&mut self.propagating_stage_callback_spans);
        other.exhaustive_match_spans.publish(&mut self.exhaustive_match_spans);
        other.key_validation_boundaries.publish(&mut self.key_validation_boundaries);
    }
}

#[derive(Clone, Debug)]
pub(super) struct PreparedBindings {
    base: std::sync::Weak<ResolvedBindings>,
    command_sites: BTreeMap<(Span, Name), BindingId>,
}

impl PreparedBindings {
    pub(super) fn new(base: &Arc<ResolvedBindings>) -> Self {
        Self { base: Arc::downgrade(base), command_sites: BTreeMap::new() }
    }

    fn is_base_of(&self, bindings: &Arc<ResolvedBindings>) -> bool {
        self.base.upgrade().is_some_and(|base| {
            Arc::ptr_eq(bindings, &base) || bindings.extends_with_command_sites(&base, &self.command_sites)
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct CheckOutput {
    pub checked_declarations: CheckedDeclarations,
    pub resolved_type_expressions: ResolvedTypeExpressions,
    pub resolved_bindings: Arc<ResolvedBindings>,
    prepared_bindings: Option<PreparedBindings>,
    assignment_facts: assignment_facts::AssignmentFacts,
    pub(crate) function_body_check_entries: usize,
    pub static_callable_aliases: BTreeMap<Span, StaticCallableAlias>,
    pub local_binding_types: BTreeMap<Span, Type>,
    pub prepared_constants: super::constants::PreparedConstants,
    /// Optional receivers whose checked presence proof makes their fallback unreachable.
    pub proven_nonnull_fallback_receivers: BTreeSet<Span>,
    pub diagnostics: Vec<Diagnostic>,
    pub annotation_facts: Vec<AnnotationFact>,
    pub function_return_types: BTreeMap<Span, Type>,
    pub record_constructor_instances: BTreeMap<Span, super::constants::CheckedRecordConstructor>,
    pub parameter_types: BTreeMap<Span, Type>,
    pub requirement_targets: BTreeMap<Span, RequirementTarget>,
    pub requirement_expected_targets: BTreeMap<Span, RequirementTarget>,
    pub reveal_types: Vec<Diagnostic>,
    pub expr_types: BTreeMap<Span, Type>,
    pub(crate) binary_operators: BTreeMap<ExprId, CheckedBinaryOperator>,
    pub stream_stage_types: BTreeMap<(Option<Name>, Span), CheckedStreamStage>,
    pub projections: BTreeMap<Span, CheckedProjection>,
    pub statement_positions: BTreeMap<Span, StatementPosition>,
    pub callable_effects: FxHashMap<String, CheckedEffects>,
    pub function_effect_facts: BTreeMap<EffectDeclarationId, FunctionEffectFact>,
    pub(crate) stream_origin_summaries: stream_origins::StreamOriginSummaries,
    pub assertion_effect_spans: BTreeSet<Span>,
    pub statement_expression_spans: BTreeSet<Span>,
    /// Statements whose checked command or `Result[Unit]` expression
    /// propagates failure instead of producing a value.
    pub propagating_statements: BTreeSet<Span>,
    /// `let _ = VALUE` statements whose value comes from a call registered as
    /// discardable, where `VALUE` alone would be a statement that drops it.
    /// A binding at a tail that is read as its block's value is not here.
    pub discardable_bindings: BTreeSet<Span>,
    /// Expressions in a control position of a condition whose `Result[Bool]`
    /// propagates its failure and leaves the `Bool`: the condition itself, or
    /// an operand of `!`, `and`, or `or` that is in a control position.
    /// Lowering evaluates each as it evaluates the expression under a `?`.
    pub propagating_conditions: BTreeSet<Span>,
    /// Subjects of a `match`, `is`, or `if let` whose value is not a
    /// `Result` but whose patterns are `Ok`/`Err` constructors: the value
    /// is matched as `Ok(value)`, and lowering wraps it so.
    pub plain_result_subjects: BTreeSet<Span>,
    /// `?` written on a value that is neither a `Result`, an Optional nor
    /// dynamic: the operand is the value, and lowering drops the `?`.
    pub plain_propagations: BTreeSet<Span>,
    /// `expr?` in a control position of a condition where `expr` is a
    /// `Result[Bool]`: the position propagates without the `?`.
    pub redundant_condition_propagations: BTreeSet<Span>,
    /// Value-position run forms whose `Result` is the value and that are not
    /// written under `try`, keyed by the run form's span.
    /// Spliced `run` targets whose type is a list without a validation, by
    /// the splice's span: the command vectors that may be empty.
    pub unvalidated_command_vectors: BTreeMap<Span, Type>,
    pub membership_migration_spans: BTreeSet<Span>,
    pub standard_call_spans: BTreeMap<Span, (String, String)>,
    pub statically_resolved_call_spans: BTreeSet<Span>,
    pub api_calls: BTreeMap<Span, CheckedApiCall>,
    /// Keyed by call expression or stage span.
    pub argument_bindings: BTreeMap<Span, CheckedArguments>,
    /// Ordinary blocks whose checked paths cannot reach their enclosing continuation.
    pub definitely_exiting_block_spans: BTreeSet<Span>,
    /// `with` error handlers retain the common nominal error of their checked inputs.
    pub handler_input_types: BTreeMap<Span, Type>,
    /// Leading-dot variants keyed by the constructing expression: the call for
    /// `.Name(args)`, the member expression for a bare `.Name`.
    pub inferred_variants: BTreeMap<Span, InferredVariant>,
    /// String literals that took the `Path` type from their expected type;
    /// lowering builds a `Path` constant for each.
    pub path_literals: BTreeSet<Span>,
    /// Qualified variant constructors whose expected type selects the same
    /// variant, keyed by expression, with the qualifier span a leading dot replaces.
    pub redundant_variant_qualifiers: BTreeMap<Span, Span>,
    /// The schema field each record constructor argument supplies, in source
    /// order, keyed by call expression.
    pub record_constructor_fields: BTreeMap<Span, Vec<Name>>,
    /// Constructor calls of error variants whose declared payload is exactly
    /// `message: Str`, the field a variant without a payload already carries,
    /// keyed by call expression.
    pub message_payload_constructors: BTreeMap<Span, MessagePayloadConstructor>,
    /// Removed `record.require` calls in imported modules that the named
    /// schema's `.require` replaces unchanged, keyed by call expression. The
    /// checker holds only the root file's text, so whoever holds the module's
    /// text builds the edit from this.
    pub record_require_migrations: BTreeMap<Span, RecordRequireMigration>,
    /// What each `.Name` pattern stands for, keyed by pattern.
    pub inferred_variant_patterns: BTreeMap<Span, InferredVariantPattern>,
    /// How each well-formed error constructor call binds its arguments, keyed
    /// by call expression.
    pub error_constructors: BTreeMap<Span, CheckedErrorConstructor>,
    /// Conditional bindings whose subject is an optional: the `guard let`
    /// statement, or the `let pattern = subject` condition of an `if` or
    /// `while`. A `null` subject takes the failure path and any other value is
    /// bound; lowering reads this instead of deciding from the subject's type.
    pub optional_binding_spans: BTreeSet<Span>,
    /// Each `yield` that appends to a `collect` expression, keyed by the
    /// `yield` statement, with the span of that expression. Lowering reads
    /// the target here instead of working out which block a yield is in.
    pub collect_yields: BTreeMap<Span, Span>,
    /// Calls whose callee is a value of a callable type, keyed by call
    /// expression, with the signature the call was checked against. Lowering
    /// reads the signature here instead of working out what the callee is.
    pub typed_callable_calls: BTreeMap<Span, crate::sema::types::SharedCallable>,
    /// Checker-selected declarations for static calls and function values,
    /// keyed by expression or statement span.
    pub(crate) selected_function_calls: BTreeMap<Span, CheckedFunctionTarget>,
    pub(crate) selected_function_value_references: BTreeSet<Span>,
    pub(crate) scheme_callables: Arc<super::scheme_callable::SchemeCallableTable>,
    pub(crate) scheme_callable_calls: BTreeMap<crate::sema::schemes::InstantiationSite<Span>, super::types::SchemeCallableId>,
    pub(crate) call_instantiations: BTreeMap<super::schemes::InstantiationSite<Span>, super::value_materialization::CheckedInstantiation>,
    /// List index expressions whose index is a negative integer literal,
    /// with the distance from the end it names: `items[-2]` is 2. Only these
    /// count from the end; lowering reads this instead of looking at the
    /// index expression again.
    pub from_end_indexes: BTreeMap<Span, u32>,
    /// The operation each `value as TARGET` expression performs, selected
    /// from the conversion table. Lowering builds the operation from this
    /// and never looks at the operand's type or the target again.
    pub conversions: BTreeMap<Span, Conversion>,
    /// Opaque checker proofs used by lowerers for control-flow decisions.
    pub checked_control_flow: CheckedControlFlowFacts,
    /// The resource kind of each binding of a managed `with` scope, in binding
    /// order, keyed by the scope. A scope with a rejected binding has none.
    pub resource_scopes: BTreeMap<Span, Vec<crate::modules::ManagedResource>>,
    /// Whether each checked value sink can transfer a host resource into a
    /// different runtime ownership scope. Missing entries indicate an
    /// unpublished sink fact, not a scalar value.
    pub resource_transfers: ResourceTransferFacts,
    pub(crate) same_scope_resource_assignments: rustc_hash::FxHashSet<crate::syntax::arena::StmtId>,
    /// Each text pattern, compiled: its literal segments and what each hole
    /// makes of the text it matches. Lowering copies this into the program.
    pub text_patterns: BTreeMap<Span, TextPattern>,
    /// Embedded implementation bodies were checked, so every body lowering
    /// builds has published facts.
    pub embedded_bodies_checked: bool,
}

impl CheckOutput {
    #[doc = "Returns the checked assignment names owned by the exact selected source and statement range."]
    pub fn assignment_names(
        &self,
        source_id: SourceId,
        statements: ArenaRange,
    ) -> Option<&BTreeSet<Name>> {
        self.assignment_facts.names(source_id, statements)
    }

    pub fn resource_transfer(&self, site: ResourceTransferSite) -> Option<bool> {
        self.resource_transfers.get(&site).copied()
    }

    fn merge_module_bindings(&mut self, module: &Self) {
        #[cfg(test)]
        let expected = {
            let mut full = (*self.resolved_bindings).clone();
            full.merge_visible_in_place(&module.resolved_bindings);
            full
        };
        let own_entries_only = match (&self.prepared_bindings, &module.prepared_bindings) {
            (Some(entry), Some(module_origin))
                if entry.is_base_of(&self.resolved_bindings)
                    && module_origin.is_base_of(&module.resolved_bindings) =>
            {
                Some(module_origin)
            }
            _ => None,
        };
        match own_entries_only {
            Some(prepared) => {
                if !prepared.command_sites.is_empty() {
                    Arc::make_mut(&mut self.resolved_bindings)
                        .merge_command_sites(&prepared.command_sites);
                    if let Some(entry) = &mut self.prepared_bindings {
                        entry.command_sites.extend(prepared.command_sites.iter().map(|(&key, &id)| (key, id)));
                    }
                }
            }
            None => {
                self.prepared_bindings = None;
                Arc::make_mut(&mut self.resolved_bindings)
                    .merge_visible_in_place(&module.resolved_bindings);
            }
        }
        #[cfg(test)]
        assert!(
            self.resolved_bindings.same_facts(&expected),
            "module bindings merged by their own entries differ from the full merge"
        );
    }

    pub(super) fn merge_module_facts(&mut self, module: &Self) {
        self.merge_module_compact_inputs(module);
        self.merge_module_body_inputs(module);
        self.resolved_type_expressions
            .instantiations
            .extend(module.resolved_type_expressions.instantiations.iter().map(|(key, value)| (*key, value.clone())));
        module.selected_function_calls.publish(&mut self.selected_function_calls);
        module.call_instantiations.publish(&mut self.call_instantiations);
        module.scheme_callable_calls.publish(&mut self.scheme_callable_calls);
        module.proven_nonnull_fallback_receivers.publish(&mut self.proven_nonnull_fallback_receivers);
        module.requirement_targets.publish(&mut self.requirement_targets);
        module.expr_types.publish(&mut self.expr_types);
        module.projections.publish(&mut self.projections);
        module.propagating_conditions.publish(&mut self.propagating_conditions);
        module.plain_result_subjects.publish(&mut self.plain_result_subjects);
        module.plain_propagations.publish(&mut self.plain_propagations);
        module.statically_resolved_call_spans.publish(&mut self.statically_resolved_call_spans);
        module.api_calls.publish(&mut self.api_calls);
        module.inferred_variants.publish(&mut self.inferred_variants);
        module.path_literals.publish(&mut self.path_literals);
        module.record_constructor_fields.publish(&mut self.record_constructor_fields);
        module.error_constructors.publish(&mut self.error_constructors);
        module.typed_callable_calls.publish(&mut self.typed_callable_calls);
        module.from_end_indexes.publish(&mut self.from_end_indexes);
        module.conversions.publish(&mut self.conversions);
        module.resource_scopes.publish(&mut self.resource_scopes);
        module.selected_function_value_references.publish(&mut self.selected_function_value_references);
        module.record_constructor_instances.publish(&mut self.record_constructor_instances);
        module.requirement_expected_targets.publish(&mut self.requirement_expected_targets);
        module.binary_operators.publish(&mut self.binary_operators);
        module.assertion_effect_spans.publish(&mut self.assertion_effect_spans);
        module.statement_expression_spans.publish(&mut self.statement_expression_spans);
        module.propagating_statements.publish(&mut self.propagating_statements);
        module.discardable_bindings.publish(&mut self.discardable_bindings);
        module.redundant_condition_propagations.publish(&mut self.redundant_condition_propagations);
        module.unvalidated_command_vectors.publish(&mut self.unvalidated_command_vectors);
        module.membership_migration_spans.publish(&mut self.membership_migration_spans);
        module.standard_call_spans.publish(&mut self.standard_call_spans);
        module.stream_origin_summaries.publish(&mut self.stream_origin_summaries);
        module.definitely_exiting_block_spans.publish(&mut self.definitely_exiting_block_spans);
        module.redundant_variant_qualifiers.publish(&mut self.redundant_variant_qualifiers);
        module.message_payload_constructors.publish(&mut self.message_payload_constructors);
        module.record_require_migrations.publish(&mut self.record_require_migrations);
        self.annotation_facts.extend_from_slice(&module.annotation_facts);
        self.same_scope_resource_assignments.extend(&module.same_scope_resource_assignments);
    }

    /// Publish facts read across the bundle and check agreement between owners.
    /// Compact lowering reads every other module fact directly from each
    /// checked input, after its callable relationships are rebased.
    pub(super) fn merge_module_compact_inputs(&mut self, module: &Self) {
        // Each checked module owns command-word bindings resolved from its body.
        // The entry record already owns aggregate constructor facts; module records
        // also carry dependency views that would publish their instances repeatedly.
        self.prepared_constants
            .merge_cli_plan_facts(&module.prepared_constants);
        self.merge_module_bindings(module);
        module.checked_declarations.types.publish(&mut self.checked_declarations.types);
        module.checked_declarations.errors.publish(&mut self.checked_declarations.errors);
        module.checked_declarations.functions.publish(&mut self.checked_declarations.functions);
        module.static_callable_aliases.publish(&mut self.static_callable_aliases);
        module.local_binding_types.publish(&mut self.local_binding_types);
        module.function_return_types.publish(&mut self.function_return_types);
        module.parameter_types.publish(&mut self.parameter_types);
        module.stream_stage_types.publish(&mut self.stream_stage_types);
        for (identity, fact) in &module.function_effect_facts {
            if let Some(existing) = self.function_effect_facts.get(identity) {
                assert_eq!(
                    existing, fact,
                    "function effect fact {identity:?} has conflicting module records"
                );
            } else {
                self.function_effect_facts.insert(*identity, fact.clone());
            }
        }
        self.resource_transfers.extend(&module.resource_transfers);
    }

    /// Publish the body facts compact lowering reads from each checked input.
    fn merge_module_body_inputs(&mut self, module: &Self) {
        self.assignment_facts.merge(&module.assignment_facts);
        self.function_body_check_entries = self
            .function_body_check_entries
            .checked_add(module.function_body_check_entries)
            .expect("function body check entry count overflowed");
        self.resolved_type_expressions
            .annotations
            .extend(module.resolved_type_expressions.annotations.iter().map(|(key, value)| (*key, value.clone())));
        self.resolved_type_expressions
            .templates
            .extend(module.resolved_type_expressions.templates.iter().map(|(key, value)| (*key, value.clone())));
        module.statement_positions.publish(&mut self.statement_positions);
        module.argument_bindings.publish(&mut self.argument_bindings);
        module.handler_input_types.publish(&mut self.handler_input_types);
        self.checked_control_flow.merge_from(&module.checked_control_flow);
        module.optional_binding_spans.publish(&mut self.optional_binding_spans);
        module.collect_yields.publish(&mut self.collect_yields);
        module.text_patterns.publish(&mut self.text_patterns);
        module.inferred_variant_patterns.publish(&mut self.inferred_variant_patterns);
    }
}

/// The qualified pattern a target-typed `.Name` pattern was resolved to from
/// the type of the value it matches, so later stages never resolve the bare
/// name again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InferredVariantPattern {
    /// An enum variant, by a constructor spelling visible where the pattern
    /// is written: `Binary`, or `kinds.Binary` for an imported enum.
    Tag { constructor: Name },
    /// A variant of this error family, as `Type::ErrorFamily` names it.
    Error { family: Name },
}

impl InferredVariantPattern {
    /// The pattern the qualified spelling parses to, given the `.Name`
    /// pattern as parsed.
    pub fn qualify(
        &self,
        kind: &crate::syntax::arena::ArenaPatternKind,
    ) -> crate::syntax::arena::ArenaPatternKind {
        use crate::syntax::arena::ArenaPatternKind;
        match (self, kind) {
            (Self::Tag { constructor }, ArenaPatternKind::Constructor { arg, .. }) => {
                ArenaPatternKind::Constructor {
                    name: *constructor,
                    arg: *arg,
                }
            }
            (Self::Tag { constructor }, ArenaPatternKind::ErrorVariant { fields, .. }) => {
                match constructor.as_str().rsplit_once('.') {
                    Some((namespace, variant)) => ArenaPatternKind::ErrorVariant {
                        family: Name::intern(namespace),
                        variant: Name::intern(variant),
                        fields: *fields,
                    },
                    None => ArenaPatternKind::Binding(*constructor),
                }
            }
            (
                Self::Error { family },
                ArenaPatternKind::ErrorVariant {
                    variant, fields, ..
                },
            ) => ArenaPatternKind::ErrorVariant {
                family: *family,
                variant: *variant,
                fields: *fields,
            },
            _ => kind.clone(),
        }
    }
}

/// The argument binding of one error constructor call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckedErrorConstructor {
    /// The payload field each argument supplies, in source order.
    pub fields: Vec<Name>,
    /// The call omitted the message of a variant declared without a payload;
    /// the message is then the family and variant name.
    pub default_message: bool,
}

/// One constructor call of a variant declared as `Variant(message: Str)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessagePayloadConstructor {
    /// The checked family name, as `Type::ErrorFamily` carries it.
    pub family: Name,
    pub variant: Name,
    /// The `message: value` (or `message:`) argument and its value, when the
    /// call names the field instead of passing it positionally.
    pub named_message: Option<(Span, Span)>,
}

/// A leading-dot variant's checked selection or scoped deferred requirement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InferredVariant {
    Deferred { variant: Name, families: std::sync::Arc<[Name]> },
    Tag {
        type_name: Name,
        variant: Name,
        field_types: Vec<Type>,
    },
    /// `family` is the checked family name, as `Type::ErrorFamily` carries it.
    Error { family: Name, variant: Name },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CheckOptions {
    pub interactive_commands: Option<fn(&str) -> bool>,
    pub reveal_types: bool,
    /// Check every embedded implementation body. A check whose output feeds
    /// lowering needs their facts; other checks only need the bodies whose
    /// inferred returns shape a signature.
    pub embedded_bodies: bool,
}

impl CheckOptions {
    /// Publish the checked facts required to prepare a program for execution.
    pub fn for_execution() -> Self {
        Self {
            embedded_bodies: true,
            ..Self::default()
        }
    }

    /// Publish the facts and revealed types shown by `xsht check`.
    pub fn for_check_cli() -> Self {
        Self {
            reveal_types: true,
            embedded_bodies: true,
            ..Self::default()
        }
    }

    /// Check interactive command statements using the caller's command set.
    pub fn for_interactive_commands(interactive_commands: fn(&str) -> bool) -> Self {
        Self {
            interactive_commands: Some(interactive_commands),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnnotationFact {
    pub kind: AnnotationFactKind,
    pub ty: Type,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnnotationFactKind {
    Binding {
        span: Span,
        initializer: Span,
        exported: bool,
    },
    DefaultedParam {
        span: Span,
        default: Span,
    },
    InferredPureReturn {
        body: Span,
    },
    ExportedProcReturn {
        body: Span,
    },
}

#[derive(Clone, Debug, Default)]
pub(super) struct BindingSchemaFacts {
    expectation: Option<super::constants::SchemaExpectation>,
    origin: Option<super::constants::SchemaExpectation>,
}

#[derive(Clone, Debug)]
pub(super) struct Binding {
    id: Option<BindingId>,
    recovery: bool,
    static_namespace: bool,
    /// An immutable unannotated copy of a static import.
    static_import_copy: bool,
    static_contract_source: Option<Name>,
    callable_alias: Option<CallableAlias>,
    ty: Type,
    latent_stream_error: bool,
    stream_origins: stream_origins::StreamOrigins,
    mutable: bool,
    pure_local_mutation: bool,
    parallel_callback_depth: usize,
    unrefined_ty: Option<Type>,
    proof: proof::BindingProof,
    boolean_proof: Option<Arc<proof::ConditionNarrowings>>,
    guarded_field_views: Arc<[(proof::Narrowing, Type)]>,
    schemas: BindingSchemaFacts,
}

impl Binding {
    fn names_static_import(&self) -> bool { self.static_namespace || self.static_import_copy }

    fn new(ty: Type, mutable: bool) -> Self {
        Self {
            id: None,
            recovery: false,
            callable_alias: None,
            static_namespace: false,
            static_import_copy: false,
            static_contract_source: None,
            stream_origins: stream_origins::StreamOrigins::unproven(&ty),
            ty,
            latent_stream_error: false,
            mutable,
            pure_local_mutation: false,
            parallel_callback_depth: 0,
            unrefined_ty: None,
            proof: proof::BindingProof::default(),
            boolean_proof: None,
            guarded_field_views: Arc::from([]),
            schemas: BindingSchemaFacts::default(),
        }
    }

    fn pure_local_var(ty: Type) -> Self {
        Self { pure_local_mutation: true, ..Self::new(ty, true) }
    }
}

#[derive(Clone, Copy)]
enum ValueBindingLookup<'a> {
    Found(&'a Binding),
    Missing,
    NoSite,
}

impl<'a> ValueBindingLookup<'a> {
    fn binding(self) -> Option<&'a Binding> {
        match self {
            Self::Found(binding) => Some(binding),
            Self::Missing | Self::NoSite => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct FunctionSig {
    effect_declaration: Option<EffectDeclarationId>,
    is_alias: bool,
    definition: Option<Span>,
    definition_target: Option<CheckedFunctionTarget>,
    scheme: Arc<super::schemes::TypeScheme>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct FunctionDeclarationId(EffectDeclarationId);

impl FunctionDeclarationId {
    pub(super) fn new(effect_declaration: EffectDeclarationId) -> Self {
        Self(effect_declaration)
    }

    pub(super) fn effect_declaration(self) -> EffectDeclarationId {
        self.0
    }
}

#[derive(Clone, Debug)]
pub(super) struct PendingFunctionSig {
    kind: crate::sema::types::CallableKind,
    exported: bool,
    effect_declaration: Option<EffectDeclarationId>,
    is_alias: bool,
    definition: Option<Span>,
    definition_target: Option<CheckedFunctionTarget>,
    solver_level: u32,
    return_authority: TypeAuthority,
    body_checked: bool,
    constructor_instances: BTreeMap<Span, super::constants::CheckedRecordConstructor>,
    callable: PendingCallable,
}

impl PendingFunctionSig {
    pub(super) fn kind(&self) -> crate::sema::types::CallableKind {
        self.kind
    }

    pub(super) fn effect_declaration(&self) -> Option<EffectDeclarationId> {
        self.effect_declaration
    }

    pub(super) fn definition(&self) -> Option<Span> {
        self.definition
    }

    pub(super) fn definition_target(&self) -> Option<CheckedFunctionTarget> {
        self.definition_target
    }

    pub(super) fn solver_level(&self) -> u32 {
        self.solver_level
    }

    pub(super) fn body_checked(&self) -> bool {
        self.body_checked
    }

    pub(super) fn reopen_body(&mut self) {
        self.body_checked = false;
    }

    pub(super) fn mark_body_checked(&mut self) {
        self.body_checked = true;
    }

    pub(super) fn reject_generalization(&mut self) {
        self.callable = PendingCallable::Rejected;
    }

    pub(super) fn provisional(&self) -> Option<&PendingCallableShape> {
        match &self.callable {
            PendingCallable::Provisional(shape) => Some(shape),
            PendingCallable::Generalized(_) | PendingCallable::Rejected => None,
        }
    }

    pub(super) fn provisional_mut(&mut self) -> Option<&mut PendingCallableShape> {
        match &mut self.callable {
            PendingCallable::Provisional(shape) => Some(shape),
            PendingCallable::Generalized(_) | PendingCallable::Rejected => None,
        }
    }

    pub(super) fn generalized(&self) -> Option<&Arc<super::schemes::CallableScheme>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.callable),
        }
    }

    pub(super) fn generalized_scope(&self) -> Option<&super::constraints::CallableGeneralizationScope> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.generalization_scope),
        }
    }

    pub(super) fn generalized_body_types(
        &self,
    ) -> Option<&BTreeMap<ExprId, super::schemes::SchemeType>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.body_types),
        }
    }

    pub(super) fn generalized_noncompleting_expressions(&self) -> Option<&std::collections::BTreeSet<ExprId>> {
        match &self.callable {
            PendingCallable::Generalized(callable) => Some(&callable.noncompleting_expressions),
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
        }
    }

    pub(super) fn generalized_constructor_producers(&self) -> Option<&BTreeMap<ExprId, super::schemes::NonmaterialConstructor>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.constructor_producers),
        }
    }

    pub(super) fn generalized_constructor_instances(&self) -> Option<&BTreeMap<ExprId, super::constants::CheckedRecordConstructor<super::schemes::SchemeType>>> {
        match &self.callable {
            PendingCallable::Generalized(callable) => Some(&callable.constructor_instances),
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
        }
    }

    pub(super) fn generalized_tail_types(
        &self,
    ) -> Option<&BTreeMap<StmtId, super::schemes::SchemeType>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.tail_types),
        }
    }

    pub(super) fn generalized_registered_calls(&self) -> Option<&BTreeMap<ExprId, Arc<super::schemes::RegisteredCallPlan>>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.registered_calls),
        }
    }

    pub(super) fn generalized_guard_scopes(&self) -> Option<&super::guarded_requirements::GuardBodyScopes> {
        match &self.callable {
            PendingCallable::Generalized(callable) => Some(&callable.guard_scopes),
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
        }
    }

    pub(super) fn generalized_read_bindings(&self) -> Option<&std::collections::BTreeSet<BindingId>> {
        match &self.callable {
            PendingCallable::Provisional(_) | PendingCallable::Rejected => None,
            PendingCallable::Generalized(callable) => Some(&callable.read_bindings),
        }
    }

    pub(super) fn generalize(
        &mut self,
        callable: Arc<super::schemes::CallableScheme>,
        generalization_scope: super::constraints::CallableGeneralizationScope,
        body_types: BTreeMap<ExprId, super::schemes::SchemeType>,
        noncompleting_expressions: std::collections::BTreeSet<ExprId>,
        constructor_producers: BTreeMap<ExprId, super::schemes::NonmaterialConstructor>,
        constructor_instances: BTreeMap<ExprId, super::constants::CheckedRecordConstructor<super::schemes::SchemeType>>,
        tail_types: BTreeMap<StmtId, super::schemes::SchemeType>,
        registered_calls: BTreeMap<ExprId, Arc<super::schemes::RegisteredCallPlan>>,
        read_bindings: std::collections::BTreeSet<BindingId>,
        guard_scopes: super::guarded_requirements::GuardBodyScopes,
    ) {
        assert!(
            matches!(self.callable, PendingCallable::Provisional(_)),
            "a provisional callable shape generalizes once"
        );
        self.constructor_instances.clear();
        self.callable = PendingCallable::Generalized(Box::new(GeneralizedCallable {
            callable,
            generalization_scope,
            body_types,
            noncompleting_expressions,
            constructor_producers,
            constructor_instances,
            tail_types,
            registered_calls,
            read_bindings, guard_scopes,
        }));
    }
}

#[derive(Clone, Debug)]
struct GeneralizedCallable {
    callable: Arc<super::schemes::CallableScheme>,
    generalization_scope: super::constraints::CallableGeneralizationScope,
    body_types: BTreeMap<ExprId, super::schemes::SchemeType>,
    noncompleting_expressions: std::collections::BTreeSet<ExprId>,
    constructor_producers: BTreeMap<ExprId, super::schemes::NonmaterialConstructor>,
    constructor_instances: BTreeMap<ExprId, super::constants::CheckedRecordConstructor<super::schemes::SchemeType>>,
    tail_types: BTreeMap<StmtId, super::schemes::SchemeType>,
    registered_calls: BTreeMap<ExprId, Arc<super::schemes::RegisteredCallPlan>>,
    read_bindings: std::collections::BTreeSet<BindingId>,
    guard_scopes: super::guarded_requirements::GuardBodyScopes,
}

#[derive(Clone, Debug)]
enum PendingCallable {
    Provisional(PendingCallableShape),
    Generalized(Box<GeneralizedCallable>),
    Rejected,
}

#[derive(Clone, Debug)]
pub(super) struct PendingCallableShape {
    params: Vec<PendingFunctionParamSig>,
    return_ty: Type,
    return_schema: Option<super::constants::SchemaExpectation>,
    explicit_return: bool,
}

impl PendingCallableShape {
    fn params(&self) -> &[PendingFunctionParamSig] {
        &self.params
    }

    pub(super) fn return_ty(&self) -> &Type {
        &self.return_ty
    }
}

#[derive(Clone, Debug)]
struct PendingFunctionParamSig {
    signature: FunctionParamSig,
    authority: TypeAuthority,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TypeAuthority {
    Explicit,
    Default,
    Inferred,
}

#[derive(Clone, Debug)]
pub(super) struct FunctionParamSig {
    name: Name,
    ty: Type,
    schema_expectation: Option<super::constants::SchemaExpectation>,
    defaulted: bool,
    rest: bool,
}

#[derive(Clone, Debug)]
pub(super) enum DeclarationEffects {
    Pending(EffectDeclarationId),
    Checked(CheckedEffects),
}

impl DeclarationEffects {
    fn into_checked(self) -> Option<CheckedEffects> {
        match self { Self::Pending(_) => None, Self::Checked(effects) => Some(effects) }
    }
}

#[derive(Clone, Debug)]
pub(super) enum InvocationEffects {
    Pending(EffectDeclarationId),
    Checked(crate::sema::types::CallableEffects),
}

#[derive(Clone, Debug)]
pub(super) struct FunctionCallContract {
    pub(super) params: Vec<FunctionParamSig>,
    pub(super) return_ty: Type,
    pub(super) effects: InvocationEffects,
    pub(super) effect_declaration: Option<EffectDeclarationId>,
    pub(super) definition_target: Option<CheckedFunctionTarget>,
    instantiation: Option<PendingCallInstantiation>,
}

type PendingInstantiation = super::value_materialization::InstantiationEvidence<Type, PendingCallInstantiation>;

type PendingCallInstantiation = (
    Arc<super::schemes::CallableScheme>,
    super::constraints::InstantiatedScheme,
);

impl FunctionSig {
    pub(super) fn ground(
        kind: crate::sema::types::CallableKind,
        effect_declaration: Option<EffectDeclarationId>,
        is_alias: bool,
        definition: Option<Span>,
        definition_target: Option<CheckedFunctionTarget>,
        params: Vec<FunctionParamSig>,
        return_ty: Type,
        return_schema: Option<super::constants::SchemaExpectation>,
        effects: Option<Vec<Effect>>,
        inferred_effects: bool,
        explicit_return: bool,
    ) -> Option<Self> {
        let params = params
            .into_iter()
            .map(|parameter| super::schemes::SchemeParameter {
                name: parameter.name,
                ty: super::schemes::SchemeType::Ground(parameter.ty),
                schema_expectation: parameter.schema_expectation.map(|schema| schema.map(&mut |ty| super::schemes::SchemeType::Ground(ty.clone()))),
                defaulted: parameter.defaulted,
                rest: parameter.rest,
            })
            .collect();
        let callable = super::schemes::CallableScheme::new(
            Vec::new(),
            Vec::new(),
            params,
            super::schemes::SchemeType::Ground(return_ty),
            return_schema.map(|schema| schema.map(&mut |ty| super::schemes::SchemeType::Ground(ty.clone()))),
            explicit_return,
            super::schemes::CallableRequirements::default(),
        )
        .ok()?;
        let scheme = super::schemes::TypeScheme::with_callable(
            kind,
            Arc::new(callable),
            CheckedEffects::from_clause(effects),
            inferred_effects,
        )
        .ok()?;
        Some(Self {
            effect_declaration,
            is_alias,
            definition,
            definition_target,
            scheme: Arc::new(scheme),
        })
    }

    pub(super) fn effect_declaration(&self) -> Option<EffectDeclarationId> {
        self.effect_declaration
    }

    pub(super) fn definition(&self) -> Option<Span> {
        self.definition
    }

    pub(super) fn definition_target(&self) -> Option<CheckedFunctionTarget> {
        self.definition_target
    }

    pub(super) fn scheme(&self) -> &Arc<super::schemes::TypeScheme> {
        &self.scheme
    }
}

#[derive(Clone, Debug)]
pub(super) enum DeclarationInferenceState {
    Pending(PendingFunctionSig),
    Checked(FunctionSig),
}

#[derive(Clone, Debug, Default)]
pub(super) struct DeclarationInference {
    states: Vec<(FunctionDeclarationId, DeclarationInferenceState)>,
    slots: FxHashMap<FunctionDeclarationId, u32>,
    ordered_slots: Vec<u32>,
}

impl DeclarationInference {
    pub(super) fn insert_pending(
        &mut self,
        id: FunctionDeclarationId,
        signature: PendingFunctionSig,
    ) {
        let slot = u32::try_from(self.states.len()).expect("declaration inference slot overflow");
        assert!(
            self.slots.insert(id, slot).is_none(),
            "a function declaration enters inference once"
        );
        self.states.push((id, DeclarationInferenceState::Pending(signature)));
        let position = self.ordered_slots.partition_point(|&other| self.states[other as usize].0 < id);
        self.ordered_slots.insert(position, slot);
    }

    fn state(&self, id: FunctionDeclarationId) -> Option<&DeclarationInferenceState> {
        self.slots.get(&id).map(|&slot| &self.states[slot as usize].1)
    }

    fn state_mut(&mut self, id: FunctionDeclarationId) -> Option<&mut DeclarationInferenceState> {
        self.slots.get(&id).map(|&slot| &mut self.states[slot as usize].1)
    }

    pub(super) fn pending(&self, id: FunctionDeclarationId) -> Option<&PendingFunctionSig> {
        match self.state(id)? {
            DeclarationInferenceState::Pending(signature) => Some(signature),
            DeclarationInferenceState::Checked(_) => None,
        }
    }

    pub(super) fn pending_mut(
        &mut self,
        id: FunctionDeclarationId,
    ) -> Option<&mut PendingFunctionSig> {
        match self.state_mut(id)? {
            DeclarationInferenceState::Pending(signature) => Some(signature),
            DeclarationInferenceState::Checked(_) => None,
        }
    }

    pub(super) fn checked(&self, id: FunctionDeclarationId) -> Option<&FunctionSig> {
        match self.state(id)? {
            DeclarationInferenceState::Pending(_) => None,
            DeclarationInferenceState::Checked(signature) => Some(signature),
        }
    }

    pub(super) fn mark_checked(
        &mut self,
        id: FunctionDeclarationId,
        signature: FunctionSig,
    ) -> Result<(), FunctionSig> {
        match self.state_mut(id) {
            Some(state @ DeclarationInferenceState::Pending(_)) => {
                *state = DeclarationInferenceState::Checked(signature);
                Ok(())
            }
            Some(DeclarationInferenceState::Checked(_)) | None => Err(signature),
        }
    }

    pub(super) fn pending_iter_mut(
        &mut self,
    ) -> impl Iterator<Item = &mut PendingFunctionSig> {
        let mut states = self.states.iter_mut().map(|(_, state)| Some(state)).collect::<Vec<_>>();
        self.ordered_slots.iter().filter_map(move |&slot| match states[slot as usize].take()? {
            DeclarationInferenceState::Pending(signature) => Some(signature),
            DeclarationInferenceState::Checked(_) => None,
        })
    }

    pub(super) fn pending_entries(
        &self,
    ) -> impl Iterator<Item = (FunctionDeclarationId, &PendingFunctionSig)> {
        self.ordered_slots.iter().filter_map(|&slot| match &self.states[slot as usize] {
            (id, DeclarationInferenceState::Pending(signature)) => Some((*id, signature)),
            (_, DeclarationInferenceState::Checked(_)) => None,
        })
    }
}


#[derive(Clone, Debug)]
pub struct TagVariantInfo {
    pub type_name: Name,
    pub field_count: usize,
    pub field_types: Vec<Type>,
}

#[derive(Clone, Debug)]
pub(super) struct TypeAnnRef {
    program: Arc<ArenaProgram>,
    id: TypeExprId,
}

impl TypeAnnRef {
    pub(super) fn new(program: Arc<ArenaProgram>, id: TypeExprId) -> Self {
        Self { program, id }
    }
}

/// An `Any` expression a `.require(T)?` fix may follow.
#[derive(Clone, Debug)]
pub(super) struct DynamicRequireReceiver {
    /// The expression must be parenthesized before the suffix.
    grouped: bool,
    /// The target a bare `.require()` infers at this position, which the
    /// fix leaves implicit, as `lint.inferred-require-target` asks.
    inferred: Option<Type>,
}

#[derive(Clone, Debug)]
pub(super) enum TypeDefBody {
    Parameterized(usize),
    Declared(Arc<ArenaProgram>, crate::syntax::arena::TypeDefId),
    Resolved(Type),
    Alias(TypeAnnRef),
    RecordSchema(Vec<SchemaField>),
    ModuleContract {
        definition: crate::syntax::arena::TypeDefId,
        entries: Vec<ModuleContractEntry>,
        exact: bool,
    },
    TagUnion(Vec<TagVariant>),
}

#[derive(Clone, Debug)]
pub(super) struct SchemaField {
    name: Name,
    ty: TypeAnnRef,
}

#[derive(Clone, Debug)]
pub(super) struct ModuleContractEntry {
    name: Name,
    optional: bool,
    kind: ModuleContractEntryKind,
}

#[derive(Clone, Debug)]
pub(super) enum ModuleContractEntryKind {
    Value(TypeAnnRef),
    Proc {
        params: Vec<ContractParam>,
        effects: Option<Vec<Effect>>,
        return_ty: TypeAnnRef,
    },
    Pure {
        params: Vec<ContractParam>,
        return_ty: TypeAnnRef,
    },
}

#[derive(Clone, Debug)]
pub(super) struct ContractParam {
    source: crate::syntax::arena::ArenaParam,
    name: Name,
    program: Arc<ArenaProgram>,
    ty: Option<TypeAnnRef>,
    defaulted: bool,
    rest: bool,
}

#[derive(Clone, Debug)]
pub(super) struct TagVariant {
    type_name: Name,
    name: Name,
    fields: Vec<TypeAnnRef>,
}

/// Builtin error families and enum variants, built once per process. Every
/// name they hold is a preloaded symbol, so the tables are valid in every
/// symbol owner.
struct BuiltinCheckTables {
    error_facets: Vec<Name>,
    error_families: Vec<(Name, ErrorFamilyInfo)>,
    enum_variants: Vec<(Name, QualifiedName, TagVariantInfo)>,
}

impl BuiltinCheckTables {
    fn get() -> &'static Self {
        static TABLES: std::sync::OnceLock<BuiltinCheckTables> = std::sync::OnceLock::new();
        TABLES.get_or_init(Self::build)
    }

    fn build() -> Self {
        // The built-in facet vocabulary is valid in patterns everywhere; user
        // `error` declarations extend it within their scope.
        let error_facets = xsh_registry::errors::ErrorFacet::ALL.iter().map(|facet| Name::intern(facet.name())).collect();
        let mut error_families = Vec::new();
        for family in xsh_registry::errors::builtin_error_families() {
            let fields = family.fields.iter()
                .map(|field| (Name::intern(field.name), crate::modules::signature::convert_type(&field.ty)))
                .collect::<Vec<_>>();
            let mut variants = BTreeMap::new();
            for variant in family.variants {
                variants.insert(
                    Name::intern(variant.name),
                    ErrorVariantInfo::declared(fields.clone(), variant.facets.iter().map(|facet| Name::intern(facet.name())).collect()),
                );
            }
            let family_name = if family.name == "ProcessError" { Name::PROCESS_ERROR } else { Name::intern(family.name) };
            error_families.push((family_name, ErrorFamilyInfo { variants: Arc::new(variants) }));
        }
        let mut enum_variants = Vec::new();
        for entry in xsh_registry::enums::builtin_enums() {
            let type_name = Name::intern(entry.name);
            for variant in entry.variants {
                let variant_name = Name::intern(variant.name);
                let field_types: Vec<_> = variant.payload.iter().map(|payload| crate::modules::signature::convert_type(&payload())).collect();
                let info = TagVariantInfo { type_name, field_count: field_types.len(), field_types };
                enum_variants.push((Name::dotted(type_name, variant_name), QualifiedName::new(type_name, variant_name), info));
            }
        }
        debug_assert!(error_families.iter().all(|(name, _)| name.is_preloaded()));
        debug_assert!(enum_variants.iter().all(|(qualified, _, _)| qualified.is_preloaded()));
        Self { error_facets, error_families, enum_variants }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ErrorFamilyInfo {
    pub variants: Arc<BTreeMap<Name, ErrorVariantInfo>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ErrorVariantInfo {
    pub fields: ErrorPayloadFields,
    pub facets: Vec<Name>,
    /// The variant was declared without a payload. `fields` is then the one
    /// `message: Str` every error carries, and the constructor takes it as a
    /// single optional positional argument instead of by name.
    pub implicit_message: bool,
}

impl ErrorVariantInfo {
    /// The facts of a variant from the payload fields its declaration wrote.
    pub fn declared(payload: impl IntoIterator<Item = (Name, Type)>, facets: Vec<Name>) -> Self {
        let fields = ErrorPayloadFields::from_declared(payload);
        if fields.is_empty() {
            Self {
                fields: ErrorPayloadFields::from_declared([(Name::intern("message"), Type::Str)]),
                facets,
                implicit_message: true,
            }
        } else {
            Self {
                fields,
                facets,
                implicit_message: false,
            }
        }
    }
}

/// A variant's payload fields in the order the declaration wrote them, which
/// is the order positional constructor arguments fill them. Names are unique.
/// A name-sorted map here would make `V(path, owner)` bind by spelling.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ErrorPayloadFields(Vec<(Name, Type)>);

impl ErrorPayloadFields {
    /// Keeps the first field of each name; the declaration check reports the
    /// duplicates.
    pub fn from_declared(declared: impl IntoIterator<Item = (Name, Type)>) -> Self {
        let mut fields: Vec<(Name, Type)> = Vec::new();
        for (name, ty) in declared {
            if fields.iter().all(|(existing, _)| *existing != name) {
                fields.push((name, ty));
            }
        }
        Self(fields)
    }

    pub fn get(&self, name: &Name) -> Option<&Type> {
        self.0
            .iter()
            .find_map(|(field, ty)| (field == name).then_some(ty))
    }

    pub fn contains_key(&self, name: &Name) -> bool {
        self.get(name).is_some()
    }

    /// Field names in declaration order.
    pub fn keys(&self) -> impl Iterator<Item = &Name> {
        self.0.iter().map(|(name, _)| name)
    }

    pub fn values(&self) -> impl Iterator<Item = &Type> {
        self.0.iter().map(|(_, ty)| ty)
    }

    /// The first two of the leading `count` fields that some value fits both
    /// of, so exchanging positional arguments between them could still check.
    pub fn positional_conflict(&self, count: usize) -> Option<(Name, Name)> {
        let filled = &self.0[..count.min(self.0.len())];
        filled
            .iter()
            .enumerate()
            .find_map(|(index, (left, left_ty))| {
                filled[index + 1..]
                    .iter()
                    .find(|(_, right_ty)| {
                        crate::sema::constants::types_may_share_a_value(left_ty, right_ty)
                    })
                    .map(|(right, _)| (*left, *right))
            })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What the item `.` denotes inside the innermost callback block being
/// checked. Only callback blocks push a frame; branch, scope, and handler
/// blocks nested in a callback see the callback's item.
#[derive(Clone, Debug)]
enum ItemFrame {
    /// A one-parameter callback written without `|name|`, whose only
    /// parameter is spelled `.`. `used` records whether the body spelled it.
    Implicit { ty: Type, used: bool, stage: bool },
    /// A callback whose parameters are written out, or that takes two: `.`
    /// would be a second spelling of a named value, so it is rejected.
    Named { param: NamedItem, stage: bool },
}

/// How a callback that rejects `.` spells its item instead.
#[derive(Clone, Copy, Debug)]
enum NamedItem {
    Param(Name),
    Discarded,
    /// `fold`/`reduce`: the item is the second of `|acc, item|`.
    Accumulated,
}

pub(crate) fn item_binding() -> Name {
    Name::intern(".")
}

impl ItemFrame {
    fn is_stage(&self) -> bool {
        match self {
            Self::Implicit { stage, .. } | Self::Named { stage, .. } => *stage,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct UserModuleSig {
    namespace: Name,
    module_type: Arc<std::sync::OnceLock<(Type, bool)>>,
    identity_schemes: Arc<std::sync::OnceLock<FxHashMap<usize, Arc<super::schemes::TypeScheme>>>>,
    scheme_callables: Option<Arc<super::scheme_callable::SchemeCallableTable>>,
    values: BTreeMap<Name, Type>,
    procs: FxHashMap<Name, FunctionSig>,
    pures: FxHashMap<Name, FunctionSig>,
    streams: FxHashMap<Name, FunctionSig>,
    /// The callable requirement at each path below a value export, from
    /// the schemas its annotation names.
    value_contracts: BTreeMap<Vec<super::constants::SchemaComponent>, Vec<CheckedCallableContract>>,
    types: BTreeMap<Name, TypeDefBody>,
    resolved_types: BTreeMap<Name, Type>,
    tag_variants: BTreeMap<Name, TagVariantInfo>,
    error_families: BTreeMap<Name, ErrorFamilyInfo>,
}

impl UserModuleSig {
    fn new(namespace: Name) -> Self {
        Self {
            namespace,
            module_type: Arc::new(std::sync::OnceLock::new()),
            identity_schemes: Arc::new(std::sync::OnceLock::new()),
            scheme_callables: None,
            values: BTreeMap::new(),
            procs: FxHashMap::default(),
            pures: FxHashMap::default(),
            streams: FxHashMap::default(),
            value_contracts: BTreeMap::new(),
            types: BTreeMap::new(),
            resolved_types: BTreeMap::new(),
            tag_variants: BTreeMap::new(),
            error_families: BTreeMap::new(),
        }
    }
}

/// A producer accepts failures even in callbacks that cannot emit its items.
/// Keeping its return contract distinct from its yield permission prevents a
/// callback boundary from accidentally forbidding error propagation.
#[derive(Clone, PartialEq)]
enum ReturnContext {
    Function(Type),
    Producer,
}

impl ReturnContext {
    fn ty(&self) -> &Type {
        match self {
            Self::Function(ty) => ty,
            Self::Producer => &Type::Unit,
        }
    }

    fn accepts_failure(&self) -> bool {
        match self {
            Self::Function(ty) => ty.is_result(),
            Self::Producer => true,
        }
    }
}

#[derive(Clone)]
struct ValueLoopResult {
    depth: usize,
    expected: Option<Type>,
    values: Vec<(Type, Span)>,
}

#[derive(Clone)]
struct ProcCompletionBoundary {
    owner: EffectDeclarationId,
    return_ty: Type,
}

#[derive(Clone, Default)]
struct BoundaryContext {
    current_return: Option<ReturnContext>,
    proc_completion: Option<ProcCompletionBoundary>,
    current_yield: Option<Type>,
    in_pure: bool,
    in_test: bool,
    current_effects: Option<Vec<Effect>>,
    effect_owner: Option<EffectDeclarationId>,
    return_schema: Option<super::constants::SchemaExpectation>,
    expected_schema: Option<super::constants::SchemaExpectation>,
    /// The `collect` expression a `yield` here appends to.
    collect_scope: Option<collect::CollectScope>,
    error_boundary_errors: Vec<Vec<(super::wrapper_operation::WrapperErrorContribution<Type>, Span)>>,
    /// What an inferred source may fail with inside each error boundary.
    error_boundary_admits: Vec<Type>,
    retry_attempt_depth: usize,
    /// `retry` attempts are a subset of the error boundaries.
    retry_block_depth: usize,
    /// A producer cannot suspend while its deadline remains open.
    within_block_depth: usize,
    parallel_callback_depth: usize,
    env_scope_parallel_depth: usize,
    loop_depth: usize,
    value_loops: Vec<ValueLoopResult>,
    stream_loops: Vec<stream_origins::StreamLoopFrame>,
    stream_flow: stream_origins::StreamFlow,
    block_depth: usize,
    in_defer_block: bool,
    in_signal_hook: bool,
    item_frames: Vec<ItemFrame>,
    context_scope_depths: Vec<usize>,
    /// A statement-shaped scope consumes its body only in a value tail.
    context_scope_tail_value: bool,
    // The effects enclosing `without` regions exclude, outermost first.
    excluded_effects: Vec<effect_bounds::ExcludedEffect>,
    /// The direct function tail consumes a Result[Unit] as a statement and
    /// propagates its failure rather than handing that failure back as data.
    result_unit_function_tail: Option<crate::syntax::arena::StmtId>,
    /// The next expression is a control position of a condition.
    control_condition: bool,
    target_variant_equality: Option<Span>,
    /// Control positions extend through the operands of `!`, `and`, and `or`.
    in_control_position: bool,
}

#[derive(Clone)]
struct DeferredWrite {
    name: Name,
    proof: proof::BindingProof,
    paths: Vec<Arc<[Name]>>,
}

#[derive(Clone, Default)]
struct CheckerScope {
    bindings: Arc<FxHashMap<Name, Binding>>,
    deferred_writes: Vec<DeferredWrite>,
    guard: Option<super::constraints::WrapperOperationId>,
}

impl std::ops::Deref for CheckerScope {
    type Target = FxHashMap<Name, Binding>;
    fn deref(&self) -> &Self::Target { &self.bindings }
}

impl std::ops::DerefMut for CheckerScope {
    fn deref_mut(&mut self) -> &mut Self::Target { Arc::make_mut(&mut self.bindings) }
}

impl<'a> IntoIterator for &'a CheckerScope {
    type Item = (&'a Name, &'a Binding);
    type IntoIter = std::collections::hash_map::Iter<'a, Name, Binding>;
    fn into_iter(self) -> Self::IntoIter { self.bindings.iter() }
}

impl<'a> IntoIterator for &'a mut CheckerScope {
    type Item = (&'a Name, &'a mut Binding);
    type IntoIter = std::collections::hash_map::IterMut<'a, Name, Binding>;
    fn into_iter(self) -> Self::IntoIter { Arc::make_mut(&mut self.bindings).iter_mut() }
}

#[derive(Clone)]
pub struct Checker {
    checked_declarations: CheckedDeclarations,
    resolved_type_expressions: ResolvedTypeExpressions,
    resolved_bindings: Arc<ResolvedBindings>,
    prepared_bindings: Option<PreparedBindings>,
    assignment_facts: assignment_facts::AssignmentFacts,
    resolved_command_sites: BTreeMap<(Span, Name), BindingId>,
    boundary: BoundaryContext,
    local_inference: local_inference::LocalInference,
    pub(super) type_constraints: super::constraints::TypeConstraints,
    scheme_callables: Arc<std::sync::Mutex<super::scheme_callable::SchemeCallableTable>>,
    scheme_callable_calls: BTreeMap<crate::sema::schemes::InstantiationSite<Span>, super::types::SchemeCallableId>,
    static_callable_aliases: BTreeMap<Span, StaticCallableAlias>,
    typed_callable_calls: BTreeMap<Span, crate::sema::types::SharedCallable>,
    selected_function_calls: BTreeMap<Span, CheckedFunctionTarget>,
    selected_function_value_references: BTreeSet<Span>,
    pending_call_instantiations: BTreeMap<super::schemes::InstantiationSite<Span>, PendingInstantiation>,
    provisional_function_calls: BTreeMap<Span, (EffectDeclarationId, FunctionDeclarationId)>,
    call_instantiations: BTreeMap<super::schemes::InstantiationSite<Span>, super::value_materialization::CheckedInstantiation>,
    prepared_function_call_contracts: BTreeMap<Span, FunctionCallContract>,
    reused_call_instances: FxHashMap<usize, Arc<call::ReusedCallInstance>>,
    argument_projection_types: FxHashMap<crate::syntax::arena::ExprId, Type>,
    argument_projection_sources:
        FxHashMap<crate::syntax::arena::ExprId, crate::syntax::arena::ExprId>,
    argument_projection_contexts:
        FxHashMap<crate::syntax::arena::ExprId, (Type, crate::sema::constants::SchemaExpectation)>,
    call_splice_item_contexts: Option<args::CallSpliceItemContexts>,
    record_constructors: RecordConstructors,
    record_constructor_instances: BTreeMap<Span, super::constants::CheckedRecordConstructor>,
    checked_schema_origins: FxHashMap<Span, super::constants::SchemaExpectation>,
    export_schema_alternatives: FxHashMap<Span, Vec<super::constants::SchemaExpectation>>,
    requirement_targets: BTreeMap<Span, RequirementTarget>,
    requirement_expected_targets: BTreeMap<Span, RequirementTarget>,
    constructor_group_depth: usize,
    pending_record_constructors: Vec<(Span, super::constants::SchemaInstance, Type)>,
    /// Each place a statically imported module meets a module contract
    /// that names schemas, held to them once the whole program is checked.
    pending_static_module_contracts: Vec<(crate::syntax::arena::TypeDefId, callable_contract::ContractMet, Span)>,
    /// Whether the program has resolved a module contract, so an
    /// expectation met under inference may pair one with a module.
    module_contracts_declared: bool,
    /// The name of each module contract the program resolved, by definition.
    module_contract_names: FxHashMap<crate::syntax::arena::TypeDefId, Name>,
    /// The name each statically imported module is bound to, by module key.
    static_module_names: FxHashMap<Name, Name>,
    prepared_constants: super::constants::PreparedConstants,
    wire_enums: crate::sema::wire_enums::PreparedWireEnums,
    condition_proofs: FxHashMap<crate::syntax::arena::ExprId, Arc<proof::ConditionNarrowings>>,
    block_exit_bindings: FxHashMap<crate::syntax::arena::BlockId, Vec<CheckerScope>>,
    proven_nonnull_fallback_receivers: BTreeSet<Span>,
    /// How a `check.dynamic-boundary` fix appends `.require(T)?` to each
    /// checked `Any` expression.
    dynamic_require_receivers: FxHashMap<Span, DynamicRequireReceiver>,
    current_namespace: Option<Name>,
    bundle_root_statements: Option<ArenaRange>,
    bundle_module_keys: Option<Arc<[String]>>,
    scopes: Vec<CheckerScope>,
    declaration_inference: DeclarationInference,
    recursive_function_components: Vec<Vec<crate::syntax::arena::FunctionDefId>>,
    procs: FxHashMap<Name, FunctionDeclarationId>,
    byte_script_arguments: bool,
    pures: FxHashMap<Name, FunctionDeclarationId>,
    streams: FxHashMap<Name, FunctionDeclarationId>,
    // Imported signatures and module contracts change only while
    // declarations are collected. Sharing them lets the speculative copy made
    // for each inferred body skip every signature in the program.
    qualified_procs: Arc<FxHashMap<QualifiedName, FunctionSig>>,
    qualified_pures: Arc<FxHashMap<QualifiedName, FunctionSig>>,
    qualified_streams: Arc<FxHashMap<QualifiedName, FunctionSig>>,
    type_defs: FxHashMap<Name, TypeDefBody>,
    type_namespaces: FxHashMap<Name, BTreeMap<Name, Type>>,
    tag_variants: FxHashMap<Name, TagVariantInfo>,
    error_families: FxHashMap<Name, ErrorFamilyInfo>,
    error_family_identities: FxHashMap<Name, Name>,
    error_facets: FxHashSet<Name>,
    resolving_types: Vec<Name>,
    user_modules: Arc<FxHashMap<String, UserModuleSig>>,
    diagnostics: Vec<Diagnostic>,
    annotation_facts: Vec<AnnotationFact>,
    reveal_types: Vec<Diagnostic>,
    expr_types: fact_slots::ExpressionTypes,
    guarded_nodes: BTreeMap<Span, super::constraints::WrapperOperationId>,
    binary_operators: BTreeMap<ExprId, CheckedBinaryOperator>,
    compound_assignment_operations: BTreeMap<ExprId, Span>,
    stream_stage_types: BTreeMap<(Option<Name>, Span), CheckedStreamStage>,
    projections: BTreeMap<Span, CheckedProjection>,
    statement_positions: BTreeMap<Span, StatementPosition>,
    pattern_test_types: FxHashMap<crate::syntax::arena::PatternId, Type>,
    assertion_effect_spans: BTreeSet<Span>,
    statement_expression_spans: BTreeSet<Span>,
    /// Calls whose signature is marked discardable, and each `?` applied to
    /// one. The ignored-value rule reads the propagated span: the value may
    /// be dropped in statement position only after its failure has left.
    discardable_values: BTreeSet<Span>,
    propagating_statements: BTreeSet<Span>,
    discardable_bindings: BTreeSet<Span>,
    propagating_conditions: BTreeSet<Span>,
    plain_result_subjects: BTreeSet<Span>,
    plain_propagations: BTreeSet<Span>,
    redundant_condition_propagations: BTreeSet<Span>,
    unvalidated_command_vectors: BTreeMap<Span, Type>,
    membership_migration_spans: BTreeSet<Span>,
    standard_call_spans: BTreeMap<Span, (String, String)>,
    statically_resolved_call_spans: BTreeSet<Span>,
    api_calls: BTreeMap<Span, CheckedApiCall>,
    argument_bindings: BTreeMap<Span, CheckedArguments>,
    definitely_exiting_block_spans: BTreeSet<Span>,
    handler_input_types: BTreeMap<Span, Type>,
    inferred_variants: BTreeMap<Span, InferredVariant>,
    path_literals: BTreeSet<Span>,
    redundant_variant_qualifiers: BTreeMap<Span, Span>,
    record_constructor_fields: BTreeMap<Span, Vec<Name>>,
    message_payload_constructors: BTreeMap<Span, MessagePayloadConstructor>,
    record_require_migrations: BTreeMap<Span, RecordRequireMigration>,
    error_constructors: BTreeMap<Span, CheckedErrorConstructor>,
    optional_binding_spans: BTreeSet<Span>,
    collect_yields: BTreeMap<Span, Span>,
    from_end_indexes: BTreeMap<Span, u32>,
    conversions: BTreeMap<Span, Conversion>,
    builtin_calls: BTreeMap<Span, CheckedBuiltinCall>,
    result_constructors: BTreeMap<Span, CheckedResultConstructor>,
    cardinality_preserving_collection_calls: BTreeSet<Span>,
    propagating_error_spans: fact_slots::ExpressionSpans,
    settled_captures: FxHashSet<Span>,
    latent_stream_error_spans: BTreeSet<Span>,
    fallible_pipeline_stage_spans: BTreeSet<Span>,
    propagating_stage_callback_spans: BTreeSet<Span>,
    exhaustive_match_spans: BTreeSet<Span>,
    key_validation_boundaries: BTreeMap<Span, GroundKeyValidationBoundary>,
    resource_scopes: BTreeMap<Span, Vec<crate::modules::ManagedResource>>,
    resource_transfers: ResourceTransferFacts,
    same_scope_resource_assignments: rustc_hash::FxHashSet<crate::syntax::arena::StmtId>,
    nested_result_tails: rustc_hash::FxHashMap<BindingId, types::NestedResultTail>,
    result_initializers: rustc_hash::FxHashMap<BindingId, types::ResultInitializer>,
    /// The pattern span of the last arm of the match whose arm pattern is
    /// being checked; `Ok(v)` there can become `v` without hiding a later arm.
    last_match_arm_pattern: Option<Span>,
    text_patterns: BTreeMap<Span, TextPattern>,
    inferred_variant_patterns: BTreeMap<Span, InferredVariantPattern>,
    options: CheckOptions,
    function_return_types: BTreeMap<Span, Type>,
    parameter_types: BTreeMap<Span, Type>,
    callable_extents: BTreeMap<Span, Vec<Span>>,
    condition_operand_types: BTreeMap<Span, Type>,
    pipeline_hole_types: BTreeMap<Span, Type>,
    /// The empty list literal that gives the items in scope no type.
    untyped_items: Option<Span>,
    /// Collected on first use; a checker checks one program.
    return_inference_index: Option<Arc<infer_return::ReturnInferenceIndex>>,
    inferred_returns: Option<Vec<infer_return::InferredReturn>>,
    inferred_propagations: Vec<(Type, Span)>,
    /// Pulls checked before the return type of their pure function is known.
    inferred_pulls: Vec<(Type, crate::sema::schemes::IterationRequirement<Type>, Span)>,
    producer_propagations: BTreeMap<EffectDeclarationId, BTreeMap<Span, Vec<Type>>>,
    // A proc return probe records disagreeing completions instead of reporting them.
    return_conflicts: Option<Vec<(Type, Type, Span)>>,
    inference_reachable: bool,
    collecting_effects: bool,
    record_effects: bool,
    defer_effect_diagnostics: bool,
    deferred_effect_checks: Vec<DeferredEffectCheck>,
    authoritative_effect_graph: bool,
    module_diagnostic_position: usize,
    function_body_check_entries: usize,
    effect_graph: EffectGraph,
    effect_summaries: BTreeMap<EffectDeclarationId, EffectSummary>,
    provisional_stream_origins_read: std::cell::Cell<bool>,
    provisional_stream_declarations_read: std::cell::Cell<bool>,
    stream_loop_header_widened: std::cell::Cell<bool>,
    stream_origin_inputs: stream_origins::StreamOriginInputs,
    stream_origin_outputs: stream_origins::StreamOriginSummaries,
    stream_expr_origins: FxHashMap<Span, stream_origins::StreamOrigins>,
    stream_stmt_origins: FxHashMap<Span, stream_origins::StreamOrigins>,
    stream_argument_binding_cache: std::cell::RefCell<BTreeMap<SourceId, (Arc<ResolvedBindings>, Arc<BTreeMap<Span, Option<BindingId>>>)>>,
    proc_return_sites: BTreeMap<EffectDeclarationId, BTreeMap<Span, Vec<infer_return::CheckedProcReturnSite>>>,
    stream_stmt_results: FxHashSet<Span>,
    stream_origin_owner: Option<EffectDeclarationId>,
    stream_target_definitions: BTreeMap<EffectDeclarationId, CheckedFunctionTarget>,
    /// Set by a probe that read a callee's effects from a module-value type
    /// instead of recording a graph edge, so the probe must repeat until the
    /// summaries it read are the solved ones.
    provisional_effects_read: std::cell::Cell<bool>,
    module_depth: usize,
    root_signal_hooks: FxHashMap<Name, Span>,
    current_exported: bool,
    /// The final top-level statement of the script, whose `Int` value is
    /// consumed as the exit status rather than discarded.
    exit_status_statement: Option<Span>,
    /// The statements written before a postfix `when` or `unless`. A binding
    /// takes no postfix guard, so a fix that turns one of these into
    /// `let _ = ...` would not parse.
    guarded_statements: FxHashSet<Span>,
    /// The `if`, `match`, and block expressions and tail statements checked
    /// so far. Each checks its own tails against what is expected of it, so
    /// a mismatch one of them reports is not reported again for the whole.
    branch_constructs: FxHashSet<Span>,
    /// The expression of the expression statement entered last, tail or
    /// not. A diagnostic whose fix replaces an expression with a statement
    /// compares its span with this before it checks anything nested.
    statement_root: Option<Span>,
}

impl Checker {
    fn enter_callable_boundary(&mut self) -> BoundaryContext {
        std::mem::take(&mut self.boundary)
    }

    fn enter_callback_boundary(&mut self) -> BoundaryContext {
        let mut callback = self.boundary.clone();
        callback.proc_completion = None;
        callback.current_yield = None;
        callback.collect_scope = None;
        callback.loop_depth = 0;
        callback.value_loops.clear();
        callback.stream_loops.clear();
        callback.stream_flow = stream_origins::StreamFlow::Live;
        std::mem::replace(&mut self.boundary, callback)
    }

    fn leave_callback_boundary(&mut self, mut enclosing: BoundaryContext) {
        // Callback failures still occur inside the lexical error boundary;
        // its accumulated error types survive checking the callback body.
        enclosing.error_boundary_errors = std::mem::take(&mut self.boundary.error_boundary_errors);
        self.boundary = enclosing;
    }

    fn leave_cleanup_boundary(&mut self, mut enclosing: BoundaryContext) {
        // Cleanup failures reach the lexical error boundary, but they are
        // not failures of the initializer that registered the cleanup.
        enclosing.error_boundary_errors = std::mem::take(&mut self.boundary.error_boundary_errors);
        self.boundary = enclosing;
    }

    fn prepare_regex_literals(view: &CheckBundleView<'_>) -> Vec<Diagnostic> {
        let program = view.program;
        program
            .arena
            .regex_literals
            .iter()
            .filter(|literal| view.contains_source(literal.span.source_id))
            .filter_map(|literal| {
                crate::modules::regex::prepare_literal(literal)
                    .as_ref()
                    .err()
                    .map(|message| {
                        let diagnostic = Diagnostic::error(format!("invalid regex literal: {message}"))
                            .with_code(DiagnosticCode::CheckRegexLiteral)
                            .with_label(Label::primary(literal.span, "invalid regular expression"));
                        let pattern = literal.pattern.as_bytes();
                        let one_quote = literal.span.end() - literal.span.start() == pattern.len() + r#"rx"""#.len();
                        if one_quote && is_escaped(pattern, pattern.len()) {
                            diagnostic.with_note(RAW_QUOTE_NOTE)
                        } else {
                            diagnostic
                        }
                    })
            })
            .collect()
    }

    pub fn check_arena(program: &crate::syntax::arena::ArenaProgram, source: &str) -> CheckOutput {
        Self::check_arena_with_options(program, source, CheckOptions::default())
    }

    pub fn check_arena_with_options(
        program: &crate::syntax::arena::ArenaProgram,
        source: &str,
        options: CheckOptions,
    ) -> CheckOutput {
        Self::check_arena_with_options_and_type_program(
            program,
            source,
            options,
            Arc::new(program.clone()),
        )
    }

    /// Check an arena-backed program while resolving type references in a
    /// separately owned program.
    pub fn check_arena_with_options_and_type_program(
        program: &crate::syntax::arena::ArenaProgram,
        source: &str,
        options: CheckOptions,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
    ) -> CheckOutput {
        Self::check_arena_with_options_and_type_program_and_sources(
            program,
            source,
            options,
            type_program,
            None,
            program.source_text_source_id(),
        )
    }

    /// Check a loaded program using the text belonging to each source span.
    /// The entry text also controls the builtin `args` type, while imported
    /// modules are checked against their own source files.
    pub fn check_arena_with_sources_and_options(
        program: &crate::syntax::arena::ArenaProgram,
        sources: &SourceMap,
        entry_source_id: SourceId,
        options: CheckOptions,
    ) -> CheckOutput {
        Self::check_arena_with_sources_options_and_type_program(
            program,
            sources,
            entry_source_id,
            options,
            Arc::new(program.clone()),
        )
    }

    /// Check a source-loaded view while resolving type references in an owned
    /// program, using the text and identity for each referenced source span.
    pub fn check_arena_with_sources_options_and_type_program(
        program: &crate::syntax::arena::ArenaProgram,
        sources: &SourceMap,
        entry_source_id: SourceId,
        options: CheckOptions,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
    ) -> CheckOutput {
        let source = sources
            .get(entry_source_id)
            .expect("entry source id must exist in the source map")
            .text();
        Self::check_arena_with_options_and_type_program_and_sources(
            program,
            source,
            options,
            type_program,
            Some(sources),
            Some(entry_source_id),
        )
    }

    /// Observed preparation follows the same selected bundle and checker
    /// as the ordinary source-loaded path, without rechecking the input.
    pub(crate) fn check_arena_with_sources_and_phase_detail(
        program: &crate::syntax::arena::ArenaProgram,
        sources: &SourceMap,
        entry_source_id: SourceId,
        options: CheckOptions,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
        detail: &mut crate::runtime_stats::CheckerPhaseDetail,
    ) -> CheckOutput {
        let source = sources.get(entry_source_id)
            .expect("entry source id must exist in the source map").text();
        let view = CheckBundleView::new(program, Some(sources), Some(entry_source_id));
        Self::check_bundle_for_publication_observed(
            &view, source, options, type_program, view.sources,
            &mut ModuleRecordCache::default(), None, None, Some(detail),
        )
    }

    fn check_arena_with_options_and_type_program_and_sources(
        program: &crate::syntax::arena::ArenaProgram,
        source: &str,
        options: CheckOptions,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
        sources: Option<&SourceMap>,
        entry_source_id: Option<SourceId>,
    ) -> CheckOutput {
        let view = CheckBundleView::new(program, sources, entry_source_id);
        Self::check_bundle_view_with_type_program(&view, source, options, type_program)
    }

    /// Check an immutable borrowed bundle view while reusing an owned program
    /// for type references. Prepared facts stay tied to the selected root and
    /// reachable modules.
    pub fn check_bundle_view_with_type_program(
        view: &CheckBundleView<'_>,
        source: &str,
        options: CheckOptions,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
    ) -> CheckOutput {
        Self::check_bundle_in_session(
            view,
            source,
            options,
            type_program,
            view.sources,
            &mut ModuleRecordCache::default(),
        )
    }

    fn into_output(mut self) -> CheckOutput {
        if let Err((owner, _)) = self.validate_published_stream_origins() {
            self.report_stream_origin_boundary(owner.body);
            self.stream_origin_outputs = stream_origins::StreamOriginSummaries::new();
        }
        assert!(self.pending_call_instantiations.is_empty());
        assert!(self.prepared_function_call_contracts.is_empty());
        let callable_effects = self.callable_effects();
        let checked_declarations = self.take_checked_declarations();
        CheckOutput {
            scheme_callables: Arc::new(self.scheme_callables.lock().expect("checked scheme callable table is poisoned").snapshot()),
            scheme_callable_calls: self.scheme_callable_calls,
            checked_declarations,
            resolved_type_expressions: self.resolved_type_expressions,
            static_callable_aliases: self.static_callable_aliases,
            typed_callable_calls: self.typed_callable_calls,
            selected_function_calls: self.selected_function_calls,
            selected_function_value_references: self.selected_function_value_references,
            call_instantiations: self.call_instantiations,
            local_binding_types: self.local_inference.checked_bindings,
            resolved_bindings: self.resolved_bindings,
            prepared_bindings: self.prepared_bindings,
            assignment_facts: self.assignment_facts,
            function_body_check_entries: self.function_body_check_entries,
            prepared_constants: self.prepared_constants,
            proven_nonnull_fallback_receivers: self.proven_nonnull_fallback_receivers,
            diagnostics: self.diagnostics,
            annotation_facts: self.annotation_facts,
            function_return_types: self.function_return_types,
            record_constructor_instances: self.record_constructor_instances,
            parameter_types: self.parameter_types,
            requirement_targets: self.requirement_targets,
            requirement_expected_targets: self.requirement_expected_targets,
            reveal_types: self.reveal_types,
            expr_types: self.expr_types.into_map(),
            binary_operators: self.binary_operators,
            stream_stage_types: self.stream_stage_types,
            projections: self.projections,
            statement_positions: self.statement_positions,
            function_effect_facts: self.effect_graph.facts(&self.effect_summaries),
            stream_origin_summaries: self.stream_origin_outputs,
            callable_effects,
            assertion_effect_spans: self.assertion_effect_spans,
            statement_expression_spans: self.statement_expression_spans,
            propagating_statements: self.propagating_statements,
            discardable_bindings: self.discardable_bindings,
            propagating_conditions: self.propagating_conditions,
            plain_result_subjects: self.plain_result_subjects,
            plain_propagations: self.plain_propagations,
            redundant_condition_propagations: self.redundant_condition_propagations,
            unvalidated_command_vectors: self.unvalidated_command_vectors,
            membership_migration_spans: self.membership_migration_spans,
            standard_call_spans: self.standard_call_spans,
            statically_resolved_call_spans: self.statically_resolved_call_spans,
            api_calls: self.api_calls,
            argument_bindings: self.argument_bindings,
            definitely_exiting_block_spans: self.definitely_exiting_block_spans,
            handler_input_types: self.handler_input_types,
            inferred_variants: self.inferred_variants,
            path_literals: self.path_literals,
            redundant_variant_qualifiers: self.redundant_variant_qualifiers,
            record_constructor_fields: self.record_constructor_fields,
            message_payload_constructors: self.message_payload_constructors,
            record_require_migrations: self.record_require_migrations,
            error_constructors: self.error_constructors,
            optional_binding_spans: self.optional_binding_spans,
            collect_yields: self.collect_yields,
            from_end_indexes: self.from_end_indexes,
            conversions: self.conversions,
            checked_control_flow: CheckedControlFlowFacts {
                complete: true,
                builtin_calls: self.builtin_calls,
                result_constructors: self.result_constructors,
                cardinality_preserving_collection_calls: self.cardinality_preserving_collection_calls,
                propagating_error_spans: self.propagating_error_spans.into_set(),
                latent_stream_error_spans: self.latent_stream_error_spans,
                fallible_pipeline_stage_spans: self.fallible_pipeline_stage_spans,
                propagating_stage_callback_spans: self.propagating_stage_callback_spans,
                exhaustive_match_spans: self.exhaustive_match_spans,
                key_validation_boundaries: self.key_validation_boundaries,
            },
            resource_scopes: self.resource_scopes,
            resource_transfers: self.resource_transfers,
            same_scope_resource_assignments: self.same_scope_resource_assignments,
            text_patterns: self.text_patterns,
            inferred_variant_patterns: self.inferred_variant_patterns,
            embedded_bodies_checked: self.options.embedded_bodies,
        }
    }

    pub fn check_arena_interactive(
        program: &crate::syntax::arena::ArenaProgram,
        source: &str,
    ) -> CheckOutput {
        Self::check_arena_interactive_with_commands(program, source, |_| false)
    }

    pub fn check_arena_interactive_with_commands(
        program: &crate::syntax::arena::ArenaProgram,
        source: &str,
        interactive_commands: fn(&str) -> bool,
    ) -> CheckOutput {
        Self::check_arena_with_options(
            program,
            source,
            CheckOptions::for_interactive_commands(interactive_commands),
        )
    }

    pub(crate) fn new(options: CheckOptions) -> Self {
        let mut checker = Self {
            checked_declarations: CheckedDeclarations::default(),
            resolved_type_expressions: ResolvedTypeExpressions::default(),
            boundary: BoundaryContext::default(),
            static_callable_aliases: BTreeMap::new(),
            typed_callable_calls: BTreeMap::new(),
            selected_function_calls: BTreeMap::new(),
            selected_function_value_references: BTreeSet::new(),
            pending_call_instantiations: BTreeMap::new(),
            provisional_function_calls: BTreeMap::new(),
            call_instantiations: BTreeMap::new(),
            prepared_function_call_contracts: BTreeMap::new(),
            reused_call_instances: FxHashMap::default(),
            scopes: vec![CheckerScope::default()],
            declaration_inference: DeclarationInference::default(),
            recursive_function_components: Vec::new(),
            procs: FxHashMap::default(),
            byte_script_arguments: false,
            pures: FxHashMap::default(),
            streams: FxHashMap::default(),
            qualified_procs: Arc::default(),
            qualified_pures: Arc::default(),
            qualified_streams: Arc::default(),
            type_defs: FxHashMap::default(),
            local_inference: local_inference::LocalInference::default(),
            type_constraints: super::constraints::TypeConstraints::default(),
            scheme_callables: Arc::new(std::sync::Mutex::new(super::scheme_callable::SchemeCallableTable::default())),
            scheme_callable_calls: BTreeMap::new(),
            argument_projection_types: FxHashMap::default(),
            argument_projection_sources: FxHashMap::default(),
            argument_projection_contexts: FxHashMap::default(),
            call_splice_item_contexts: None,
            record_constructors: RecordConstructors::default(),
            record_constructor_instances: BTreeMap::new(),
            checked_schema_origins: FxHashMap::default(),
            export_schema_alternatives: FxHashMap::default(),
            requirement_targets: BTreeMap::new(),
            requirement_expected_targets: BTreeMap::new(),
            constructor_group_depth: 0,
            pending_record_constructors: Vec::new(),
            pending_static_module_contracts: Vec::new(),
            module_contracts_declared: false,
            module_contract_names: FxHashMap::default(),
            static_module_names: FxHashMap::default(),
            resolved_bindings: Arc::default(),
            prepared_bindings: None,
            assignment_facts: assignment_facts::AssignmentFacts::default(),
            resolved_command_sites: BTreeMap::new(),
            prepared_constants: super::constants::PreparedConstants::default(),
            wire_enums: crate::sema::wire_enums::PreparedWireEnums::default(),
            condition_proofs: FxHashMap::default(),
            block_exit_bindings: FxHashMap::default(),
            proven_nonnull_fallback_receivers: BTreeSet::default(),
            dynamic_require_receivers: FxHashMap::default(),
            current_namespace: None,
            bundle_root_statements: None,
            bundle_module_keys: None,
            type_namespaces: FxHashMap::default(),
            tag_variants: FxHashMap::default(),
            error_families: FxHashMap::default(),
            error_family_identities: FxHashMap::default(),
            error_facets: FxHashSet::default(),
            resolving_types: Vec::new(),
            user_modules: Arc::default(),
            diagnostics: Vec::new(),
            annotation_facts: Vec::new(),
            reveal_types: Vec::new(),
            expr_types: fact_slots::ExpressionTypes::default(),
            guarded_nodes: BTreeMap::new(),
            binary_operators: BTreeMap::new(),
            compound_assignment_operations: BTreeMap::new(),
            stream_stage_types: BTreeMap::new(),
            projections: BTreeMap::new(),
            statement_positions: BTreeMap::new(),
            pattern_test_types: FxHashMap::default(),
            assertion_effect_spans: BTreeSet::new(),
            statement_expression_spans: BTreeSet::new(),
            discardable_values: BTreeSet::new(),
            propagating_statements: BTreeSet::new(),
            discardable_bindings: BTreeSet::new(),
            propagating_conditions: BTreeSet::new(),
            plain_result_subjects: BTreeSet::new(),
            plain_propagations: BTreeSet::new(),
            redundant_condition_propagations: BTreeSet::new(),
            unvalidated_command_vectors: BTreeMap::new(),
            membership_migration_spans: BTreeSet::new(),
            standard_call_spans: BTreeMap::new(),
            statically_resolved_call_spans: BTreeSet::new(),
            api_calls: BTreeMap::new(),
            argument_bindings: BTreeMap::new(),
            definitely_exiting_block_spans: BTreeSet::new(),
            handler_input_types: BTreeMap::new(),
            inferred_variants: BTreeMap::new(),
            path_literals: BTreeSet::new(),
            redundant_variant_qualifiers: BTreeMap::new(),
            record_constructor_fields: BTreeMap::new(),
            message_payload_constructors: BTreeMap::new(),
            record_require_migrations: BTreeMap::new(),
            error_constructors: BTreeMap::new(),
            optional_binding_spans: BTreeSet::new(),
            collect_yields: BTreeMap::new(),
            from_end_indexes: BTreeMap::new(),
            conversions: BTreeMap::new(),
            builtin_calls: BTreeMap::new(),
            result_constructors: BTreeMap::new(),
            cardinality_preserving_collection_calls: BTreeSet::new(),
            propagating_error_spans: fact_slots::ExpressionSpans::default(),
            settled_captures: FxHashSet::default(),
            latent_stream_error_spans: BTreeSet::new(),
            fallible_pipeline_stage_spans: BTreeSet::new(),
            propagating_stage_callback_spans: BTreeSet::new(),
            exhaustive_match_spans: BTreeSet::new(),
            key_validation_boundaries: BTreeMap::new(),
            resource_scopes: BTreeMap::new(),
            resource_transfers: ResourceTransferFacts::default(),
            same_scope_resource_assignments: rustc_hash::FxHashSet::default(),
            nested_result_tails: rustc_hash::FxHashMap::default(),
            result_initializers: rustc_hash::FxHashMap::default(),
            last_match_arm_pattern: None,
            text_patterns: BTreeMap::new(),
            inferred_variant_patterns: BTreeMap::new(),
            options,
            function_return_types: BTreeMap::new(),
            parameter_types: BTreeMap::new(),
            callable_extents: BTreeMap::new(),
            condition_operand_types: BTreeMap::new(),
            pipeline_hole_types: BTreeMap::new(),
            untyped_items: None,
            return_inference_index: None,
            inferred_returns: None,
            inferred_propagations: Vec::new(),
            inferred_pulls: Vec::new(),
            producer_propagations: BTreeMap::new(),
            return_conflicts: None,
            inference_reachable: true,
            collecting_effects: false,
            record_effects: false,
            defer_effect_diagnostics: false,
            deferred_effect_checks: Vec::new(),
            authoritative_effect_graph: false,
            module_diagnostic_position: 0,
            function_body_check_entries: 0,
            effect_graph: EffectGraph::default(),
            effect_summaries: BTreeMap::new(),
            provisional_stream_origins_read: std::cell::Cell::new(false),
            provisional_stream_declarations_read: std::cell::Cell::new(false),
            stream_loop_header_widened: std::cell::Cell::new(false),
            stream_origin_inputs: stream_origins::StreamOriginInputs::default(),
            stream_origin_outputs: stream_origins::StreamOriginSummaries::new(),
            stream_expr_origins: FxHashMap::default(),
            stream_stmt_origins: FxHashMap::default(),
            stream_argument_binding_cache: std::cell::RefCell::new(BTreeMap::new()),
            proc_return_sites: BTreeMap::new(),
            stream_stmt_results: FxHashSet::default(),
            stream_origin_owner: None,
            stream_target_definitions: BTreeMap::new(),
            provisional_effects_read: std::cell::Cell::new(false),
            module_depth: 0,
            root_signal_hooks: FxHashMap::default(),
            current_exported: false,
            exit_status_statement: None,
            guarded_statements: FxHashSet::default(),
            branch_constructs: FxHashSet::default(),
            statement_root: None,
        };
        checker.register_builtin_tables();
        checker.checked_declarations.builtin_error_families = checker.error_families.clone();
        checker.define_standard_values();
        checker
    }

    fn register_builtin_tables(&mut self) {
        let tables = BuiltinCheckTables::get();
        self.error_facets.extend(tables.error_facets.iter().copied());
        self.error_families.extend(tables.error_families.iter().map(|(name, family)| (*name, family.clone())));
        self.tag_variants.extend(tables.enum_variants.iter().map(|(qualified, _, info)| (*qualified, info.clone())));
        self.checked_declarations.builtin_enum_variants.extend(tables.enum_variants.iter().map(|(_, name, info)| (*name, info.clone())));
    }

    /// Removed vocabulary is recoverable for tooling, but always rejects execution.
    /// A fix is attached only after name resolution proves the canonical target.
    pub(super) fn removed_compatibility_name(
        &mut self,
        span: Span,
        old: &str,
        canonical: &str,
        fix: bool,
    ) {
        let message = format!("`{old}` was removed; use `{canonical}`");
        let mut diagnostic = Diagnostic::error(&message)
            .with_code(DiagnosticCode::CheckCompatibilityVocabulary)
            .with_label(Label::primary(span, &message));
        if fix {
            diagnostic = diagnostic.with_fix_hint(FixHint::replacement(
                span,
                "use the canonical spelling",
                canonical,
            ));
        } else if old == "ARGV" {
            diagnostic = diagnostic.with_note("A local `args` binding shadows script arguments; rename it or capture script arguments before entering that scope.");
        } else if old == "ls" {
            diagnostic = diagnostic.with_note("Use the standard module call `fs.children(...)`; standard API members are not first-class callable values.");
        }
        self.diagnostics.push(diagnostic);
    }

    pub(crate) fn define_standard_values(&mut self) {
        let item = if self.byte_script_arguments { Type::Bytes } else { Type::Str };
        self.define_builtin_value("args", Binding::new(Type::List(Box::new(item)), false));
    }

    fn check_program_arena_with_type_program_and_sources(
        &mut self,
        bundle: &CheckBundleView<'_>,
        source: &str,
        type_program: Arc<crate::syntax::arena::ArenaProgram>,
        records: &ModuleRecords,
    ) {
        self.resolved_command_sites.clear();
        let program = bundle.program;
        let slots = bundle.fact_slots();
        self.expr_types.attach(Arc::clone(&slots));
        self.propagating_error_spans.attach(slots);
        self.bundle_root_statements = Some(bundle.root_statements);
        self.bundle_module_keys = Some(
            bundle
                .modules
                .iter()
                .map(|module| module.key.clone())
                .collect::<Vec<_>>()
                .into(),
        );
        debug_assert_eq!(
            records.root().args_domain(),
            if self.byte_script_arguments {
                ArgsDomain::Bytes
            } else {
                ArgsDomain::Str
            }
        );
        records.install(self, program);
        let statements = records.root().statements();
        self.diagnostics
            .extend(crate::syntax::grouping::grouping_errors(
                program,
                bundle.root_statements,
                source,
            ));
        self.module_diagnostic_position = self.diagnostics.len();
        self.collect_type_imports_arena(program, statements.iter().copied());
        self.collect_definitions_arena(program, type_program, source, statements.iter().copied());
        self.infer_default_parameter_types(program, source, statements);
        self.infer_script_lists(bundle, source, statements);
        self.infer_local_pure_returns(bundle, source, statements);
        self.infer_default_parameter_types(program, source, statements);
        // A signature CLI `main`, or a `proc main` that the last statement does
        // not call, runs after the top level and supplies the exit status, so
        // no statement does.
        let has_cli_main = statements
            .iter()
            .any(|&stmt| matches!(program.arena.stmt_kind(stmt), ArenaStmtKind::CliMain(_)));
        let main_runs_after = has_cli_main
            || statements
                .iter()
                .any(|&stmt| defines_proc_main(program, stmt))
                && !statements
                    .last()
                    .is_some_and(|&stmt| calls_main(program, stmt));
        let proc_main_auto_dispatch = !has_cli_main
            && statements.iter().any(|&stmt| defines_proc_main(program, stmt))
            && (!statements.last().is_some_and(|&stmt| calls_main(program, stmt))
                || calls_main_with_implicit_spread_args(program, statements, &self.resolved_bindings));
        if self.options.interactive_commands.is_none()
            && proc_main_auto_dispatch
            && let Some(declaration) = self.procs.get(&Name::intern("main")).copied()
            && let Some(signature) = self.local_function_signature(declaration)
            && let Some(callable) = decl::callable_type_from_function_signature(&signature)
        {
            let span = signature
                .definition()
                .expect("root proc main signature has a source definition");
            let has_unbindable_required_param = callable.params.iter().any(|parameter| {
                !parameter.rest
                    && !parameter.defaulted
                    && !matches!(&parameter.ty, Type::Str | Type::Path)
            });
            if has_unbindable_required_param {
                self.error(
                    span,
                    "proc main must use the spread form `(...argv: List[Str])` to receive script arguments; a fixed parameter of this type cannot bind script arguments in the compact runtime",
                    DiagnosticCode::CompactMainMissingSpread,
                );
            }
        }
        if self.options.interactive_commands.is_none()
            && main_runs_after
            && let Some(declaration) = self.procs.get(&Name::intern("main")).copied()
            && let Some(signature) = self.local_function_signature(declaration)
            && let Some(callable) = decl::callable_type_from_function_signature(&signature)
        {
            let has_bytes = callable.params.iter().any(|parameter| {
                parameter.ty == Type::Bytes || matches!(&parameter.ty,
                    Type::List(item) if item.as_ref() == &Type::Bytes)
            });
            let single_byte_rest = matches!(callable.params.as_slice(), [parameter]
                if parameter.rest && !parameter.defaulted
                && matches!(&parameter.ty, Type::List(item) if item.as_ref() == &Type::Bytes));
            if has_bytes && !single_byte_rest
                && let Some(span) = signature.definition()
            {
                self.error(span,
                    "byte script arguments require a single spread parameter `(...argv: List[Bytes])`",
                    DiagnosticCode::CompactMainArgs);
            }
        }
        self.exit_status_statement = statements
            .last()
            .filter(|_| !main_runs_after)
            .map(|&stmt| program.arena.stmt_span(stmt));
        for &stmt in statements {
            self.check_stmt_arena(program, source, stmt);
        }
        self.check_public_result_types(program, statements);
        self.exit_status_statement = None;
        self.resolve_checked_types();
        self.report_untyped_lists(program, statements);
        let instances: Vec<_> = self.record_constructor_instances.iter().map(|(&span, fact)| (span, fact.clone())).collect();
        for (span, fact) in instances { self.publish_constructor_type_expressions(program, span, &fact); }
        let (entries, diagnostics) = crate::sema::cli_entry::validate_cli_entry(
            bundle,
            |parameter| {
                self.checked_parameter_type(program, parameter)
                    .unwrap_or_else(|| {
                            parameter.annotation.map_or(Type::Unknown, |annotation| {
                                self.record_constructors
                                    .resolve_type(&program.arena, annotation, None)
                            })
                    })
            },
            |ty| self.record_constructors.cli_parser_type(&program.arena, ty),
            |expr| {
                self.prepared_constants
                    .analyze_expression(&program.arena, expr)
            },
        );
        self.checked_declarations.cli_entries = entries;
        self.diagnostics.extend(diagnostics);
    }

    pub(crate) fn check_public_module_docs(
        program: &ArenaProgram,
        _source: &str,
    ) -> Vec<Diagnostic> {
        Self::check_public_module_docs_for(program, program.statements)
    }

    pub fn check_public_module_docs_for(
        program: &ArenaProgram,
        statement_range: ArenaRange,
    ) -> Vec<Diagnostic> {
        let mut checker = Self::new(CheckOptions::default());
        let statements = program.arena.stmt_ids(statement_range).collect::<Vec<_>>();
        checker.check_public_docs(program, statement_range, &statements);
        checker.diagnostics
    }

    fn check_public_docs(
        &mut self,
        program: &ArenaProgram,
        statement_range: crate::syntax::arena::ArenaRange,
        statements: &[crate::syntax::arena::StmtId],
    ) {
        // Arena docs are accumulated across the root and imported modules;
        // report source-trivia diagnostics only for the module being checked.
        let source_id = statements
            .first()
            .map(|statement| program.arena.stmt_span(*statement).source_id);
        let docs = &program.docs;
        let mut exports = statements
            .iter()
            .copied()
            .filter(|statement| {
                matches!(
                    program.arena.stmt_kind(*statement),
                    ArenaStmtKind::Export(_)
                )
            })
            .collect::<Vec<_>>();
        let Some(first_export) = exports.first().copied() else {
            return;
        };

        if program.module_doc_for(statement_range).is_none() {
            self.error(
                program.arena.stmt_span(first_export),
                "exported modules require a preceding ##! module doc comment",
                DiagnosticCode::CheckMissingModuleDoc,
            );
        }
        for doc in docs
            .duplicate_modules
            .iter()
            .filter(|doc| Some(doc.source_id) == source_id)
        {
            self.error(
                *doc,
                "modules may declare only one ##! module doc comment",
                DiagnosticCode::CheckDuplicateModuleDoc,
            );
        }
        for doc in docs
            .orphaned
            .iter()
            .filter(|doc| Some(doc.source_id) == source_id)
        {
            self.error(
                *doc,
                "doc comments must immediately precede an export or appear as the module ##! doc",
                DiagnosticCode::CheckOrphanDocComment,
            );
        }
        Self::retain_undocumented_exports(&mut exports, &docs.exports);
        for export in exports {
            self.error(
                program.arena.stmt_span(export),
                "exported declarations require preceding ## doc comments",
                DiagnosticCode::CheckMissingPublicDoc,
            );
        }
    }

    // Export docs are accumulated across the bundle. Check each owner's
    // pending IDs in one scan, retaining the original export order (and
    // repeated IDs) for diagnostics. A singleton keeps the old direct scan.
    fn retain_undocumented_exports(
        exports: &mut Vec<crate::syntax::arena::StmtId>,
        docs: &[(crate::syntax::arena::StmtId, Span)],
    ) {
        if exports.len() <= 1 {
            exports.retain(|export| !docs.iter().any(|(statement, _)| statement == export));
            return;
        }
        let mut pending: FxHashSet<_> = exports.iter().copied().collect();
        for (statement, _) in docs {
            pending.remove(statement);
            if pending.is_empty() { break; }
        }
        exports.retain(|export| pending.contains(export));
    }

    fn callable_effects(&self) -> FxHashMap<String, CheckedEffects> {
        let mut effects = FxHashMap::default();
        for (name, declaration) in &self.procs {
            effects.insert(
                name.to_string(),
                self.declaration_effects(Some(declaration.effect_declaration())).into_checked().expect("published declaration effect contract"),
            );
        }
        for (name, declaration) in &self.streams {
            effects.insert(
                name.to_string(),
                self.declaration_effects(Some(declaration.effect_declaration())).into_checked().expect("published declaration effect contract"),
            );
        }
        for (name, sig) in self.qualified_procs.iter() {
            effects.insert(name.to_string(), sig.scheme().effects().clone());
        }
        for (name, sig) in self.qualified_streams.iter() {
            effects.insert(name.to_string(), sig.scheme().effects().clone());
        }
        effects
    }

    pub(crate) fn effects_covers(caller: &[Effect], required: &Effect) -> bool {
        caller.iter().any(|permission| super::effects::effect_covers(permission, required))
    }

    pub(crate) fn check_callee_effects(
        &mut self,
        caller_effs: &[Effect],
        callee_effects: &Option<Vec<Effect>>,
        callee_name: &str,
        span: Span,
    ) {
        match callee_effects {
            None => {
                self.error(
                    span,
                    &format!(
                        "callable `{callee_name}` has an unknown or unrestricted effect contract; use a named callable with checked effects or establish an explicit checked contract at its declaration",
                    ),
                    DiagnosticCode::CheckEffectViolation,
                );
            }
            Some(callee_effs) => {
                for eff in callee_effs {
                    if *eff == Effect::Error && self.boundary.retry_attempt_depth > 0 {
                        continue;
                    }
                    if !Self::effects_covers(caller_effs, eff) {
                        let before = self.diagnostics.len();
                        self.error(
                            span,
                            &format!(
                                "effect `{}` required by `{callee_name}` is not in caller's declared effects",
                                eff.as_str()
                            ),
                            DiagnosticCode::CheckEffectViolation,
                        );
                        if self.diagnostics.len() > before && let Some(chain) = self.known_effect_chain(span, callee_name, eff) {
                            self.diagnostics.last_mut().expect("effect violation").notes.push(format!("call chain: {chain}"));
                        }
                    }
                }
            }
        }
    }

    fn lookup(&self, name: Name) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|scope| scope.get(&name))
    }

    fn lookup_binding_id(&self, name: Name, id: Option<BindingId>) -> ValueBindingLookup<'_> {
        match id {
            Some(id) => self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| {
                    scope
                        .get(&name)
                        .filter(|binding| binding.id == Some(id))
                })
                .map_or(ValueBindingLookup::Missing, ValueBindingLookup::Found),
            None => self
                .lookup(name)
                .filter(|binding| binding.recovery)
                .map_or(ValueBindingLookup::NoSite, ValueBindingLookup::Found),
        }
    }

    fn lookup_value_binding_at(&self, name: Name, span: Span) -> ValueBindingLookup<'_> {
        self.lookup_binding_id(
            name,
            self.resolved_command_sites
                .get(&(span, name))
                .copied()
                .or_else(|| self.resolved_bindings.at(span, name)),
        )
    }

    fn lookup_value_binding_for_expr(
        &self,
        arena: &ArenaProgram,
        expression: crate::syntax::arena::ExprId,
    ) -> ValueBindingLookup<'_> {
        let name = match arena.arena.expr_kind(expression) {
            crate::syntax::arena::ArenaExprKind::Ident(name) => name,
            crate::syntax::arena::ArenaExprKind::Item
                if matches!(
                    self.boundary.item_frames.last(),
                    Some(ItemFrame::Implicit { .. })
                ) =>
            {
                item_binding()
            }
            _ => return ValueBindingLookup::NoSite,
        };
        self.lookup_binding_id(
            name,
            self.resolved_bindings.expressions.get(&expression).copied(),
        )
    }

    fn lookup_value_binding_for_tail(
        &self,
        name: Name,
        statement: StmtId,
    ) -> ValueBindingLookup<'_> {
        self.lookup_binding_id(name, self.resolved_bindings.tails.get(&statement).copied())
    }

    fn publish_command_binding_sites(&mut self) {
        let sites = std::mem::take(&mut self.resolved_command_sites);
        if !sites.is_empty() {
            if let Some(prepared) = &mut self.prepared_bindings {
                prepared.command_sites.extend(sites.iter().map(|(&key, &id)| (key, id)));
            }
            Arc::make_mut(&mut self.resolved_bindings).value_sites.extend(sites);
        }
    }

    fn lookup_value_binding(&self, name: Name, span: Span) -> Option<&Binding> {
        self.lookup_value_binding_at(name, span).binding()
    }

    fn define(&mut self, name: Name, mut binding: Binding, span: Span) {
        binding.id = self.resolved_bindings.declaration_sites.get(&(span, name)).copied();
        binding.parallel_callback_depth = self.boundary.parallel_callback_depth;
        self.check_standard_module_binding(&name.as_str(), binding.id, span);
        self.current_scope_mut().insert(name, binding);
    }

    fn define_builtin_value(&mut self, name: &str, mut binding: Binding) {
        if name == "args" { binding.id = Some(BindingId::args()); }
        self.current_scope_mut().insert(Name::intern(name), binding);
    }

    pub(crate) fn check_standard_module_shadow(&mut self, name: &str, span: Span) {
        if name == "args" {
            if self.scopes.len() == 1 {
                self.error(
                    span,
                    "name `args` shadows the built-in script-arguments binding",
                    DiagnosticCode::CheckStandardModuleShadow,
                );
            }
            return;
        }
        if name != "error" && api_spec().is_standard_module(name) {
            let message = format!("name `{name}` shadows the standard module `{name}`");
            self.error(span, &message, DiagnosticCode::CheckStandardModuleShadow);
        }
    }

    /// A binding or parameter may take a standard module's name. Each read of
    /// the module through it is rejected at the read and at the binding.
    fn check_standard_module_binding(&mut self, name: &str, id: Option<BindingId>, span: Span) {
        if name == "args" {
            self.check_standard_module_shadow(name, span);
            return;
        }
        let Some(id) = id else { return };
        let mut reads = self.resolved_bindings.standard_module_reads.values()
            .filter(|(binding, ..)| *binding == id)
            .map(|&(_, read, member)| (read, member))
            .collect::<Vec<_>>();
        reads.sort_by_key(|(read, _)| (read.source_id, read.start(), read.end()));
        for (read, member) in reads {
            if self.diagnostics.iter().any(|reported| {
                reported.code == Some(DiagnosticCode::CheckStandardModuleShadow)
                    && reported.labels.first().is_some_and(|label| label.span == read)
            }) {
                continue;
            }
            self.diagnostics.push(
                Diagnostic::error(format!("name `{name}` shadows the standard module `{name}` that `{name}.{member}` reads"))
                    .with_code(DiagnosticCode::CheckStandardModuleShadow)
                    .with_label(Label::primary(read, format!("reads the module `{name}` through the binding")))
                    .with_label(Label::secondary(span, format!("`{name}` is bound here")))
                    .with_note("rename the binding to keep the module in reach"),
            );
        }
    }

    pub(crate) fn reveal_type(&mut self, ty: &Type, span: Span) {
        let message = {
            let callables = self.scheme_callables.lock().expect("checked scheme callable table is poisoned");
            format!("revealed type: {}", callable_contract::render_revealed_type(ty, &callables))
        };
        self.reveal_types.push(
            Diagnostic::new(Severity::Note, message)
                .with_code(DiagnosticCode::CheckRevealType)
                .with_label(Label::primary(span, "expression has this type")),
        );
    }

    fn current_scope(&self) -> &FxHashMap<Name, Binding> {
        self.scopes.last().expect("checker always has a scope")
    }

    fn current_scope_mut(&mut self) -> &mut FxHashMap<Name, Binding> {
        self.scopes.last_mut().expect("checker always has a scope")
    }

    fn record_guarded_node(&mut self, span: Span) {
        if let Some(guard) = self.scopes.last().and_then(|scope| scope.guard) { self.guarded_nodes.insert(span, guard); }
        else { self.guarded_nodes.remove(&span); }
    }

    fn constraint_scope_at(&self, owner: EffectDeclarationId, span: Span) -> crate::sema::constraints::CallableApplicationScope {
        self.guarded_nodes.get(&span).copied().map(crate::sema::constraints::CallableApplicationScope::Guard)
            .unwrap_or(crate::sema::constraints::CallableApplicationScope::Declaration(owner))
    }

    fn constraint_scope(&self) -> super::constraints::CallableApplicationScope {
        self.scopes.last().and_then(|scope| scope.guard).map_or_else(
            || self.stream_origin_owner.map_or(super::constraints::CallableApplicationScope::Invocation, super::constraints::CallableApplicationScope::Declaration),
            super::constraints::CallableApplicationScope::Guard,
        )
    }

    pub(crate) fn push_scope(&mut self) {
        let guard = self.scopes.last().and_then(|scope| scope.guard);
        self.scopes.push(CheckerScope { guard, ..CheckerScope::default() });
    }

    fn apply_deferred_writes(&mut self) {
        let Some(scope) = self.scopes.last_mut() else { return };
        for write in std::mem::take(&mut scope.deferred_writes) {
            for scope in &mut self.scopes {
                if scope.get(&write.name).is_some_and(|b| b.proof.same_binding(&write.proof)) {
                    let binding = scope.get_mut(&write.name).expect("matched binding");
                    for path in &write.paths {
                        binding.forget_narrowing(path);
                    }
                }
            }
        }
    }

    pub(crate) fn pop_scope(&mut self) {
        self.apply_deferred_writes();
        self.scopes.pop();
    }

    /// Whether this check already rejects the program, so a type left invalid
    /// by an earlier error needs no second one. `xsht lint` reports a removed
    /// `record.require` as a warning it can fix, so that error alone does not
    /// speak for the uses of its result.
    pub(super) fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == Severity::Error
                && diagnostic.code != Some(DiagnosticCode::CheckRemovedRecordRequire)
        })
    }

    pub(crate) fn error(&mut self, span: Span, message: &str, code: DiagnosticCode) {
        if self.diagnostics.iter().any(|reported| {
            reported.code == Some(code)
                && reported.message == message
                && reported.labels.first().is_some_and(|label| label.span == span)
        }) {
            return;
        }
        self.diagnostics.push(
            Diagnostic::error(message)
                .with_code(code)
                .with_label(Label::primary(span, message)),
        );
    }

    /// `error` with a note that says what to write instead.
    pub(crate) fn error_with_note(
        &mut self,
        span: Span,
        message: &str,
        code: DiagnosticCode,
        note: impl Into<String>,
    ) {
        let reported = self.diagnostics.len();
        self.error(span, message, code);
        if let Some(diagnostic) = self.diagnostics.get_mut(reported) {
            diagnostic.notes.push(note.into());
        }
    }

    /// Reports the value of a managed `with` binding whose type is not a
    /// built-in resource. Every type but a resource is rejected, an unresolved
    /// one included: the scope must know how to release what it binds.
    pub(crate) fn reject_unmanaged_resource(&mut self, ty: &Type, span: Span) {
        let known = crate::modules::ManagedResource::ALL
            .into_iter()
            .filter(|kind| kind.release_op().is_some())
            .map(|kind| format!("`{}`", kind.type_name()))
            .collect::<Vec<_>>()
            .join(" and ");
        let message = format!(
            "`with` without `else` binds a resource it releases when the block ends, and `{ty}` is not one; the resource types are {known}"
        );
        let mut diagnostic = Diagnostic::error(message.clone())
            .with_code(DiagnosticCode::CheckWithResource)
            .with_label(Label::primary(span, message));
        if let Type::Result(ok, _) = ty
            && crate::modules::managed_resource_for(ok).is_some()
        {
            diagnostic = diagnostic.with_note("propagate the `Result` with `?` to bind its value");
        } else {
            diagnostic = diagnostic.with_note(
                "to group fallible bindings under one handler, write `with ... { ... } else { ... }`",
            );
        }
        self.diagnostics.push(diagnostic);
    }

    pub(crate) fn warning(&mut self, span: Span, message: &str, code: DiagnosticCode) {
        self.diagnostics.push(
            Diagnostic::warning(message)
                .with_code(code)
                .with_label(Label::primary(span, message)),
        );
    }
}

fn entry_main_definition(program: &ArenaProgram, stmt: crate::syntax::arena::StmtId) -> Option<crate::syntax::arena::FunctionDefId> {
    match program.arena.stmt_kind(stmt) {
        ArenaStmtKind::Export(inner) => entry_main_definition(program, inner),
        ArenaStmtKind::ProcDef(id) => {
            let def = program.arena.function_def(id);
            (!def.test_declaration && def.name == "main").then_some(id)
        }
        _ => None,
    }
}

fn defines_proc_main(program: &ArenaProgram, stmt: crate::syntax::arena::StmtId) -> bool {
    entry_main_definition(program, stmt).is_some()
}

pub(super) fn is_entry_main(
    program: &ArenaProgram,
    root_statements: ArenaRange,
    target: CheckedFunctionTarget,
) -> bool {
    target.namespace.is_none()
        && program
            .arena
            .stmt_ids(root_statements)
            .any(|stmt| entry_main_definition(program, stmt) == Some(target.definition))
}

fn calls_main(program: &ArenaProgram, stmt: crate::syntax::arena::StmtId) -> bool {
    use crate::syntax::arena::ArenaExprKind;
    let ArenaStmtKind::Expr(mut expr) = program.arena.stmt_kind(stmt) else {
        return false;
    };
    while let ArenaExprKind::Try(inner) = program.arena.expr_kind(expr) {
        expr = inner;
    }
    matches!(program.arena.expr_kind(expr), ArenaExprKind::Call { callee, .. }
        if matches!(program.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == "main"))
}

fn calls_main_with_implicit_spread_args(
    program: &ArenaProgram,
    statements: &[StmtId],
    resolved_bindings: &ResolvedBindings,
) -> bool {
    let Some((_, stmt)) = statements.iter().copied().enumerate().next_back() else {
        return false;
    };
    let ArenaStmtKind::Expr(mut expr) = program.arena.stmt_kind(stmt) else {
        return false;
    };
    while let ArenaExprKind::Try(inner) = program.arena.expr_kind(expr) {
        expr = inner;
    }
    let ArenaExprKind::Call { callee, args } = program.arena.expr_kind(expr) else {
        return false;
    };
    if !matches!(program.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == Name::intern("main")) {
        return false;
    }
    let [argument] = program.arena.call_args(args) else {
        return false;
    };
    let ArenaCallArgKind::Splice { value, .. } = &argument.kind else {
        return false;
    };
    if !matches!(program.arena.expr_kind(*value), ArenaExprKind::Ident(name) if name == Name::intern("args")) {
        return false;
    }
    let args_binding = resolved_bindings
        .at(program.arena.expr_span(*value), Name::intern("args"))
        .expect("implicit main argument splice has a resolved args binding");
    args_binding == BindingId::args()
}

/// Only a single byte rest parameter opts an entry into raw OS arguments.
/// Parameter facts come from checking, so aliases use their resolved types.
pub(crate) fn byte_argument_main(
    program: &ArenaProgram,
    parameter_types: &BTreeMap<Span, Type>,
) -> bool {
    byte_argument_main_with_statements(program, program.statement_ids(), parameter_types)
}

pub(crate) fn byte_argument_main_for_root(
    program: &ArenaProgram,
    root_statements: ArenaRange,
    parameter_types: &BTreeMap<Span, Type>,
) -> bool {
    byte_argument_main_with_statements(
        program,
        program.arena.stmt_ids(root_statements),
        parameter_types,
    )
}

fn byte_argument_main_with_statements(
    program: &ArenaProgram,
    mut statements: impl Iterator<Item = StmtId>,
    parameter_types: &BTreeMap<Span, Type>,
) -> bool {
    fn entry(program: &ArenaProgram, id: crate::syntax::arena::StmtId) -> Option<crate::syntax::arena::FunctionDefId> {
        match program.arena.stmt_kind(id) {
            ArenaStmtKind::Export(inner) => entry(program, inner),
            ArenaStmtKind::ProcDef(id) => {
                let definition = program.arena.function_def(id);
                (!definition.test_declaration && definition.name == "main").then_some(id)
            }
            _ => None,
        }
    }
    let Some(definition) = statements.find_map(|id| entry(program, id)) else {
        return false;
    };
    let parameters = program.arena.params(program.arena.function_def(definition).params);
    let [parameter] = parameters else { return false; };
    parameter.rest && parameter.default.is_none()
        && matches!(parameter_types.get(&program.arena.span(parameter.span)),
            Some(Type::List(item)) if item.as_ref() == &Type::Bytes)
}

#[cfg(test)]
mod public_doc_membership_tests {
    use super::{CheckOptions, Checker, Diagnostic, DiagnosticCode};
    use crate::source::{SourceId, Span};
    use crate::syntax::arena::{ArenaProgram, ArenaProgramBuilder, ArenaRange, ArenaStmtKind, StmtId};
    use crate::syntax::parser::Parser;

    fn id_sequences(alphabet: usize, depth: usize) -> Vec<Vec<StmtId>> {
        let mut rows = vec![Vec::new()];
        for len in 1..=depth {
            for mut value in 0..alphabet.pow(len as u32) {
                let mut row = Vec::with_capacity(len);
                for _ in 0..len {
                    row.push(StmtId::from_index(value % alphabet));
                    value /= alphabet;
                }
                rows.push(row);
            }
        }
        rows
    }

    #[test]
    fn public_doc_membership_matches_ordered_literal_scan() {
        // Every sequence including repeats, permutations, no exports, a
        // singleton, unrelated docs, duplicate doc rows and missing docs.
        for exports in id_sequences(3, 4) {
            for doc_ids in id_sequences(4, 3) {
                let docs: Vec<_> = doc_ids.into_iter().enumerate().map(|(index, id)|
                    (id, Span::new(SourceId::new(0), index, index + 1))).collect();
                let expected: Vec<_> = exports.iter().copied()
                    .filter(|export| !docs.iter().any(|(statement, _)| statement == export))
                    .collect();
                let mut actual = exports.clone();
                Checker::retain_undocumented_exports(&mut actual, &docs);
                assert_eq!(actual, expected, "exports {exports:?}, docs {docs:?}");
            }
        }
        // A larger reverse-order bundle has no sorted-membership assumption.
        let mut exports = (0..128).rev().map(StmtId::from_index).collect::<Vec<_>>();
        let docs = (0..512).step_by(2).map(|index| (StmtId::from_index(index),
            Span::new(SourceId::new(1), index, index + 1))).collect::<Vec<_>>();
        let expected = exports.iter().copied().filter(|export|
            !docs.iter().any(|(statement, _)| statement == export)).collect::<Vec<_>>();
        Checker::retain_undocumented_exports(&mut exports, &docs);
        assert_eq!(exports, expected);
    }

    // Literal former checker, including diagnostic order and source scope.
    fn reference(program: &ArenaProgram, range: ArenaRange) -> Vec<Diagnostic> {
        let mut checker = Checker::new(CheckOptions::default());
        let statements = program.arena.stmt_ids(range).collect::<Vec<_>>();
        let source_id = statements.first().map(|statement| program.arena.stmt_span(*statement).source_id);
        let docs = &program.docs;
        let exports = statements.iter().copied().filter(|statement|
            matches!(program.arena.stmt_kind(*statement), ArenaStmtKind::Export(_))).collect::<Vec<_>>();
        let Some(first_export) = exports.first().copied() else { return checker.diagnostics };
        if program.module_doc_for(range).is_none() {
            checker.error(program.arena.stmt_span(first_export),
                "exported modules require a preceding ##! module doc comment", DiagnosticCode::CheckMissingModuleDoc);
        }
        for doc in docs.duplicate_modules.iter().filter(|doc| Some(doc.source_id) == source_id) {
            checker.error(*doc, "modules may declare only one ##! module doc comment", DiagnosticCode::CheckDuplicateModuleDoc);
        }
        for doc in docs.orphaned.iter().filter(|doc| Some(doc.source_id) == source_id) {
            checker.error(*doc, "doc comments must immediately precede an export or appear as the module ##! doc", DiagnosticCode::CheckOrphanDocComment);
        }
        for export in exports {
            if !docs.exports.iter().any(|(statement, _)| *statement == export) {
                checker.error(program.arena.stmt_span(export), "exported declarations require preceding ## doc comments",
                    DiagnosticCode::CheckMissingPublicDoc);
            }
        }
        checker.diagnostics
    }

    #[test]
    fn bundled_public_doc_diagnostic_order_matches_previous_checker() {
        let mut builder = ArenaProgramBuilder::with_token_capacity(256);
        let first = Parser::parse_source_into_arena_builder(
            SourceId::new(1), "## Unattached doc.\n\nlet private = 0\n## Documented.\nexport let documented = 1\nexport let missing = 2\nexport let another = 3\n", &mut builder);
        let second = Parser::parse_source_into_arena_builder(
            SourceId::new(0), "##! Module.\n\n##! Duplicate module doc.\n\n## Documented.\nexport let documented = 1\nexport let absent = 2\n", &mut builder);
        let empty = Parser::parse_source_into_arena_builder(
            SourceId::new(2), "## Unattached.\n\nlet quiet = 0\n", &mut builder);
        assert!(first.diagnostics.is_empty());
        assert!(second.diagnostics.is_empty());
        assert!(empty.diagnostics.is_empty());
        let program = builder.finish_with_statements(first.statements);
        program.symbol_owner().with_current(|| {
            let first_actual = Checker::check_public_module_docs_for(&program, first.statements);
            let second_actual = Checker::check_public_module_docs_for(&program, second.statements);
            assert_eq!(first_actual, reference(&program, first.statements));
            assert_eq!(second_actual, reference(&program, second.statements));
            assert_eq!(Checker::check_public_module_docs_for(&program, empty.statements), reference(&program, empty.statements));
            let first_codes: Vec<_> = first_actual.iter().map(|diagnostic| diagnostic.code).collect();
            let second_codes: Vec<_> = second_actual.iter().map(|diagnostic| diagnostic.code).collect();
            assert!(first_codes.contains(&Some(DiagnosticCode::CheckMissingModuleDoc)));
            assert!(first_codes.contains(&Some(DiagnosticCode::CheckOrphanDocComment)));
            assert_eq!(first_codes.iter().filter(|&&code| code == Some(DiagnosticCode::CheckMissingPublicDoc)).count(), 2);
            assert!(second_codes.contains(&Some(DiagnosticCode::CheckDuplicateModuleDoc)));
            assert_eq!(second_codes.iter().filter(|&&code| code == Some(DiagnosticCode::CheckMissingPublicDoc)).count(), 1);
        });
    }
}

#[cfg(test)]
mod declaration_inference_tests {
    use super::{DeclarationInference, EffectDeclarationId, FunctionDeclarationId, PendingCallable, PendingFunctionSig, TypeAuthority};
    use crate::source::{SourceId, Span};
    use std::collections::BTreeMap;

    fn pending_signature() -> PendingFunctionSig {
        PendingFunctionSig {
            kind: crate::sema::types::CallableKind::Pure,
            exported: false,
            effect_declaration: None,
            is_alias: false,
            definition: None,
            definition_target: None,
            solver_level: 1,
            return_authority: TypeAuthority::Explicit,
            body_checked: false,
            constructor_instances: BTreeMap::new(),
            callable: PendingCallable::Rejected,
        }
    }

    #[test]
    fn declaration_states_resolve_by_identity_and_iterate_in_identity_order() {
        let owner = crate::symbol::SymbolOwner::new();
        let body = |start| Span::new(SourceId::new(0), start, start + 1);
        let ids = [
            EffectDeclarationId { namespace: Some(owner.intern("zeta_declarations")), body: body(1) },
            EffectDeclarationId { namespace: None, body: body(9) },
            EffectDeclarationId { namespace: Some(owner.intern("alpha_declarations")), body: body(5) },
            EffectDeclarationId { namespace: None, body: body(2) },
            EffectDeclarationId { namespace: Some(owner.intern("alpha_declarations")), body: body(3) },
        ].map(FunctionDeclarationId::new);
        let mut inference = DeclarationInference::default();
        for id in ids { inference.insert_pending(id, pending_signature()); }
        let mut sorted = ids;
        sorted.sort();
        assert_eq!(inference.pending_entries().map(|(id, _)| id).collect::<Vec<_>>(), sorted);
        for (level, signature) in inference.pending_iter_mut().enumerate() {
            signature.solver_level = u32::try_from(level).unwrap() + 10;
        }
        for (level, id) in sorted.into_iter().enumerate() {
            assert_eq!(inference.pending(id).map(PendingFunctionSig::solver_level), Some(u32::try_from(level).unwrap() + 10));
            assert!(inference.checked(id).is_none());
        }
        let absent = FunctionDeclarationId::new(EffectDeclarationId { namespace: None, body: body(7) });
        assert!(inference.pending(absent).is_none() && inference.pending_mut(absent).is_none() && inference.checked(absent).is_none());
    }
}
