#![allow(clippy::single_call_fn)]

use super::{
    BTreeMap, Checker, Diagnostic, ErrorFamilyInfo, FxHashMap, FxHashSet, Name, PublishFacts, Span, TagVariantInfo, Type,
};
use crate::sema::types::CallableParamType;
use crate::symbol::QualifiedName;
use crate::syntax::arena::{
    ArenaExprKind, ArenaPatternKind, ArenaProgram, ArenaStmtKind, BlockId, ExprId, PatternId, StmtId, TypeExprId,
};
use crate::syntax::node::Effect;

#[derive(Clone, Debug, Default)]
pub struct CompactDeclOutput {
    pub(crate) scheme_callables: std::sync::Arc<crate::sema::scheme_callable::SchemeCallableTable>,
    // Namespace and source identity distinguish equal offsets in imported units.
    pub stream_stage_types:
        BTreeMap<(Option<Name>, crate::source::Span), super::CheckedStreamStage>,
    pub static_callable_aliases: BTreeMap<crate::source::Span, super::StaticCallableAlias>,
    pub local_binding_types: BTreeMap<crate::source::Span, Type>,
    pub record_constructors: super::RecordConstructors,
    pub(crate) callable_schema_identities: BTreeMap<crate::syntax::arena::TypeDefId, super::SchemaIdentity>,
    pub bodies: CompactBodyFacts,
    pub prepared_constants: crate::sema::constants::PreparedConstants,
    pub wire_enums: crate::sema::wire_enums::PreparedWireEnums,
    /// The signature CLI entries of the entry script: one bare `cli main`,
    /// or one entry per subcommand path.
    pub(crate) cli_entries: Vec<crate::sema::cli_entry::CliEntryPlan>,
    pub(crate) loaded_with_byte_arguments: bool,
    pub diagnostics: Vec<Diagnostic>,
    pub function_return_types: BTreeMap<crate::source::Span, Type>,
    /// Full checker signatures are keyed by body span, whose source ID keeps
    /// independently parsed module arenas distinct when their local IDs match.
    pub function_signatures: BTreeMap<Span, CompactFunctionSig>,
    pub(crate) function_schemes:
        BTreeMap<QualifiedName, std::sync::Arc<crate::sema::schemes::TypeScheme>>,
    pub(crate) scheme_bodies:
        BTreeMap<Span, crate::sema::schemes::SchemeBodyFacts>,
    pub function_effect_facts: BTreeMap<super::EffectDeclarationId, super::FunctionEffectFact>,
    pub parameter_types: BTreeMap<crate::source::Span, Type>,
    pub types: FxHashMap<Name, CompactTypeDefInfo>,
    pub record_schema_fields: FxHashMap<Name, BTreeMap<Name, TypeExprId>>,
    pub tag_variants_by_name: FxHashMap<Name, TagVariantInfo>,
    pub qualified_tag_variants: FxHashMap<QualifiedName, TagVariantInfo>,
    pub error_families_by_name: FxHashMap<Name, ErrorFamilyInfo>,
    pub qualified_error_families: FxHashMap<QualifiedName, ErrorFamilyInfo>,
    pub procs: FxHashMap<Name, CompactFunctionSig>,
    pub pures: FxHashMap<Name, CompactFunctionSig>,
    pub streams: FxHashMap<Name, CompactFunctionSig>,
    pub qualified_procs: FxHashMap<QualifiedName, CompactFunctionSig>,
    pub qualified_pures: FxHashMap<QualifiedName, CompactFunctionSig>,
    pub qualified_streams: FxHashMap<QualifiedName, CompactFunctionSig>,
    pub type_defs: usize,
    pub tag_variants: usize,
    pub error_families: usize,
    pub error_variants: usize,
    pub error_fields: usize,
    pub function_defs: usize,
    pub params: usize,
    pub schema_fields: usize,
    pub module_contract_entries: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CompactTypeDefInfo {
    Alias(TypeExprId),
    /// An alias of an integer type between the bounds its declaration
    /// writes.
    Bounded(TypeExprId, crate::sema::validated::IntRange),
    Record(BTreeMap<Name, Type>),
    Module(crate::sema::types::SharedModule),
    TagUnion,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompactFunctionSig {
    pub params: Vec<CallableParamType>,
    pub parameter_schemas: Vec<Option<crate::sema::constants::SchemaExpectation>>,
    pub return_ty: Type,
    pub return_schema: Option<crate::sema::constants::SchemaExpectation>,
    pub return_type_expr: TypeExprId,
    pub inferred_effects: bool,
    pub effects: Option<Vec<Effect>>,
}

/// Body facts lowering consumes, keyed by arena identity. They are the full
/// checker's published facts, so lowering never re-checks a body.
#[derive(Clone, Debug, Default)]
pub struct CompactBodyFacts {
    pub resolved_type_expressions: super::ResolvedTypeExpressions<ExprId>,
    pub resolved_bindings: std::sync::Arc<super::ResolvedBindings>,
    pub binding_reads: BindingReadSites,
    /// Static imports read as bare block tails have no expression ID.
    pub(crate) module_tail_types: FxHashMap<super::BindingId, Type>,
    pub expr_types: FxHashMap<ExprId, Type>,
    pub projections: FxHashSet<ExprId>,
    /// Optional receivers whose checked presence proof makes their fallback unreachable.
    pub proven_nonnull_fallback_receivers: FxHashSet<ExprId>,
    /// Condition operands whose `Result[Bool]` propagates its failure; each
    /// lowers as the same expression under a `?`.
    pub propagating_conditions: FxHashSet<ExprId>,
    /// Pattern subjects that are not `Result`s, matched as `Ok(value)`.
    pub plain_result_subjects: FxHashSet<ExprId>,
    /// `?` expressions whose operand is a plain value, which is their value.
    pub plain_propagations: FxHashSet<ExprId>,
    pub requirement_targets: FxHashMap<ExprId, super::RequirementTarget>,
    /// Registered method and module function calls keyed by call expression;
    /// a stage callable's plan is keyed by its callee.
    pub api_calls: FxHashMap<ExprId, super::CheckedApiCall>,
    /// Checker-selected user declarations for calls and function values.
    pub(crate) selected_function_calls:
        FxHashMap<ExprId, super::CheckedFunctionTarget>,
    pub(crate) scheme_callable_calls: FxHashMap<crate::sema::schemes::InstantiationSite<ExprId>, crate::sema::types::SchemeCallableId>,
    pub(crate) call_instantiations:
        FxHashMap<crate::sema::schemes::InstantiationSite<ExprId>, crate::sema::value_materialization::CheckedInstantiation>,
    /// Bare identifier tails that supply a static module for a module
    /// contract, with the instances the contract names.
    pub(crate) tail_module_materializations:
        FxHashMap<StmtId, crate::sema::value_materialization::CheckedInstantiation>,
    pub(crate) selected_function_references:
        BTreeMap<Span, (super::CheckedFunctionTarget, Option<Type>)>,
    pub(crate) statically_resolved_calls: FxHashSet<ExprId>,
    /// User callable calls and structured stages keyed by their source span.
    pub argument_bindings: BTreeMap<Span, super::CheckedArguments>,
    pub statement_positions: FxHashMap<StmtId, super::StatementPosition>,
    /// `with` handler slots retain the common nominal error of their checked inputs.
    pub handler_input_types: FxHashMap<BlockId, Type>,
    /// Leading-dot variants keyed by the constructing call or member expression.
    pub inferred_variants: FxHashMap<ExprId, super::InferredVariant>,
    /// String literals whose expected type made them a `Path`.
    pub path_literals: FxHashSet<ExprId>,
    /// The schema field each record constructor argument supplies, keyed by call.
    pub record_constructor_fields: FxHashMap<ExprId, Vec<Name>>,
    /// What each `.Name` pattern stands for.
    pub inferred_variant_patterns:
        FxHashMap<crate::syntax::arena::PatternId, super::InferredVariantPattern>,
    /// The argument binding of each error constructor, keyed by call.
    pub error_constructors: FxHashMap<ExprId, super::CheckedErrorConstructor>,
    /// `if let` and `while let` conditions that bind the non-null value of an
    /// optional subject: `null` fails the condition before the pattern runs.
    pub optional_binding_conditions: FxHashSet<ExprId>,
    /// `guard let` statements whose subject is an optional, not a `Result`.
    pub optional_binding_guards: FxHashSet<StmtId>,
    /// Each `yield` that appends to a `collect` expression, with that
    /// expression. A `yield` that is not here suspends a producer.
    pub collect_yields: FxHashMap<StmtId, ExprId>,
    /// Calls through a value of a callable type, keyed by call, with the
    /// signature each was checked against.
    pub typed_callable_calls: FxHashMap<ExprId, crate::sema::types::SharedCallable>,
    /// List index expressions that count from the end, with the distance
    /// their negative literal index names.
    pub from_end_indexes: FxHashMap<ExprId, u32>,
    /// The operation each `value as TARGET` expression performs.
    pub conversions: FxHashMap<ExprId, super::Conversion>,
    /// Opaque checker proofs used by lowerers for control-flow decisions.
    pub checked_control_flow: super::CheckedControlFlowFacts,
    /// The resource kind of each binding of a managed `with` scope.
    pub resource_scopes: FxHashMap<ExprId, Vec<crate::modules::ManagedResource>>,
    /// Explicit checked ownership transfers keyed by statement or block in
    /// this same arena. Missing entries are unpublished facts.
    pub resource_transfers: super::ResourceTransferFacts,
    /// Each text pattern as the checker compiled it.
    pub text_patterns: FxHashMap<crate::syntax::arena::PatternId, super::TextPattern>,
}

#[derive(Clone, Debug, Default)]
pub struct BindingReadSites {
    by_span: Vec<(Span, super::BindingId)>,
    expressions_by_binding: FxHashMap<super::BindingId, Vec<(Span, ExprId)>>,
}

impl BindingReadSites {
    fn collect(program: &ArenaProgram, bindings: &super::ResolvedBindings) -> Self {
        let arena = &program.arena;
        let total = bindings.value_sites.len() + bindings.expressions.len() + bindings.tails.len();
        let mut sites = Vec::<(Span, super::BindingId)>::with_capacity(total);
        let mut keys = Vec::<u128>::with_capacity(total);
        let mut expressions_by_binding = FxHashMap::<_, Vec<_>>::default();
        let mut push = |span: Span, binding| {
            let position = ((span.source_id.raw() as u128) << 32) | span.start() as u128;
            let length = (span.end() - span.start()) as u128;
            keys.push((position << 64) | (length << 32) | sites.len() as u128);
            sites.push((span, binding));
        };
        for (&(span, _), &binding) in &bindings.value_sites {
            push(span, binding);
        }
        for (&expression, &binding) in &bindings.expressions {
            let span = arena.expr_span(expression);
            push(span, binding);
            expressions_by_binding.entry(binding).or_default().push((span, expression));
        }
        for (&statement, &binding) in &bindings.tails {
            push(arena.stmt_span(statement), binding);
        }
        keys.sort_unstable();
        let mut start = 0;
        while start < keys.len() {
            let span_key = keys[start] >> 32;
            let end = start + keys[start..].iter().take_while(|key| **key >> 32 == span_key).count();
            if end - start > 1 {
                keys[start..end].sort_unstable_by_key(|&key| sites[key as u32 as usize].1);
            }
            start = end;
        }
        let by_span = keys.iter().map(|&key| sites[key as u32 as usize]).collect();
        for expressions in expressions_by_binding.values_mut() {
            expressions.sort_unstable();
        }
        Self { by_span, expressions_by_binding }
    }

    pub fn read_within(&self, within: Span) -> impl Iterator<Item = super::BindingId> + '_ {
        let first = self
            .by_span
            .partition_point(|(span, _)| *span < Span::at(within.source_id, within.start()));
        self.by_span[first..]
            .iter()
            .take_while(move |(span, _)| span.source_id == within.source_id && span.start() <= within.end())
            .filter(move |(span, _)| span.end() <= within.end())
            .map(|&(_, binding)| binding)
    }

    pub fn expressions_reading(&self, binding: super::BindingId) -> &[(Span, ExprId)] {
        self.expressions_by_binding.get(&binding).map_or(&[], Vec::as_slice)
    }
}

fn span_key_sources<V>(map: &BTreeMap<Span, V>, sources: &mut FxHashSet<crate::source::SourceId>) {
    let mut next = map.keys().next().copied();
    while let Some(span) = next {
        sources.insert(span.source_id);
        let following = crate::source::SourceId::new(span.source_id.raw() + 1);
        next = map.range(Span::at(following, 0)..).next().map(|(span, _)| *span);
    }
}

fn span_set_sources(set: &std::collections::BTreeSet<Span>, sources: &mut FxHashSet<crate::source::SourceId>) {
    let mut next = set.first().copied();
    while let Some(span) = next {
        sources.insert(span.source_id);
        let following = crate::source::SourceId::new(span.source_id.raw() + 1);
        next = set.range(Span::at(following, 0)..).next().copied();
    }
}

fn expression_fact_sources(checked: &super::CheckOutput) -> FxHashSet<crate::source::SourceId> {
    let mut sources = FxHashSet::default();
    span_key_sources(&checked.expr_types, &mut sources);
    span_key_sources(&checked.requirement_targets, &mut sources);
    span_key_sources(&checked.projections, &mut sources);
    span_set_sources(&checked.proven_nonnull_fallback_receivers, &mut sources);
    span_set_sources(&checked.propagating_conditions, &mut sources);
    span_set_sources(&checked.plain_result_subjects, &mut sources);
    span_set_sources(&checked.plain_propagations, &mut sources);
    span_key_sources(&checked.api_calls, &mut sources);
    span_key_sources(&checked.selected_function_calls, &mut sources);
    span_set_sources(&checked.statically_resolved_call_spans, &mut sources);
    sources.extend(checked.resolved_type_expressions.instantiations.keys().map(|span| span.source_id));
    sources.extend(checked.scheme_callable_calls.keys().map(|site| site.source.source_id));
    sources.extend(checked.call_instantiations.keys().map(|site| site.source.source_id));
    span_key_sources(&checked.typed_callable_calls, &mut sources);
    span_key_sources(&checked.inferred_variants, &mut sources);
    span_set_sources(&checked.path_literals, &mut sources);
    span_key_sources(&checked.record_constructor_fields, &mut sources);
    span_key_sources(&checked.error_constructors, &mut sources);
    span_set_sources(&checked.optional_binding_spans, &mut sources);
    span_key_sources(&checked.from_end_indexes, &mut sources);
    span_key_sources(&checked.conversions, &mut sources);
    span_key_sources(&checked.resource_scopes, &mut sources);
    sources
}

struct BodyInputs {
    annotations: FxHashMap<(Option<Name>, TypeExprId), Type>,
    templates: FxHashMap<(crate::syntax::arena::TypeDefId, TypeExprId), Type>,
    argument_bindings: BTreeMap<Span, super::CheckedArguments>,
    resource_transfers: super::ResourceTransferFacts,
    checked_control_flow: super::CheckedControlFlowFacts,
}

impl BodyInputs {
    #[cfg(test)]
    fn cloned(checked: &super::CheckOutput) -> Self {
        Self {
            annotations: checked.resolved_type_expressions.annotations.clone(),
            templates: checked.resolved_type_expressions.templates.clone(),
            argument_bindings: checked.argument_bindings.clone(),
            resource_transfers: checked.resource_transfers.clone(),
            checked_control_flow: checked.checked_control_flow.clone(),
        }
    }

