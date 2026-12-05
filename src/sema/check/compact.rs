#![allow(clippy::single_call_fn)]

use super::{
    BTreeMap, Checker, Diagnostic, ErrorFamilyInfo, FxHashMap, FxHashSet, Name, Span, TagVariantInfo, Type,
};
use crate::sema::types::CallableParamType;
use crate::symbol::QualifiedName;
use crate::syntax::arena::{
    ArenaExprKind, ArenaExprTag, ArenaProgram, ArenaStmtKind, BlockId, ExprId, StmtId, TypeExprId,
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
    pub expr_types: FxHashMap<ExprId, Type>,
    pub projections: FxHashSet<ExprId>,
    /// Optional receivers whose checked presence proof makes their fallback unreachable.
    pub proven_nonnull_fallback_receivers: FxHashSet<ExprId>,
    /// Condition operands whose `Result[Bool]` propagates its failure; each
    /// lowers as the same expression under a `?`.
    pub propagating_conditions: FxHashSet<ExprId>,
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

impl CompactBodyFacts {
    pub fn resource_transfer(&self, site: super::ResourceTransferSite) -> Option<bool> {
        self.resource_transfers.get(&site).copied()
    }

    fn collect(
        program: &ArenaProgram,
        checked: &super::CheckOutput,
        imports: &[super::module_record::CompactImport],
    ) -> Self {
        let arena = &program.arena;
        // The entry is published first. A later checked import wins when
        // several owners publish a fact for the same span.
        let outputs = || std::iter::once(checked).chain(imports.iter().map(super::module_record::CompactImport::output));
        let mut facts = Self {
            resolved_type_expressions: super::ResolvedTypeExpressions {
                annotations: checked.resolved_type_expressions.annotations.clone(),
                templates: checked.resolved_type_expressions.templates.clone(),
                instantiations: FxHashMap::default(),
            },
            resolved_bindings: checked.resolved_bindings.clone(),
            binding_reads: BindingReadSites::collect(program, &checked.resolved_bindings),
            argument_bindings: checked.argument_bindings.clone(),
            resource_transfers: checked.resource_transfers.clone(),
            checked_control_flow: checked.checked_control_flow.clone(),
            ..Self::default()
        };
        let mut selected_function_expr_spans = FxHashSet::default();
        let mut record_field_types = BTreeMap::new();
        facts.expr_types.reserve(outputs().map(|output| output.expr_types.len()).sum());
        let mut expression_sources = expression_fact_sources(checked);
        let mut imports_by_source = FxHashMap::<_, Vec<&super::CheckOutput>>::default();
        for import in imports {
            for source in expression_fact_sources(import.output()) {
                expression_sources.insert(source);
                imports_by_source.entry(source).or_default().push(import.output());
            }
        }
        let type_at = |span: &Span| {
            imports_by_source.get(&span.source_id).into_iter().flatten().rev()
                .find_map(|output| output.expr_types.get(span))
                .or_else(|| checked.expr_types.get(span))
        };
        let rows = arena.source_rows();
        let mut candidates = expression_sources
            .iter()
            .flat_map(|&source| rows.expr_ids(source))
            .collect::<Vec<_>>();
        candidates.sort_unstable();
        let mut expressions = Vec::with_capacity(candidates.len());
        for id in candidates {
            let span = arena.expr_span(id);
            expressions.push((span, id));
            if arena.expr_tag(id) != ArenaExprTag::Record { continue; }
            if let ArenaExprKind::Record(fields) = arena.expr_kind(id) {
                for field in arena.record_fields(fields) {
                    let crate::syntax::arena::ArenaRecordFieldKind::Shorthand {
                        name,
                        span: field_span,
                    } = &field.kind
                    else {
                        continue;
                    };
                    let field_span = arena.span(*field_span);
                    if !checked.selected_function_calls.contains_key(&field_span)
                        && !imports_by_source.get(&field_span.source_id).into_iter().flatten()
                            .any(|output| output.selected_function_calls.contains_key(&field_span))
                    {
                        continue;
                    }
                    let value_type = type_at(&field_span).cloned().or_else(|| match type_at(&span) {
                        Some(Type::Record(fields)) => fields.get(name).cloned(),
                        Some(Type::Map(_, value) | Type::Set(value)) => Some((**value).clone()),
                        _ => None,
                    });
                    if let Some(value_type) = value_type {
                        record_field_types.insert(field_span, value_type);
                    }
                }
            }
        }
        expressions.sort_unstable_by_key(|&(span, _)| span);
        for output in outputs() {
            facts.project_expressions(arena, output, &expressions, &mut selected_function_expr_spans);
        }
        if !checked.inferred_variant_patterns.is_empty() {
            for (index, pattern) in arena.patterns.iter().enumerate() {
                if pattern.kind.is_inferred_variant()
                    && let Some(resolved) = checked
                        .inferred_variant_patterns
                        .get(&arena.span(pattern.span))
                {
                    facts.inferred_variant_patterns.insert(
                        crate::syntax::arena::PatternId::from_index(index),
                        resolved.clone(),
                    );
                }
            }
        }
        if !checked.text_patterns.is_empty() {
            for (index, pattern) in arena.patterns.iter().enumerate() {
                if matches!(
                    pattern.kind,
                    crate::syntax::arena::ArenaPatternKind::Text(_)
                ) && let Some(compiled) = checked.text_patterns.get(&arena.span(pattern.span))
                {
                    facts.text_patterns.insert(
                        crate::syntax::arena::PatternId::from_index(index),
                        compiled.clone(),
                    );
                }
            }
        }
        // The checker names a `collect` expression by its span.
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
        for id in statement_sources.iter().flat_map(|&source| rows.stmt_ids(source)) {
            let statement = arena.stmt(id);
            if let Some(position) = checked.statement_positions.get(&statement.span) {
                facts.statement_positions.insert(id, *position);
            }
            if matches!(statement.kind, ArenaStmtKind::Guard { .. })
                && checked.optional_binding_spans.contains(&statement.span)
            {
                facts.optional_binding_guards.insert(id);
            }
            if matches!(
                statement.kind,
                ArenaStmtKind::Yield(_) | ArenaStmtKind::YieldDelegate(_)
            ) && let Some(collect) = checked.collect_yields.get(&statement.span)
                && let Some(collect) = collects.get(collect)
            {
                facts.collect_yields.insert(id, *collect);
            }
        }
        if !checked.handler_input_types.is_empty() {
            let mut sources = FxHashSet::default();
            span_key_sources(&checked.handler_input_types, &mut sources);
            for id in sources.into_iter().flat_map(|source| rows.block_ids(source)) {
                if let Some(ty) = checked
                    .handler_input_types
                    .get(&arena.span(arena.block(id).span))
                {
                    facts.handler_input_types.insert(id, ty.clone());
                }
            }
        }
        for output in outputs() {
            for (&span, &target) in &output.selected_function_calls {
                if !selected_function_expr_spans.contains(&span) || record_field_types.contains_key(&span) {
                    facts.selected_function_references.insert(
                        span,
                        (
                            target,
                            type_at(&span)
                                .cloned()
                                .or_else(|| record_field_types.get(&span).cloned()),
                        ),
                    );
                }
            }
        }
        facts
    }

    fn project_expressions(
        &mut self,
        arena: &crate::syntax::arena::AstArena,
        checked: &super::CheckOutput,
        expressions: &[(Span, ExprId)],
        selected_function_expr_spans: &mut FxHashSet<Span>,
    ) {
        let mut expr_index = checked.expr_types.first_key_value().map_or(0, |(span, _)| {
            expressions.partition_point(|(candidate, _)| candidate < span)
        });
        for (&span, ty) in &checked.expr_types {
            while expr_index < expressions.len() && expressions[expr_index].0 < span {
                expr_index += 1;
            }
            while expr_index < expressions.len() && expressions[expr_index].0 == span {
                self.expr_types.insert(expressions[expr_index].1, ty.clone());
                expr_index += 1;
            }
        }
        macro_rules! matching_ids {
            ($span:expr) => {{
                let span = $span;
                let first = expressions.partition_point(|&(candidate, _)| candidate < span);
                expressions[first..].iter().take_while(move |&&(candidate, _)| candidate == span).map(|&(_, id)| id)
            }};
        }
        for (span, value) in &checked.requirement_targets {
            for id in matching_ids!(*span) {
                self.requirement_targets.insert(id, value.clone());
            }
        }
        for span in checked.projections.keys() {
            for id in matching_ids!(*span) {
                self.projections.insert(id);
            }
        }
        for &span in &checked.proven_nonnull_fallback_receivers {
            for id in matching_ids!(span) {
                self.proven_nonnull_fallback_receivers.insert(id);
            }
        }
        for &span in &checked.propagating_conditions {
            for id in matching_ids!(span) {
                self.propagating_conditions.insert(id);
            }
        }
        for (span, value) in &checked.api_calls {
            for id in matching_ids!(*span) {
                self.api_calls.insert(id, value.clone());
            }
        }
        for (span, value) in &checked.selected_function_calls {
            for id in matching_ids!(*span) {
                self.selected_function_calls.insert(id, *value);
                selected_function_expr_spans.insert(*span);
            }
        }
        for &span in &checked.statically_resolved_call_spans {
            for id in matching_ids!(span) {
                self.statically_resolved_calls.insert(id);
            }
        }
        for (span, value) in &checked.resolved_type_expressions.instantiations {
            for id in matching_ids!(*span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::Call { .. }) { continue; }
                self.resolved_type_expressions.instantiations.insert(id, value.clone());
            }
        }
        for (site, value) in &checked.scheme_callable_calls {
            for id in matching_ids!(site.source) {
                self.scheme_callable_calls.insert(crate::sema::schemes::InstantiationSite { source: id, role: site.role }, *value);
            }
        }
        for (site, value) in &checked.call_instantiations {
            for id in matching_ids!(site.source) {
                self.call_instantiations.insert(crate::sema::schemes::InstantiationSite { source: id, role: site.role }, value.clone());
            }
        }
        for (span, value) in &checked.typed_callable_calls {
            for id in matching_ids!(*span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::Call { .. }) { continue; }
                self.typed_callable_calls.insert(id, value.clone());
            }
        }
        for (span, value) in &checked.inferred_variants {
            for id in matching_ids!(*span) {
                self.inferred_variants.insert(id, value.clone());
            }
        }
        for &span in &checked.path_literals {
            for id in matching_ids!(span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::Str(_)) { continue; }
                self.path_literals.insert(id);
            }
        }
        for (span, value) in &checked.record_constructor_fields {
            for id in matching_ids!(*span) {
                self.record_constructor_fields.insert(id, value.clone());
            }
        }
        for (span, value) in &checked.error_constructors {
            for id in matching_ids!(*span) {
                self.error_constructors.insert(id, value.clone());
            }
        }
        for &span in &checked.optional_binding_spans {
            for id in matching_ids!(span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::PatternCondition { .. }) { continue; }
                self.optional_binding_conditions.insert(id);
            }
        }
        for (span, value) in &checked.from_end_indexes {
            for id in matching_ids!(*span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::Index { .. }) { continue; }
                self.from_end_indexes.insert(id, *value);
            }
        }
        for (span, value) in &checked.conversions {
            for id in matching_ids!(*span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::Convert { .. }) { continue; }
                self.conversions.insert(id, *value);
            }
        }
        for (span, value) in &checked.resource_scopes {
            for id in matching_ids!(*span) {
                if !matches!(arena.expr_kind(id), ArenaExprKind::ResourceScope { .. }) { continue; }
                self.resource_scopes.insert(id, value.clone());
            }
        }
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
        checked: super::CheckOutput,
        imports: &[super::module_record::CompactImport],
    ) -> CompactDeclOutput {
        assert!(
            checked.embedded_bodies_checked,
            "lowering needs facts for embedded implementation bodies"
        );
        program.symbol_owner().with_current(|| {
            let bodies = CompactBodyFacts::collect(program, &checked, imports);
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
        })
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