    fn take(checked: &mut super::CheckOutput) -> Self {
        Self {
            annotations: std::mem::take(&mut checked.resolved_type_expressions.annotations),
            templates: std::mem::take(&mut checked.resolved_type_expressions.templates),
            argument_bindings: std::mem::take(&mut checked.argument_bindings),
            resource_transfers: std::mem::take(&mut checked.resource_transfers),
            checked_control_flow: std::mem::take(&mut checked.checked_control_flow),
        }
    }
}

/// A selected function call that lowering may need as a function reference:
/// its span names no expression, or it is a shorthand record field.
#[derive(Clone, Debug)]
struct SelectedReference {
    span: Span,
    target: super::CheckedFunctionTarget,
    names_expression: bool,
    shorthand_records: Vec<(ExprId, Name)>,
}

/// The arena rows each entry of one checked fact names, in that fact's
/// iteration order.
#[derive(Clone, Debug)]
struct RowMatches<Id> {
    ids: Vec<Id>,
    ends: Vec<u32>,
}

impl<Id: Copy> RowMatches<Id> {
    fn with_capacity(entries: usize) -> Self {
        Self { ids: Vec::with_capacity(entries), ends: Vec::with_capacity(entries) }
    }

    fn push(&mut self, ids: impl IntoIterator<Item = Id>) {
        self.ids.extend(ids);
        self.ends.push(u32::try_from(self.ids.len()).expect("arena row matches fit in u32"));
    }

    fn collect<K, I: IntoIterator<Item = Id>>(
        entries: impl ExactSizeIterator<Item = K>,
        rows: impl Fn(K) -> I,
    ) -> Self {
        let mut matches = Self::with_capacity(entries.len());
        for entry in entries {
            matches.push(rows(entry));
        }
        matches
    }

    fn per_entry(&self) -> impl Iterator<Item = &[Id]> {
        let starts = std::iter::once(0).chain(self.ends.iter().copied());
        starts.zip(self.ends.iter().copied()).map(move |(start, end)| &self.ids[start as usize..end as usize])
    }

    /// Call `publish` with each matched row and the fact entry it matched.
    fn publish<E>(&self, entries: impl IntoIterator<Item = E>, mut publish: impl FnMut(Id, &E)) {
        let mut start = 0;
        for (entry, &end) in entries.into_iter().zip(&self.ends) {
            let end = end as usize;
            for &id in &self.ids[start..end] {
                publish(id, &entry);
            }
            start = end;
        }
    }
}

fn span_rows<Id>(mut rows: Vec<(Span, Id)>) -> Vec<(Span, Id)> {
    rows.sort_unstable_by_key(|&(span, _)| span);
    rows
}

fn rows_at<Id: Copy>(rows: &[(Span, Id)], span: Span) -> impl Iterator<Item = Id> + '_ {
    let first = rows.partition_point(|&(candidate, _)| candidate < span);
    rows[first..].iter().take_while(move |&&(candidate, _)| candidate == span).map(|&(_, id)| id)
}

/// The arena rows one checked output's body facts name. Publication reads
/// each fact's value from the output itself, so loads that share a module
/// record share that module's rows and match them once.
#[derive(Clone, Debug)]
pub(super) struct BodyFactRows {
    sources: FxHashSet<crate::source::SourceId>,
    expr_types: RowMatches<ExprId>,
    requirement_targets: RowMatches<ExprId>,
    projections: Vec<ExprId>,
    proven_nonnull_fallback_receivers: Vec<ExprId>,
    propagating_conditions: Vec<ExprId>,
    plain_result_subjects: Vec<ExprId>,
    plain_propagations: Vec<ExprId>,
    api_calls: RowMatches<ExprId>,
    selected_function_calls: RowMatches<ExprId>,
    statically_resolved_calls: Vec<ExprId>,
    instantiations: RowMatches<ExprId>,
    scheme_callable_calls: RowMatches<ExprId>,
    call_instantiations: RowMatches<ExprId>,
    typed_callable_calls: RowMatches<ExprId>,
    inferred_variants: RowMatches<ExprId>,
    path_literals: Vec<ExprId>,
    record_constructor_fields: RowMatches<ExprId>,
    error_constructors: RowMatches<ExprId>,
    optional_binding_conditions: Vec<ExprId>,
    from_end_indexes: RowMatches<ExprId>,
    conversions: RowMatches<ExprId>,
    resource_scopes: RowMatches<ExprId>,
    inferred_variant_patterns: RowMatches<PatternId>,
    text_patterns: RowMatches<PatternId>,
    statement_positions: Vec<(StmtId, super::StatementPosition)>,
    optional_binding_guards: Vec<StmtId>,
    tail_module_materializations: Vec<(StmtId, Span)>,
    collect_yields: Vec<(StmtId, Option<ExprId>)>,
    handler_input_types: RowMatches<BlockId>,
    references: Vec<SelectedReference>,
}

impl BodyFactRows {
    pub(super) fn project(program: &ArenaProgram, checked: &super::CheckOutput) -> Self {
        let arena = &program.arena;
        let rows = arena.source_rows();
        let sources = expression_fact_sources(checked);
        let mut candidates = sources.iter().flat_map(|&source| rows.expr_ids(source)).collect::<Vec<_>>();
        candidates.sort_unstable();
        let mut expressions = candidates.into_iter().map(|id| (arena.expr_span(id), id)).collect::<Vec<_>>();
        expressions.sort_unstable_by_key(|&(span, _)| span);
        let expressions = expressions.as_slice();
        let matching = |span: Span| rows_at(expressions, span);
        let of_kind = |span: Span, kind: fn(&ArenaExprKind) -> bool| {
            matching(span).filter(move |&id| kind(&arena.expr_kind(id)))
        };
        let mut expr_types = RowMatches::with_capacity(checked.expr_types.len());
        let mut next = 0;
        for &span in checked.expr_types.keys() {
            while next < expressions.len() && expressions[next].0 < span {
                next += 1;
            }
            let first = next;
            while next < expressions.len() && expressions[next].0 == span {
                next += 1;
            }
            expr_types.push(expressions[first..next].iter().map(|&(_, id)| id));
        }
        let selected_function_calls = RowMatches::collect(checked.selected_function_calls.keys(), |&span| matching(span));
        let references = Self::references(program, checked, &selected_function_calls);
        let patterns = |facts: usize, kind: fn(&ArenaPatternKind) -> bool| {
            if facts == 0 {
                return Vec::new();
            }
            span_rows(
                arena
                    .patterns
                    .iter()
                    .enumerate()
                    .filter(|(_, pattern)| kind(&pattern.kind))
                    .map(|(index, pattern)| (arena.span(pattern.span), PatternId::from_index(index)))
                    .collect(),
            )
        };
        let inferred_patterns = patterns(checked.inferred_variant_patterns.len(), ArenaPatternKind::is_inferred_variant);
        let text_patterns = patterns(checked.text_patterns.len(), |kind| matches!(kind, ArenaPatternKind::Text(_)));
        let collects: FxHashMap<Span, ExprId> = if checked.collect_yields.is_empty() {
            FxHashMap::default()
        } else {
            let mut sources = FxHashSet::default();
            sources.extend(checked.collect_yields.values().map(|span| span.source_id));
            sources
                .into_iter()
                .flat_map(|source| rows.expr_ids(source))
                .filter(|id| matches!(arena.expr_kind(*id), ArenaExprKind::Collect { .. }))
                .map(|id| (arena.expr_span(id), id))
                .collect()
        };
        let mut statement_sources = FxHashSet::default();
        span_key_sources(&checked.statement_positions, &mut statement_sources);
        span_set_sources(&checked.optional_binding_spans, &mut statement_sources);
        span_key_sources(&checked.collect_yields, &mut statement_sources);
        let module_plans: std::collections::BTreeSet<Span> = checked.call_instantiations.iter()
            .filter(|(site, evidence)| site.role == crate::sema::schemes::InstantiationRole::Value && evidence.is_module())
            .map(|(site, _)| site.source).collect();
        span_set_sources(&module_plans, &mut statement_sources);
        let mut tail_module_materializations = Vec::new();
        let mut statement_positions = Vec::with_capacity(checked.statement_positions.len());
        let mut optional_binding_guards = Vec::new();
        let mut collect_yields = Vec::with_capacity(checked.collect_yields.len());
        for id in statement_sources.iter().flat_map(|&source| rows.stmt_ids(source)) {
            let statement = arena.stmt(id);
            if let Some(&position) = checked.statement_positions.get(&statement.span) {
                statement_positions.push((id, position));
            }
            if matches!(statement.kind, ArenaStmtKind::Guard { .. })
                && checked.optional_binding_spans.contains(&statement.span)
            {
                optional_binding_guards.push(id);
            }
            if matches!(statement.kind, ArenaStmtKind::TailBareIdent(_)) && module_plans.contains(&statement.span) {
                tail_module_materializations.push((id, statement.span));
            }
            if matches!(
                statement.kind,
                ArenaStmtKind::Yield(_) | ArenaStmtKind::YieldDelegate(_)
            ) && let Some(collect) = checked.collect_yields.get(&statement.span)
            {
                collect_yields.push((id, collects.get(collect).copied()));
            }
        }
        let mut block_sources = FxHashSet::default();
        span_key_sources(&checked.handler_input_types, &mut block_sources);
        let blocks = span_rows(
            block_sources
                .into_iter()
                .flat_map(|source| rows.block_ids(source))
                .map(|id| (arena.span(arena.block(id).span), id))
                .collect(),
        );
        Self {
            sources,
            expr_types,
            requirement_targets: RowMatches::collect(checked.requirement_targets.keys(), |&span| matching(span)),
            projections: checked.projections.keys().flat_map(|&span| matching(span)).collect(),
            proven_nonnull_fallback_receivers: checked
                .proven_nonnull_fallback_receivers
                .iter()
                .flat_map(|&span| matching(span))
                .collect(),
            propagating_conditions: checked.propagating_conditions.iter().flat_map(|&span| matching(span)).collect(),
            plain_result_subjects: checked.plain_result_subjects.iter().flat_map(|&span| matching(span)).collect(),
            plain_propagations: checked.plain_propagations.iter().flat_map(|&span| matching(span)).collect(),
            api_calls: RowMatches::collect(checked.api_calls.keys(), |&span| matching(span)),
            selected_function_calls,
            statically_resolved_calls: checked
                .statically_resolved_call_spans
                .iter()
                .flat_map(|&span| matching(span))
                .collect(),
            instantiations: RowMatches::collect(checked.resolved_type_expressions.instantiations.keys(), |&span| {
                of_kind(span, |kind| matches!(kind, ArenaExprKind::Call { .. }))
            }),
            scheme_callable_calls: RowMatches::collect(checked.scheme_callable_calls.keys(), |site| matching(site.source)),
            call_instantiations: RowMatches::collect(checked.call_instantiations.keys(), |site| matching(site.source)),
            typed_callable_calls: RowMatches::collect(checked.typed_callable_calls.keys(), |&span| {
                of_kind(span, |kind| matches!(kind, ArenaExprKind::Call { .. }))
            }),
            inferred_variants: RowMatches::collect(checked.inferred_variants.keys(), |&span| matching(span)),
            path_literals: checked
                .path_literals
                .iter()
                .flat_map(|&span| of_kind(span, |kind| matches!(kind, ArenaExprKind::Str(_))))
                .collect(),
            record_constructor_fields: RowMatches::collect(checked.record_constructor_fields.keys(), |&span| matching(span)),
            error_constructors: RowMatches::collect(checked.error_constructors.keys(), |&span| matching(span)),
            optional_binding_conditions: checked
                .optional_binding_spans
                .iter()
                .flat_map(|&span| of_kind(span, |kind| matches!(kind, ArenaExprKind::PatternCondition { .. })))
                .collect(),
            from_end_indexes: RowMatches::collect(checked.from_end_indexes.keys(), |&span| {
                of_kind(span, |kind| matches!(kind, ArenaExprKind::Index { .. }))
            }),
            conversions: RowMatches::collect(checked.conversions.keys(), |&span| {
                of_kind(span, |kind| matches!(kind, ArenaExprKind::Convert { .. }))
            }),
            resource_scopes: RowMatches::collect(checked.resource_scopes.keys(), |&span| {
                of_kind(span, |kind| matches!(kind, ArenaExprKind::ResourceScope { .. }))
            }),
            inferred_variant_patterns: RowMatches::collect(checked.inferred_variant_patterns.keys(), |&span| {
                rows_at(&inferred_patterns, span)
            }),
            text_patterns: RowMatches::collect(checked.text_patterns.keys(), |&span| rows_at(&text_patterns, span)),
            statement_positions,
            optional_binding_guards,
            tail_module_materializations,
            collect_yields,
            handler_input_types: RowMatches::collect(checked.handler_input_types.keys(), |&span| rows_at(&blocks, span)),
            references,
        }
    }

    fn references(
        program: &ArenaProgram,
        checked: &super::CheckOutput,
        selected_function_calls: &RowMatches<ExprId>,
    ) -> Vec<SelectedReference> {
        let arena = &program.arena;
        let rows = arena.source_rows();
        let mut selected_sources = FxHashSet::default();
        span_key_sources(&checked.selected_function_calls, &mut selected_sources);
        let mut shorthand_fields = FxHashMap::<Span, Vec<(ExprId, Name)>>::default();
        for record in selected_sources.iter().flat_map(|&source| rows.shorthand_record_ids(source)) {
            let ArenaExprKind::Record(fields) = arena.expr_kind(record) else {
                continue;
            };
            for field in arena.record_fields(fields) {
                if let crate::syntax::arena::ArenaRecordFieldKind::Shorthand { name, span } = &field.kind {
                    let span = arena.span(*span);
                    if checked.selected_function_calls.contains_key(&span) {
                        shorthand_fields.entry(span).or_default().push((record, *name));
                    }
                }
            }
        }
        checked
            .selected_function_calls
            .iter()
            .zip(selected_function_calls.per_entry())
            .filter_map(|((&span, &target), ids)| {
                let shorthand_records = shorthand_fields.remove(&span).unwrap_or_default();
                let names_expression = !ids.is_empty();
                (!names_expression || !shorthand_records.is_empty()).then_some(SelectedReference {
                    span,
                    target,
                    names_expression,
                    shorthand_records,
                })
            })
            .collect()
    }
}

impl CompactBodyFacts {
    pub fn resource_transfer(&self, site: super::ResourceTransferSite) -> Option<bool> {
        self.resource_transfers.get(&site).copied()
    }

    #[cfg(test)]
    fn collect(
        program: &ArenaProgram,
        checked: &super::CheckOutput,
        imports: &[super::module_record::CompactImport],
    ) -> Self {
        Self::collect_with_inputs(program, checked, BodyInputs::cloned(checked), imports)
    }

    fn collect_with_inputs(
        program: &ArenaProgram,
        checked: &super::CheckOutput,
        inputs: BodyInputs,
        imports: &[super::module_record::CompactImport],
    ) -> Self {
        let arena = &program.arena;
        let entry = BodyFactRows::project(program, checked);
        let imported = imports.iter().map(|import| {
            crate::runtime::process::preparation_checkpoint();
            import.body_fact_rows(program)
        }).collect::<Vec<_>>();
        let BodyInputs {
            mut annotations,
            mut templates,
            mut argument_bindings,
            resource_transfers,
            mut checked_control_flow,
        } = inputs;
        for import in imports {
            crate::runtime::process::preparation_checkpoint();
            let output = import.output();
            annotations.extend(output.resolved_type_expressions.annotations.iter().map(|(key, value)| (*key, value.clone())));
            templates.extend(output.resolved_type_expressions.templates.iter().map(|(key, value)| (*key, value.clone())));
            output.argument_bindings.publish(&mut argument_bindings);
            checked_control_flow.merge_from(&output.checked_control_flow);
        }
        let mut facts = Self {
            resolved_type_expressions: super::ResolvedTypeExpressions {
                annotations,
                templates,
                instantiations: FxHashMap::default(),
            },
            resolved_bindings: checked.resolved_bindings.clone(),
            binding_reads: BindingReadSites::collect(program, &checked.resolved_bindings),
            argument_bindings,
            resource_transfers,
            checked_control_flow,
            ..Self::default()
        };
        facts.expr_types.reserve(
            entry.expr_types.ids.len() + imported.iter().map(|rows| rows.expr_types.ids.len()).sum::<usize>(),
        );
        facts.publish_rows(&entry, checked);
        let mut all_sources = entry.sources.clone();
        for (rows, import) in imported.iter().zip(imports) {
            facts.publish_rows(rows, import.output());
            all_sources.extend(rows.sources.iter().copied());
        }
        let type_at = |span: &Span| {
            imports
                .iter()
                .rev()
                .find_map(|import| import.output().expr_types.get(span))
                .or_else(|| checked.expr_types.get(span))
        };
        for (&statement, &binding) in &facts.resolved_bindings.tails {
            let Some(declaration) = facts.resolved_bindings.declarations.get(&binding) else { continue };
            let super::BindingKind::Module(key) = declaration.kind else { continue };
            if let Some(Type::Module(module)) = type_at(&arena.stmt_span(statement))
                && module.exact
                && module.origin == crate::sema::types::ModuleOrigin::Static(key)
            {
                facts.module_tail_types.entry(binding).or_insert_with(|| Type::Module(module.clone()));
            }
        }
        let references = || entry.references.iter().chain(imported.iter().flat_map(|rows| rows.references.iter()));
        let mut record_field_types = FxHashMap::default();
        for reference in references() {
            for &(record, name) in &reference.shorthand_records {
                let record_span = arena.expr_span(record);
                if !all_sources.contains(&record_span.source_id) {
                    continue;
                }
                let value_type = type_at(&reference.span).cloned().or_else(|| match type_at(&record_span) {
                    Some(Type::Record(fields)) => fields.get(&name).cloned(),
                    Some(Type::Map(_, value) | Type::Set(value)) => Some((**value).clone()),
                    _ => None,
                });
                if let Some(value_type) = value_type {
                    record_field_types.insert(reference.span, value_type);
                }
            }
        }
        for reference in references() {
            if !reference.names_expression || record_field_types.contains_key(&reference.span) {
                facts.selected_function_references.insert(
                    reference.span,
                    (
                        reference.target,
                        type_at(&reference.span)
                            .cloned()
                            .or_else(|| record_field_types.get(&reference.span).cloned()),
                    ),
                );
            }
        }
        facts
    }

    /// Publish `checked`'s body facts onto the rows they name; a fact
    /// published later for the same row wins.
    fn publish_rows(&mut self, rows: &BodyFactRows, checked: &super::CheckOutput) {
        fn insert<'a, Id: Copy + Eq + std::hash::Hash, K: 'a, V: Clone + 'a>(
            target: &mut FxHashMap<Id, V>,
            rows: &RowMatches<Id>,
            entries: impl IntoIterator<Item = (&'a K, &'a V)>,
        ) {
            rows.publish(entries, |id, (_, value)| {
                target.insert(id, (*value).clone());
            });
        }
        insert(&mut self.expr_types, &rows.expr_types, &checked.expr_types);
        insert(&mut self.requirement_targets, &rows.requirement_targets, &checked.requirement_targets);
        self.projections.extend(rows.projections.iter().copied());
        self.proven_nonnull_fallback_receivers.extend(rows.proven_nonnull_fallback_receivers.iter().copied());
        self.propagating_conditions.extend(rows.propagating_conditions.iter().copied());
        self.plain_result_subjects.extend(rows.plain_result_subjects.iter().copied());
        self.plain_propagations.extend(rows.plain_propagations.iter().copied());
        insert(&mut self.api_calls, &rows.api_calls, &checked.api_calls);
        insert(&mut self.selected_function_calls, &rows.selected_function_calls, &checked.selected_function_calls);
        self.statically_resolved_calls.extend(rows.statically_resolved_calls.iter().copied());
        insert(
            &mut self.resolved_type_expressions.instantiations,
            &rows.instantiations,
            &checked.resolved_type_expressions.instantiations,
        );
        rows.scheme_callable_calls.publish(&checked.scheme_callable_calls, |id, (site, value)| {
            self.scheme_callable_calls.insert(crate::sema::schemes::InstantiationSite { source: id, role: site.role }, **value);
        });
        rows.call_instantiations.publish(&checked.call_instantiations, |id, (site, value)| {
            self.call_instantiations
                .insert(crate::sema::schemes::InstantiationSite { source: id, role: site.role }, (*value).clone());
        });
        insert(&mut self.typed_callable_calls, &rows.typed_callable_calls, &checked.typed_callable_calls);
        insert(&mut self.inferred_variants, &rows.inferred_variants, &checked.inferred_variants);
        self.path_literals.extend(rows.path_literals.iter().copied());
        insert(&mut self.record_constructor_fields, &rows.record_constructor_fields, &checked.record_constructor_fields);
        insert(&mut self.error_constructors, &rows.error_constructors, &checked.error_constructors);
        self.optional_binding_conditions.extend(rows.optional_binding_conditions.iter().copied());
        insert(&mut self.from_end_indexes, &rows.from_end_indexes, &checked.from_end_indexes);
        insert(&mut self.conversions, &rows.conversions, &checked.conversions);
        insert(&mut self.resource_scopes, &rows.resource_scopes, &checked.resource_scopes);
        insert(&mut self.inferred_variant_patterns, &rows.inferred_variant_patterns, &checked.inferred_variant_patterns);
        insert(&mut self.text_patterns, &rows.text_patterns, &checked.text_patterns);
        self.statement_positions.extend(rows.statement_positions.iter().copied());
        self.optional_binding_guards.extend(rows.optional_binding_guards.iter().copied());
        for &(statement, span) in &rows.tail_module_materializations {
            if let Some(evidence) = checked.call_instantiations.get(&crate::sema::schemes::InstantiationSite::value(span)) {
                self.tail_module_materializations.insert(statement, evidence.clone());
            }
        }
        for &(statement, collect) in &rows.collect_yields {
            match collect {
                Some(collect) => {
                    self.collect_yields.insert(statement, collect);
                }
                None => {
                    self.collect_yields.remove(&statement);
                }
            }
        }
        insert(&mut self.handler_input_types, &rows.handler_input_types, &checked.handler_input_types);
    }
}

impl Checker {
    /// Check `program` for lowering when no entry check has run: embedded
    /// modules, directly prepared programs, and tests. A caller that already
    /// checked the program with `CheckOptions::embedded_bodies` passes that
    /// output to `compact_declarations` instead, so each body is checked once.
    pub fn check_compact_declarations(
        program: &ArenaProgram,
        sources: &crate::source::SourceMap,
        entry_source_id: crate::source::SourceId,
    ) -> CompactDeclOutput {
        let options = super::CheckOptions::for_execution();
        let checked = Checker::check_arena_with_sources_and_options(
            program,
            sources,
            entry_source_id,
            options,
        );
        Self::compact_declarations(program, checked)
    }

    /// The declarations and body facts lowering consumes, re-keyed from the
    /// check that produced the program's diagnostics. Compact execution passes
    /// the same checked boundaries as source checking because it is the same
    /// check.
    pub fn compact_declarations(
        program: &ArenaProgram,
        checked: super::CheckOutput,
    ) -> CompactDeclOutput {
        Self::compact_declarations_with_imports(program, checked, &[])
    }

    pub(super) fn compact_declarations_with_imports(
        program: &ArenaProgram,
        mut checked: super::CheckOutput,
        imports: &[super::module_record::CompactImport],
    ) -> CompactDeclOutput {
        assert!(
            checked.embedded_bodies_checked,
            "lowering needs facts for embedded implementation bodies"
        );
        program.symbol_owner().with_current(|| {
            let inputs = BodyInputs::take(&mut checked);
            let bodies = CompactBodyFacts::collect_with_inputs(program, &checked, inputs, imports);
            Self::compact_declarations_with_bodies(checked, bodies)
        })
    }

    pub(super) fn compact_declarations_with_bodies(checked: super::CheckOutput, bodies: CompactBodyFacts) -> CompactDeclOutput {
        let mut output = checked.checked_declarations.into_compact();
        output.bodies = bodies;
        output.scheme_callables = checked.scheme_callables;
        output.function_effect_facts = checked.function_effect_facts;
        output.stream_stage_types = checked.stream_stage_types;
        output.static_callable_aliases = checked.static_callable_aliases;
        output.parameter_types = checked.parameter_types;
        output.local_binding_types = checked.local_binding_types;
        output.function_return_types = checked.function_return_types;
        output.prepared_constants = checked.prepared_constants;
        output.diagnostics = checked.diagnostics.into_iter()
            .filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect();
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sema::check::CheckOptions;
    use crate::sema::schemes::{InstantiationRole, InstantiationSite};
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaProgramBuilder;
    use crate::syntax::parser::Parser;

    #[test]
    fn ordered_inputs_project_shared_spans_onto_all_current_rows() {
        let mut builder = ArenaProgramBuilder::with_token_capacity(8);
        let span = Span::new(SourceId::new(1), 2, 3);
        let other_span = Span::new(SourceId::new(2), 2, 3);
        let a = builder.push_bool_expr(true, span);
        let b = builder.push_null_expr(span);
        let other = builder.push_bool_expr(false, other_span);
        let program = builder.finish_with_statements(Default::default());
        let mut root = super::super::CheckOutput::default();
        root.expr_types.insert(span, Type::Bool);
        let mut first = super::super::CheckOutput::default();
        first.expr_types.insert(span, Type::Str);
        first.expr_types.insert(other_span, Type::Bool);
        let selected_span = Span::new(span.source_id, 5, 6);
        let target = super::super::CheckedFunctionTarget {
            definition: crate::syntax::arena::FunctionDefId::from_index(0),
            namespace: None,
            name: program.symbol_owner().intern("selected"),
        };
        first.selected_function_calls.insert(selected_span, target);
        let mut last = super::super::CheckOutput::default();
        last.expr_types.insert(span, Type::Int);
        last.expr_types.insert(selected_span, Type::UInt);
        let mut full = root.clone();
        full.merge_module_facts(&first);
        full.merge_module_facts(&last);
        let imports = [first, last].map(|output| super::super::module_record::CompactImport::Rebased(Box::new(output)));
        let actual = CompactBodyFacts::collect(&program, &root, &imports);
        let expected = CompactBodyFacts::collect(&program, &full, &[]);
        assert_eq!(actual.expr_types, expected.expr_types);
        assert_eq!(actual.expr_types[&a], Type::Int);
        assert_eq!(actual.expr_types[&b], Type::Int);
        assert_eq!(actual.expr_types[&other], Type::Bool);
        assert_eq!(actual.selected_function_references, expected.selected_function_references);
        assert_eq!(actual.selected_function_references[&selected_span], (target, Some(Type::UInt)));
    }

    #[test]
    fn source_scoped_row_selection_matches_whole_arena_scan() {
        let entry = "let values = collect { yield 1\n yield 2 }\n";
        let other = "let others = collect { yield 3 }\nlet pair = {values}\n";
        let mut builder = ArenaProgramBuilder::with_token_capacity(256);
        let parsed = Parser::parse_source_into_arena_builder(SourceId::new(0), entry, &mut builder);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let unrelated = Parser::parse_source_into_arena_builder(SourceId::new(1), other, &mut builder);
        assert!(unrelated.diagnostics.is_empty(), "{:?}", unrelated.diagnostics);
        let program = builder.finish_with_statements(parsed.statements);
        let checked = Checker::check_arena_with_options(&program, entry,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(checked.collect_yields.len(), 2);
        let arena = &program.arena;
        let facts = CompactBodyFacts::collect(&program, &checked, &[]);
        let collects = (0..arena.expr_tags.len())
            .map(ExprId::from_index)
            .filter(|id| matches!(arena.expr_kind(*id), ArenaExprKind::Collect { .. }))
            .map(|id| (arena.expr_span(id), id))
            .collect::<FxHashMap<_, _>>();
        let expected = (0..arena.stmt_tags.len())
            .map(StmtId::from_index)
            .filter_map(|id| {
                let span = arena.stmt_span(id);
                let collect = checked.collect_yields.get(&span)?;
                Some((id, *collects.get(collect)?))
            })
            .collect::<FxHashMap<_, _>>();
        assert_eq!(expected.len(), 2);
        assert_eq!(facts.collect_yields, expected);
        let expected_positions = (0..arena.stmt_tags.len())
            .map(StmtId::from_index)
            .filter_map(|id| Some((id, *checked.statement_positions.get(&arena.stmt_span(id))?)))
            .collect::<FxHashMap<_, _>>();
        assert!(!expected_positions.is_empty());
        assert_eq!(facts.statement_positions, expected_positions);
    }

    #[test]
    fn shared_expression_spans_preserve_checked_facts() {
        let source = "let value: Int = match Ok(3) { Ok(count) => count, Err(_) => 0 }\n";
        let source_id = SourceId::new(0);
        let mut builder = ArenaProgramBuilder::with_token_capacity(128);
        let parsed = Parser::parse_source_into_arena_builder(source_id, source, &mut builder);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let start = source.find('3').unwrap();
        let shared_span = Span::new(source_id, start, start + 1);
        builder.push_null_expr(shared_span);
        builder.push_bool_expr(false, shared_span);
        let program = builder.finish_with_statements(parsed.statements);
        let checked = Checker::check_arena_with_options(&program, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let arena = &program.arena;
        let facts = CompactBodyFacts::collect(&program, &checked, &[]);
        let mut typed_spans = BTreeMap::new();
        for index in 0..arena.expr_tags.len() {
            let id = ExprId::from_index(index);
            let span = arena.expr_span(id);
            let kind = arena.expr_kind(id);
            if checked.expr_types.contains_key(&span) {
                *typed_spans.entry(span).or_insert(0) += 1;
            }
            macro_rules! compare {
                ($dst:expr, $src:expr) => { assert_eq!(format!("{:?}", $dst), format!("{:?}", $src), "expression {index}"); };
            }
            compare!(facts.expr_types.get(&id), checked.expr_types.get(&span));
            compare!(facts.requirement_targets.get(&id), checked.requirement_targets.get(&span));
            assert_eq!(facts.projections.contains(&id), checked.projections.contains_key(&span));
            assert_eq!(facts.proven_nonnull_fallback_receivers.contains(&id), checked.proven_nonnull_fallback_receivers.contains(&span));
            assert_eq!(facts.propagating_conditions.contains(&id), checked.propagating_conditions.contains(&span));
            assert_eq!(facts.plain_result_subjects.contains(&id), checked.plain_result_subjects.contains(&span));
            assert_eq!(facts.plain_propagations.contains(&id), checked.plain_propagations.contains(&span));
            compare!(facts.api_calls.get(&id), checked.api_calls.get(&span));
            compare!(facts.selected_function_calls.get(&id), checked.selected_function_calls.get(&span));
            assert_eq!(facts.statically_resolved_calls.contains(&id), checked.statically_resolved_call_spans.contains(&span));
            let is_call = matches!(kind, ArenaExprKind::Call { .. });
            compare!(facts.resolved_type_expressions.instantiations.get(&id), checked.resolved_type_expressions.instantiations.get(&span).filter(|_| is_call));
            for role in [InstantiationRole::Call, InstantiationRole::Value] {
                compare!(facts.scheme_callable_calls.get(&InstantiationSite { source: id, role }), checked.scheme_callable_calls.get(&InstantiationSite { source: span, role }));
                compare!(facts.call_instantiations.get(&InstantiationSite { source: id, role }), checked.call_instantiations.get(&InstantiationSite { source: span, role }));
            }
            compare!(facts.typed_callable_calls.get(&id), checked.typed_callable_calls.get(&span).filter(|_| is_call));
            compare!(facts.inferred_variants.get(&id), checked.inferred_variants.get(&span));
            assert_eq!(facts.path_literals.contains(&id), matches!(kind, ArenaExprKind::Str(_)) && checked.path_literals.contains(&span));
            compare!(facts.record_constructor_fields.get(&id), checked.record_constructor_fields.get(&span));
            compare!(facts.error_constructors.get(&id), checked.error_constructors.get(&span));
            assert_eq!(facts.optional_binding_conditions.contains(&id), matches!(kind, ArenaExprKind::PatternCondition { .. }) && checked.optional_binding_spans.contains(&span));
            compare!(facts.from_end_indexes.get(&id), checked.from_end_indexes.get(&span).filter(|_| matches!(kind, ArenaExprKind::Index { .. })));
            compare!(facts.conversions.get(&id), checked.conversions.get(&span).filter(|_| matches!(kind, ArenaExprKind::Convert { .. })));
            compare!(facts.resource_scopes.get(&id), checked.resource_scopes.get(&span).filter(|_| matches!(kind, ArenaExprKind::ResourceScope { .. })));
        }
        assert!(typed_spans.values().any(|&count| count > 1), "fixture must have a shared checked span");
    }

    #[test]
    fn binding_read_sites_match_the_reference_span_and_binding_order() {
        let first = "let a = 1\nlet b = a + a\nlet c = b * a\nproc f(x) {\n let y = x + a\n return y + b\n}\nlet d = f(c)\n";
        let mut builder = ArenaProgramBuilder::with_token_capacity(512);
        let parsed = Parser::parse_source_into_arena_builder(SourceId::new(0), first, &mut builder);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = builder.finish_with_statements(parsed.statements);
        let mut bindings = super::super::ResolvedBindings::collect(&program);
        let distinct = bindings.expressions.values().copied().collect::<std::collections::BTreeSet<_>>();
        assert!(distinct.len() >= 4, "fixture must read several bindings");
        let shared = Span::new(SourceId::new(0), 4, 9);
        let owner = program.symbol_owner();
        for (index, binding) in distinct.iter().rev().enumerate() {
            bindings.value_sites.insert((shared, owner.intern(&format!("tie{index}"))), *binding);
        }
        let mut expected = bindings.value_sites.iter().map(|(&(span, _), &binding)| (span, binding)).collect::<Vec<_>>();
        expected.extend(bindings.expressions.iter().map(|(&id, &binding)| (program.arena.expr_span(id), binding)));
        expected.extend(bindings.tails.iter().map(|(&id, &binding)| (program.arena.stmt_span(id), binding)));
        expected.sort_unstable_by_key(|&(span, binding)| (super::super::fact_slots::span_order_key(span), binding));
        let actual = BindingReadSites::collect(&program, &bindings);
        assert_eq!(actual.by_span, expected);
        assert!(expected.windows(2).any(|pair| pair[0].0 == pair[1].0 && pair[0].1 != pair[1].1));
    }
}
