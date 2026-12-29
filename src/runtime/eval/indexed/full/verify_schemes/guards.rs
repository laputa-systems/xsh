use super::{IrVerifyError, SchemeScope};
use super::super::{guard_schemes::FullGuardScope, IrRange, IR_NONE};
use crate::sema::guarded_requirements::GuardScopeId;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct BinderPack {
    pub(super) types: Range<usize>,
    pub(super) rows: Range<usize>,
    pub(super) effects: Range<usize>,
}

#[derive(Clone, Debug)]
pub(super) struct GuardPack {
    pub(super) metadata: FullGuardScope,
    pub(super) bindings: BinderPack,
}

pub(super) struct GuardOutputTypes<'a> {
    pub(super) result: &'a super::SchemeType,
    pub(super) condition: &'a super::SchemeType,
    pub(super) branch: &'a super::SchemeType,
    pub(super) fallback: &'a super::SchemeType,
}

pub(super) fn verify_output_types(
    store: &super::FullStore, scope: &SchemeScope, id: GuardScopeId,
    output: super::super::guard_schemes::FullGuardOutput, actual: GuardOutputTypes<'_>,
    budget: &mut super::SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let parent = scope.guards.parent_scope(scope, id)?;
    let local = scope.with_guard(Some(id))?;
    let outward = super::decode_scheme_type(store, &parent, output.outward, budget, 0)?;
    if !super::body_types_equal(actual.result, &outward) { return Err(IrVerifyError::new("guarded output disagrees with its parent result")); }
    let present = super::decode_scheme_type(store, &local, output.present, budget, 0)?;
    let absent = super::decode_scheme_type(store, &parent, output.absent, budget, 0)?;
    if !matches!(actual.condition.closed_ground_type(), Some(crate::sema::types::Type::Bool | crate::sema::types::Type::Status)) { return Err(IrVerifyError::new("guarded output condition has no boolean contract")); }
    let (selected, fallback) = if output.nonnull_when { (&present, &absent) } else { (&absent, &present) };
    if !super::body_types_equal(actual.branch, selected) || !super::body_types_equal(actual.fallback, fallback) { return Err(IrVerifyError::new("guarded output branches disagree with their actual producers")); }
    Ok(())
}

#[derive(Clone, Debug)]
pub(super) struct GuardCensus {
    pub(super) owner: super::FullSchemeId,
    pub(super) root: BinderPack,
    pub(super) root_applications: IrRange,
    pub(super) root_operations: IrRange,
    pub(super) root_methods: IrRange,
    pub(super) root_wrappers: IrRange,
    pub(super) root_guard_calls: IrRange,
    pub(super) scopes: Vec<GuardPack>,
    pub(super) memberships: BTreeMap<usize, GuardScopeId>,
    pub(super) children: BTreeMap<Option<GuardScopeId>, Vec<GuardScopeId>>,
    pub(super) outputs: BTreeMap<usize, GuardScopeId>,
}

#[derive(Clone, Debug, Default)]
pub(super) enum GuardScopes {
    #[default]
    Root,
    Scoped(Arc<GuardCensus>),
}

impl GuardScopes {
    pub(super) fn parent_scope(&self, scope: &SchemeScope, id: GuardScopeId) -> Result<SchemeScope, IrVerifyError> {
        let Self::Scoped(census) = self else { return Err(IrVerifyError::new("guarded output has no owning census")); };
        scope.with_guard(census.parent(id)?)
    }

    #[cfg(test)]
    pub(super) fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        match self {
            Self::Root => 0,
            Self::Scoped(census) => size_of::<GuardCensus>() + 2 * size_of::<usize>()
                + census.scopes.capacity() * size_of::<GuardPack>()
                + census.outputs.len() * size_of::<(usize, GuardScopeId)>()
                + census.memberships.len() * size_of::<(usize, GuardScopeId)>()
                + census.children.len() * size_of::<(Option<GuardScopeId>, Vec<GuardScopeId>)>()
                + census.children.values().map(|children| children.capacity() * size_of::<GuardScopeId>()).sum::<usize>(),
        }
    }
}

impl GuardCensus {
    pub(super) fn scope(&self, id: GuardScopeId) -> Result<&GuardPack, IrVerifyError> {
        self.scopes.get(id.index()).filter(|scope| scope.metadata.id == id.raw())
            .ok_or_else(|| IrVerifyError::new("guard scope is outside its callable"))
    }

    pub(super) fn parent(&self, id: GuardScopeId) -> Result<Option<GuardScopeId>, IrVerifyError> {
        let parent = self.scope(id)?.metadata.parent;
        if parent == IR_NONE { return Ok(None); }
        let parent = GuardScopeId::from_index(parent as usize).map_err(|_| IrVerifyError::new("guard parent scope is invalid"))?;
        if parent.index() >= id.index() { return Err(IrVerifyError::new("guard scope ancestry is forward or cyclic")); }
        Ok(Some(parent))
    }

    pub(super) fn visible(&self, mut active: Option<GuardScopeId>, required: GuardScopeId) -> Result<bool, IrVerifyError> {
        for _ in 0..=crate::sema::constraints::MAX_TYPE_DEPTH {
            let Some(scope) = active else { return Ok(false); };
            if scope == required { return Ok(true); }
            active = self.parent(scope)?;
        }
        Err(IrVerifyError::new("guard scope ancestry is too deep"))
    }
}

impl SchemeScope {
    pub(super) fn pattern_binding_view(
        &self, store: &super::FullStore, decoder: &super::FullDecoder<'_>, comparison: usize,
        source: usize, actual: &super::SchemeType, budget: &mut super::SchemeInstantiationBudget,
    ) -> Result<Option<super::SchemeType>, IrVerifyError> {
        let GuardScopes::Scoped(census) = &self.guards else { return Ok(None); };
        let parent = self.at_instruction(comparison)?.active_guard;
        for &id in census.children.get(&parent).into_iter().flatten() {
            budget.charge(1)?;
            let pack = census.scope(id)?;
            if pack.metadata.comparison_instruction as usize != comparison { continue; }
            if !decoder.checked_optional_binding_source_matches(comparison, pack.metadata.source_instruction as usize, &mut |amount| budget.charge(amount))? {
                return Err(IrVerifyError::new("guarded pattern binding has no exact optional producer"));
            }
            if decoder.checked_optional_binding_source(comparison, &mut |amount| budget.charge(amount))? != Some(source) {
                return Err(IrVerifyError::new("guarded pattern binding has a different physical subject"));
            }
            let parent_scope = self.with_guard(parent)?;
            let expected = super::decode_scheme_type(store, &parent_scope, pack.metadata.source, budget, 0)?;
            if !super::body_types_equal(actual, &expected) {
                return Err(IrVerifyError::new("guarded pattern binding source disagrees with its producer"));
            }
            return super::decode_scheme_type(store, &self.with_guard(Some(id))?, pack.metadata.view, budget, 0).map(Some);
        }
        Ok(None)
    }

    pub(super) fn guard_output_at(&self, instruction: usize) -> Result<Option<(GuardScopeId, super::super::guard_schemes::FullGuardOutput)>, IrVerifyError> {
        let GuardScopes::Scoped(census) = &self.guards else { return Ok(None); };
        let Some(&id) = census.outputs.get(&instruction) else { return Ok(None); };
        let output = census.scope(id)?.metadata.output.ok_or_else(|| IrVerifyError::new("guarded output index has no relation"))?;
        if output.instruction as usize != instruction || census.parent(id)? != self.at_instruction(instruction)?.active_guard { return Err(IrVerifyError::new("guarded output is outside its actual parent")); }
        Ok(Some((id, output)))
    }

    pub(super) fn owned_requirements(&self, root: &super::FullScheme) -> Result<super::super::schemes::FullRequirementRanges, IrVerifyError> {
        if let GuardScopes::Scoped(census) = &self.guards {
            if root.applications != census.root_applications || root.operations != census.root_operations
                || root.methods != census.root_methods || root.wrappers != census.root_wrappers || root.guard_calls != census.root_guard_calls
            { return Err(IrVerifyError::new("guard requirement pack belongs to another callable")); }
            if let Some(id) = self.active_guard {
                let metadata = census.scope(id)?.metadata;
                return Ok(super::super::schemes::FullRequirementRanges { applications: metadata.applications, operations: metadata.operations, methods: metadata.methods, wrappers: metadata.wrappers, effect_predicates: metadata.effect_predicates, guard_calls: metadata.guard_calls });
            }
        }
        Ok(super::super::schemes::FullRequirementRanges { applications: root.applications, operations: root.operations, methods: root.methods, wrappers: root.wrappers, effect_predicates: root.effect_predicates, guard_calls: root.guard_calls })
    }

    pub(super) fn visible_effect_predicates(&self, root: &super::FullScheme) -> Result<Vec<IrRange>, IrVerifyError> {
        let mut ranges = Vec::new();
        if let GuardScopes::Scoped(census) = &self.guards {
            let mut active = self.active_guard;
            while let Some(id) = active {
                if ranges.len() > crate::sema::constraints::MAX_TYPE_DEPTH { return Err(IrVerifyError::new("guard predicate ancestry is too deep")); }
                ranges.push(census.scope(id)?.metadata.effect_predicates);
                active = census.parent(id)?;
            }
        }
        ranges.push(root.effect_predicates);
        Ok(ranges)
    }

    pub(super) fn binding_pack(&self) -> Result<BinderPack, IrVerifyError> {
        match &self.guards {
            GuardScopes::Root => Ok(BinderPack { types: 0..self.type_parameters.len(), rows: 0..self.row_parameters.len(), effects: 0..self.effects.parameters.len() }),
            GuardScopes::Scoped(census) => match self.active_guard {
                Some(id) => Ok(census.scope(id)?.bindings.clone()),
                None => Ok(census.root.clone()),
            },
        }
    }

    pub(super) fn with_guard(&self, guard: Option<GuardScopeId>) -> Result<Self, IrVerifyError> {
        let mut view = self.clone();
        match &self.guards {
            GuardScopes::Root if guard.is_some() => return Err(IrVerifyError::new("callable has no guard scope")),
            GuardScopes::Root => {},
            GuardScopes::Scoped(census) => {
                let ranges = match guard {
                    Some(id) => {
                        let scope = census.scope(id)?;
                        (scope.metadata.applications, scope.metadata.operations, scope.metadata.methods, scope.metadata.wrappers, scope.metadata.guard_calls)
                    }
                    None => (census.root_applications, census.root_operations, census.root_methods, census.root_wrappers, census.root_guard_calls),
                };
                (view.applications, view.operations, view.methods, view.wrappers, view.guard_calls) = ranges;
            }
        }
        view.active_guard = guard;
        Ok(view)
    }

    pub(super) fn at_instruction(&self, instruction: usize) -> Result<Self, IrVerifyError> {
        let guard = match &self.guards {
            GuardScopes::Root => None,
            GuardScopes::Scoped(census) => census.memberships.get(&instruction).copied(),
        };
        self.with_guard(guard)
    }

    fn binder_guard(&self, index: usize, select: impl Fn(&BinderPack) -> &Range<usize>) -> Result<Option<GuardScopeId>, IrVerifyError> {
        let GuardScopes::Scoped(census) = &self.guards else { return Ok(None); };
        if select(&census.root).contains(&index) { return Ok(None); }
        let position = census.scopes.partition_point(|scope| select(&scope.bindings).end <= index);
        let required = census.scopes.get(position).filter(|scope| select(&scope.bindings).contains(&index))
            .ok_or_else(|| IrVerifyError::new("binder has no root or guard owner"))?;
        let required = GuardScopeId::from_index(required.metadata.id as usize).map_err(|_| IrVerifyError::new("guard binder owner is invalid"))?;
        if census.visible(self.active_guard, required)? { Ok(Some(required)) }
        else { Err(IrVerifyError::new("guard-local binder is outside its active scope")) }
    }

    pub(super) fn check_type_binder(&self, index: usize) -> Result<Option<GuardScopeId>, IrVerifyError> {
        if index >= self.type_parameters.len() { return Err(IrVerifyError::new("scheme type parameter is out of scope")); }
        self.binder_guard(index, |pack| &pack.types)
    }

    pub(super) fn check_row_binder(&self, index: usize) -> Result<Option<GuardScopeId>, IrVerifyError> {
        if index >= self.row_parameters.len() { return Err(IrVerifyError::new("scheme row parameter is out of scope")); }
        self.binder_guard(index, |pack| &pack.rows)
    }

    pub(super) fn check_effect_binder(&self, index: usize) -> Result<Option<GuardScopeId>, IrVerifyError> {
        if index >= self.effects.parameters.len() { return Err(IrVerifyError::new("scheme effect parameter is out of scope")); }
        self.binder_guard(index, |pack| &pack.effects)
    }
    pub(super) fn check_guard_visibility(&self, required: Option<GuardScopeId>) -> Result<(), IrVerifyError> {
        let Some(required) = required else { return Ok(()); };
        let GuardScopes::Scoped(census) = &self.guards else { return Err(IrVerifyError::new("guard-local type escaped its callable")); };
        if census.visible(self.active_guard, required)? { Ok(()) }
        else { Err(IrVerifyError::new("guard-local binder is outside its active scope")) }
    }

    pub(super) fn combine_guard_requirements(&self, left: Option<GuardScopeId>, right: Option<GuardScopeId>) -> Result<Option<GuardScopeId>, IrVerifyError> {
        let (Some(left), Some(right)) = (left, right) else { return Ok(left.or(right)); };
        let GuardScopes::Scoped(census) = &self.guards else { return Err(IrVerifyError::new("guard-local type has no callable scope")); };
        if census.visible(Some(left), right)? { Ok(Some(left)) }
        else if census.visible(Some(right), left)? { Ok(Some(right)) }
        else { Err(IrVerifyError::new("type refers to sibling guard scopes")) }
    }

}

pub(super) fn verify_body_sources(
    store: &super::FullStore, decoder: &super::FullDecoder<'_>, scope: &SchemeScope,
    types: &BTreeMap<usize, super::SchemeType>, prefix: Option<&super::ProducerPrefixContext<'_>>,
    budget: &mut super::SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let GuardScopes::Scoped(census) = &scope.guards else { return Ok(()); };
    let prefix = prefix.ok_or_else(|| IrVerifyError::new("guarded body has no physical prefix proof"))?;
    for pack in census.scopes.iter().filter(|pack| pack.metadata.has_body()) {
        budget.charge(1)?;
        let id = GuardScopeId::from_index(pack.metadata.id as usize).map_err(|_| IrVerifyError::new("guard scope id is invalid"))?;
        let parent = census.parent(id)?;
        let parent_scope = scope.with_guard(parent)?;
        let source = pack.metadata.source_instruction as usize;
        let comparison = pack.metadata.comparison_instruction as usize;
        if scope.at_instruction(source)?.active_guard != parent || scope.at_instruction(comparison)?.active_guard != parent {
            return Err(IrVerifyError::new("guard source or comparison is outside its parent scope"));
        }
        let expected = super::decode_scheme_type(store, &parent_scope, pack.metadata.source, budget, 0)?;
        if types.get(&source).is_none_or(|actual| !super::body_types_equal(actual, &expected)) {
            return Err(IrVerifyError::new("guard source disagrees with its checked producer"));
        }
        if let Some(output) = pack.metadata.output {
            let instruction = output.instruction as usize;
            let condition = match decoder.expression_view(instruction)? {
                super::schema::ExprView::IfExpr { mut branches, .. } => {
                    let (condition, _) = branches.next().transpose()?.ok_or_else(|| IrVerifyError::new("guarded output has no physical condition"))?;
                    if branches.next().is_some() { return Err(IrVerifyError::new("guarded output condition does not exactly classify its source")); }
                    condition.raw() as usize
                }
                super::schema::ExprView::PatternIf { mut branches, .. } => {
                    let (condition, _, _) = branches.next().transpose()?.ok_or_else(|| IrVerifyError::new("guarded output has no physical condition"))?;
                    if branches.next().is_some() { return Err(IrVerifyError::new("guarded output condition does not exactly classify its source")); }
                    condition.raw() as usize
                }
                _ => return Err(IrVerifyError::new("guarded output is not its physical conditional")),
            };
            if !prefix.guard_output_condition(decoder, condition, comparison, source, output.nonnull_when, &mut |amount| budget.charge(amount))? { return Err(IrVerifyError::new("guarded output condition does not exactly classify its source")); }
            let expected = super::decode_scheme_type(store, &parent_scope, output.outward, budget, 0)?;
            if types.get(&instruction).is_none_or(|actual| !super::body_types_equal(actual, &expected)) { return Err(IrVerifyError::new("guarded output has no matching parent body type")); }
        }
        if !prefix.actual_null_comparison(decoder, comparison, source, &mut |amount| budget.charge(amount))? {
            return Err(IrVerifyError::new("guard comparison does not test its actual source for null"));
        }
    }
    for (&instruction, &id) in &census.memberships {
        budget.charge(1)?;
        if decoder.instruction_parent_of(instruction)?.is_some_and(|parent| census.memberships.get(&parent) == Some(&id)) { continue; }
        let source = census.scope(id)?.metadata.source_instruction as usize;
        if !prefix.guarded_nonnull_scope(decoder, instruction, source, &mut |amount| budget.charge(amount))? {
            return Err(IrVerifyError::new("guard-local body fact has no dominating non-null source proof"));
        }
    }
    Ok(())
}

pub(super) fn authenticates_read(
    store: &super::FullStore, decoder: &super::FullDecoder<'_>, scope: &SchemeScope,
    instruction: usize, actual: &super::SchemeType, claimed: &super::SchemeType,
    prefix: Option<&super::ProducerPrefixContext<'_>>, budget: &mut super::SchemeInstantiationBudget,
) -> Result<bool, IrVerifyError> {
    let GuardScopes::Scoped(census) = &scope.guards else { return Ok(false); };
    let Some(prefix) = prefix else { return Ok(false); };
    let mut active = scope.active_guard;
    let mut ancestry = Vec::new();
    while let Some(id) = active {
        budget.charge(1)?;
        ancestry.push(id);
        if ancestry.len() > crate::sema::constraints::MAX_TYPE_DEPTH { return Err(IrVerifyError::new("guard read ancestry is too deep")); }
        active = census.parent(id)?;
    }
    for &id in ancestry.iter().rev() {
        let pack = census.scope(id)?;
        let parent_scope = scope.with_guard(census.parent(id)?)?;
        let local_scope = scope.with_guard(Some(id))?;
        for read in super::bounded(pack.metadata.reads, &store.scheme_guard_reads, "guard read range is invalid")? {
            budget.charge(1)?;
            let view = super::decode_scheme_type(store, &local_scope, read.view, budget, 0)?;
            if !super::body_types_equal(claimed, &view) { continue; }
            let source = super::decode_scheme_type(store, &parent_scope, read.source, budget, 0)?;
            if super::body_types_equal(actual, &source) && (instruction == read.instruction as usize
                || prefix.guard_identity_read_source(decoder, instruction, read.instruction as usize, &mut |amount| budget.charge(amount))?)
            { return Ok(true); }
        }
    }
    budget.charge_scheme_clone(actual)?;
    let mut proven = vec![actual.clone()];
    let mut source_identities = BTreeMap::<usize, Vec<(super::SchemeType, super::SchemeType)>>::new();
    for id in ancestry.into_iter().rev() {
        let pack = census.scope(id)?;
        let parent_scope = scope.with_guard(census.parent(id)?)?;
        let local_scope = scope.with_guard(Some(id))?;
        let source = super::decode_scheme_type(store, &parent_scope, pack.metadata.source, budget, 0)?;
        let view = super::decode_scheme_type(store, &local_scope, pack.metadata.view, budget, 0)?;
        let identities = source_identities.get(&(pack.metadata.source_instruction as usize)).map(Vec::as_slice).unwrap_or(&[]);
        budget.charge(proven.len().saturating_mul(identities.len() + 1))?;
        let known_source = proven.iter().any(|actual| super::body_types_equal(actual, &source))
            || identities.iter().any(|(original, view)| super::body_types_equal(view, &source)
                && proven.iter().any(|actual| super::body_types_equal(actual, original)));
        if known_source
            && prefix.guarded_nonnull_read(decoder, instruction, pack.metadata.source_instruction as usize, &mut |amount| budget.charge(amount))?
        {
            if super::body_types_equal(claimed, &view) { return Ok(true); }
            proven.push(view);
        }
        for read in super::bounded(pack.metadata.reads, &store.scheme_guard_reads, "guard read range is invalid")? {
            budget.charge(1)?;
            let source = super::decode_scheme_type(store, &parent_scope, read.source, budget, 0)?;
            let view = super::decode_scheme_type(store, &local_scope, read.view, budget, 0)?;
            if super::body_types_equal(claimed, &view) && (instruction == read.instruction as usize
                || prefix.guard_identity_read_source(decoder, instruction, read.instruction as usize, &mut |amount| budget.charge(amount))?) {
                budget.charge(proven.len())?;
                if proven.iter().any(|actual| super::body_types_equal(actual, &source)) {
                    return Ok(true);
                }
            }
            budget.charge(1)?;
            source_identities.entry(read.instruction as usize).or_default().push((source, view));
        }
    }
    Ok(false)
}

fn replace_record_field(record: &super::SchemeType, path: &[crate::symbol::Name], source: &super::SchemeType, view: &super::SchemeType) -> Option<super::SchemeType> {
    let super::SchemeType::Record { fields, tail } = record else { return None; };
    let (head, rest) = path.split_first()?;
    let field = fields.get(head)?;
    let replaced = if rest.is_empty() {
        if !super::body_types_equal(field, source) { return None; }
        view.clone()
    } else {
        replace_record_field(field, rest, source, view)?
    };
    let mut fields = fields.clone();
    fields.insert(*head, replaced);
    Some(super::SchemeType::Record { fields, tail: *tail })
}

pub(super) fn authenticates_record_read(
    store: &super::FullStore, decoder: &super::FullDecoder<'_>, scope: &SchemeScope,
    instruction: usize, actual: &super::SchemeType, claimed: &super::SchemeType,
    prefix: Option<&super::ProducerPrefixContext<'_>>, budget: &mut super::SchemeInstantiationBudget,
) -> Result<bool, IrVerifyError> {
    let GuardScopes::Scoped(census) = &scope.guards else { return Ok(false); };
    let Some(prefix) = prefix else { return Ok(false); };
    if !matches!(actual, super::SchemeType::Record { .. }) || !matches!(claimed, super::SchemeType::Record { .. }) { return Ok(false); }
    let mut active = scope.active_guard;
    let mut ancestry = Vec::new();
    while let Some(id) = active {
        budget.charge(1)?;
        ancestry.push(id);
        if ancestry.len() > crate::sema::constraints::MAX_TYPE_DEPTH { return Err(IrVerifyError::new("guard read ancestry is too deep")); }
        active = census.parent(id)?;
    }
    budget.charge_scheme_clone(actual)?;
    let mut proven = actual.clone();
    for id in ancestry.into_iter().rev() {
        let pack = census.scope(id)?;
        let parent_scope = scope.with_guard(census.parent(id)?)?;
        let local_scope = scope.with_guard(Some(id))?;
        let Some(path) = prefix.guarded_record_field_read(decoder, instruction, pack.metadata.source_instruction as usize, &mut |amount| budget.charge(amount))? else { continue; };
        let source = super::decode_scheme_type(store, &parent_scope, pack.metadata.source, budget, 0)?;
        let view = super::decode_scheme_type(store, &local_scope, pack.metadata.view, budget, 0)?;
        budget.charge_scheme_clone(&proven)?;
        let Some(next) = replace_record_field(&proven, &path, &source, &view) else { continue; };
        proven = next;
        if super::body_types_equal(claimed, &proven) { return Ok(true); }
    }
    Ok(false)
}

pub(super) fn verify_ground_bindings(
    store: &super::FullStore, root: &super::FullScheme, scope: &SchemeScope,
    scopes: &[Option<SchemeScope>],
    arguments: super::super::schemes::FullInstantiation, substitution: &super::CallSubstitution,
    type_coverage: &mut [bool], row_coverage: &mut [bool], field_coverage: &mut [bool],
    budget: &mut super::SchemeInstantiationBudget,
) -> Result<super::SchemeBinderEvidence, IrVerifyError> {
    let GuardScopes::Scoped(census) = &scope.guards else {
        return if arguments.guard_bindings.len == 0 && arguments.guard_call_bindings.len == 0 { Ok(super::SchemeBinderEvidence::default()) } else { Err(IrVerifyError::new("unguarded callable has guard bindings")) };
    };
    scope.owned_requirements(root)?;
    budget.charge(substitution.types.len() + substitution.rows.iter().map(BTreeMap::len).sum::<usize>() + substitution.effects.len())?;
    let original_owner = census.owner;
    let mut computed = super::SchemeBinderEvidence::default();
    let mut pending = vec![(census.owner, None, arguments, Arc::new(substitution.clone()), None)];
    while let Some((owner, parent_id, arguments, parent, mut local_evidence)) = pending.pop() {
        budget.charge(1)?;
        let root = store.scheme(owner)?;
        let scope = scopes.get(owner.index()).and_then(Option::as_ref).ok_or_else(|| IrVerifyError::new("guard target has no verified callable scope"))?;
        let GuardScopes::Scoped(census) = &scope.guards else { return Err(IrVerifyError::new("guard target has no callable-owned census")); };
        if census.owner != owner { return Err(IrVerifyError::new("guard target belongs to another callable")); }
        let active = scope.with_guard(parent_id)?;
        let calls = super::bounded(active.guard_calls, &store.scheme_guard_calls, "guard call requirement range is invalid")?;
        let call_bindings = super::bounded(arguments.guard_call_bindings, &store.call_guard_bindings, "guard call binding range is invalid")?;
        if calls.len() != call_bindings.len() { return Err(IrVerifyError::new("guard call bindings are incomplete")); }
        for (ordinal, (call, binding)) in calls.iter().zip(call_bindings).enumerate() {
            let (resolved, output_evidence) = super::guard_calls::resolve_with_output_evidence(store, *call, u32::try_from(ordinal).map_err(|_| IrVerifyError::new("guard call ordinal is invalid"))?, Arc::clone(&parent), budget)?;
            let target_root = store.scheme(resolved.owner)?;
            let target_scope = scopes.get(resolved.owner.index()).and_then(Option::as_ref).ok_or_else(|| IrVerifyError::new("guard call target has no verified scope"))?;
            if let Some((arguments, local, evidence)) = verify_ground_slot(store, target_root, target_scope, resolved.scope, resolved.metadata, *binding, resolved.parent, type_coverage, row_coverage, field_coverage, budget)? {
                pending.push((resolved.owner, Some(resolved.scope), arguments, local, Some(evidence)));
            }
            if owner == original_owner && parent_id.is_none() && let Some(evidence) = output_evidence {
                evidence.extend(owner, &active, &mut computed)?;
            } else if let (Some(evidence), Some(local)) = (output_evidence, local_evidence.as_mut()) {
                evidence.extend(owner, &active, local)?;
            }
        }
        let children = census.children.get(&parent_id).map(Vec::as_slice).unwrap_or(&[]);
        let bindings = super::bounded(arguments.guard_bindings, &store.call_guard_bindings, "guard binding range is invalid")?;
        if children.len() != bindings.len() { return Err(IrVerifyError::new("guard call bindings are incomplete")); }
        for (&id, binding) in children.iter().zip(bindings) {
            let metadata = census.scope(id)?.metadata;
            let local = verify_ground_slot(store, root, scope, id, metadata, *binding, Arc::clone(&parent), type_coverage, row_coverage, field_coverage, budget)?;
            if let Some(output) = metadata.output {
                if owner == original_owner && parent_id.is_none() {
                    let (types, rows) = super::scheme_type_binders(store, output.outward, budget)?;
                    computed.types.extend(types);
                    computed.rows.extend(rows);
                } else if let Some(evidence) = local_evidence.as_mut() {
                    extend_nested_output_evidence(store, output, evidence, budget)?;
                }
            }
            if let Some((arguments, local, evidence)) = local { pending.push((owner, Some(id), arguments, local, Some(evidence))); }
        }
        if let (Some(id), Some(evidence)) = (parent_id, local_evidence.as_ref()) {
            let bindings = &census.scope(id)?.bindings;
            if !bindings.types.clone().all(|binder| evidence.types.contains(&binder)) || !bindings.rows.clone().all(|binder| evidence.rows.contains(&binder)) {
                return Err(IrVerifyError::new("guard local substitution has no independently checked input evidence"));
            }
        }
    }
    Ok(computed)
}

/// A nested guarded output determines the binders of its outward type, because
/// that type was compared with the branches the source selects. A binder that a
/// branch type also names is not determined by the comparison.
pub(super) fn extend_nested_output_evidence(
    store: &super::FullStore, output: super::super::guard_schemes::FullGuardOutput,
    evidence: &mut super::SchemeBinderEvidence, budget: &mut super::SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let (outward_types, outward_rows) = super::scheme_type_binders(store, output.outward, budget)?;
    let (present_types, present_rows) = super::scheme_type_binders(store, output.present, budget)?;
    let (absent_types, absent_rows) = super::scheme_type_binders(store, output.absent, budget)?;
    evidence.types.extend(outward_types.into_iter().filter(|binder| !present_types.contains(binder) && !absent_types.contains(binder)));
    evidence.rows.extend(outward_rows.into_iter().filter(|binder| !present_rows.contains(binder) && !absent_rows.contains(binder)));
    Ok(())
}

fn verify_ground_slot(
    store: &super::FullStore, root: &super::FullScheme, scope: &SchemeScope,
    id: GuardScopeId, metadata: FullGuardScope, binding: super::super::guard_schemes::FullGuardBinding,
    parent: Arc<super::CallSubstitution>, type_coverage: &mut [bool], row_coverage: &mut [bool], field_coverage: &mut [bool],
    budget: &mut super::SchemeInstantiationBudget,
) -> Result<Option<(super::super::schemes::FullInstantiation, Arc<super::CallSubstitution>, super::SchemeBinderEvidence)>, IrVerifyError> {
    use super::super::guard_schemes::FullGuardBinding;
    use crate::sema::guarded_requirements::{non_null_source, NonNullSource};
    let GuardScopes::Scoped(census) = &scope.guards else { return Err(IrVerifyError::new("guard slot has no callable-owned census")); };
    let pack = census.scope(id)?;
    if pack.metadata != metadata { return Err(IrVerifyError::new("guard slot metadata belongs to another callable")); }
    let parent_id = census.parent(id)?;
    budget.charge(1)?;
    let source = super::instantiate_bound_type(store, metadata.source, &parent, budget, 0)?;
    let actual = non_null_source(&source).map_err(|_| IrVerifyError::new("guard call source has no closed non-null classification"))?;
    let (local_arguments, payload) = match (actual, binding) {
        (NonNullSource::Null, FullGuardBinding::Null) => {
            if let Some(exports) = metadata.effects {
                let outward = super::effects::instantiate_prepared_contract(store, exports.outward, &parent, budget)?;
                if outward.closed() != Some(crate::sema::effects::EffectSet::default()) { return Err(IrVerifyError::new("absent guard exports executable effects")); }
            }
            if let Some(output) = metadata.output { verify_output(store, metadata, output, &parent, None, budget)?; }
            return Ok(None);
        },
        (NonNullSource::NonNull(payload), FullGuardBinding::NonNull(local))
        | (NonNullSource::Optional(payload), FullGuardBinding::Optional(local)) => (local, payload),
        _ => return Err(IrVerifyError::new("guard call binding disagrees with its actual source classification")),
    };
            let local_scope = scope.with_guard(Some(id))?;
            let types = super::mark_range(local_arguments.type_arguments, &store.call_type_arguments, type_coverage, "guard type arguments are invalid or overlap")?;
            let rows = super::mark_range(local_arguments.row_arguments, &store.call_row_arguments, row_coverage, "guard row arguments are invalid or overlap")?;
            let effects = super::bounded(local_arguments.effect_arguments, &store.call_effect_arguments, "guard effect arguments are invalid")?;
            let local = super::build_pack_substitution(store, &local_scope, types, rows, effects, field_coverage, Some(Arc::clone(&parent)))?;
            if let Some(exports) = metadata.effects {
                let outward = super::effects::instantiate_prepared_contract(store, exports.outward, &parent, budget)?;
                let actual = super::effects::instantiate_prepared_contract(store, exports.local, &local, budget)?;
                if actual.closed().is_none() || outward != actual { return Err(IrVerifyError::new("live guard effect export disagrees with its actual local contribution")); }
            }
            let actual_view = super::instantiate_bound_type(store, metadata.view, &local, budget, 0)?;
            if &actual_view != payload
                && !matches!((payload, &actual_view), (crate::sema::types::Type::UInt, crate::sema::types::Type::Int))
            { return Err(IrVerifyError::new("guard local payload disagrees with its actual source")); }
            if let Some(output) = metadata.output { verify_output(store, metadata, output, &parent, Some(&local), budget)?; }
            let mut evidence = super::SchemeBinderEvidence::default();
            let mut ancestor = parent_id;
            evidence.types.extend(census.root.types.clone());
            evidence.rows.extend(census.root.rows.clone());
            while let Some(ancestor_id) = ancestor {
                let ancestor_pack = census.scope(ancestor_id)?;
                evidence.types.extend(ancestor_pack.bindings.types.clone());
                evidence.rows.extend(ancestor_pack.bindings.rows.clone());
                ancestor = census.parent(ancestor_id)?;
            }
            let validated = super::ValidatedCallSubstitution::new(store, &local_scope, &local, budget)?;
            super::verify_scheme_argument_evidence(store, &local_scope, metadata.view, &actual_view, &validated, &mut evidence, budget, 0)?;
            for read in super::bounded(metadata.reads, &store.scheme_guard_reads, "guard read range is invalid")? {
                let actual = super::instantiate_bound_type(store, read.source, &parent, budget, 0)?;
                let view = super::instantiate_bound_type(store, read.view, &local, budget, 0)?;
                if actual != view { return Err(IrVerifyError::new("guard identity read changes its actual source type")); }
                super::verify_scheme_argument_evidence(store, &local_scope, read.view, &actual, &validated, &mut evidence, budget, 0)?;
            }
            let substitution = super::applications::ApplicationSubstitution::Ground(&validated);
            super::effects::verify_prepared_predicates(store, &local_scope, root, &local, budget)?;
            super::applications::verify_bindings(store, root, &local_scope, substitution, None,
                super::bounded(local_arguments.application_bindings, &store.call_application_bindings, "guard application bindings are invalid")?, budget)?;
            let operation_bindings = super::bounded(local_arguments.operation_bindings, &store.call_operation_bindings, "guard operation bindings are invalid")?;
            super::operations::verify_bindings(store, root, &local_scope, substitution, None, operation_bindings, budget)?;
            super::methods::verify_bindings(store, root, &local_scope, substitution, None,
                super::bounded(local_arguments.method_bindings, &store.call_method_bindings, "guard method bindings are invalid")?, budget)?;
            super::wrappers::verify_bindings(store, root, &local_scope, substitution, None, operation_bindings,
                super::bounded(local_arguments.wrapper_bindings, &store.call_wrapper_bindings, "guard wrapper bindings are invalid")?, budget)?;
            super::applications::extend_call_binder_evidence(store, root, &local_scope, substitution, &mut evidence, budget)?;
    Ok(Some((local_arguments, Arc::new(local), evidence)))
}

fn verify_output(store: &super::FullStore, metadata: FullGuardScope, output: super::super::guard_schemes::FullGuardOutput, parent: &super::CallSubstitution, local: Option<&super::CallSubstitution>, budget: &mut super::SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    use crate::sema::guarded_requirements::{non_null_source, NonNullSource};
    let source = super::instantiate_bound_type(store, metadata.source, parent, budget, 0)?;
    let outward = super::instantiate_bound_type(store, output.outward, parent, budget, 0)?;
    let actual = match non_null_source(&source).map_err(|_| IrVerifyError::new("guard output has no actual source classification"))? {
        NonNullSource::Null => super::instantiate_bound_type(store, output.absent, parent, budget, 0)?,
        NonNullSource::NonNull(_) => super::instantiate_bound_type(store, output.present, local.ok_or_else(|| IrVerifyError::new("live guard output has no local pack"))?, budget, 0)?,
        NonNullSource::Optional(_) => {
            let present = super::instantiate_bound_type(store, output.present, local.ok_or_else(|| IrVerifyError::new("optional guard output has no local pack"))?, budget, 0)?;
            let absent = super::instantiate_bound_type(store, output.absent, parent, budget, 0)?;
            crate::sema::check::join_guarded_output(&present, &absent).ok_or_else(|| IrVerifyError::new("guard output branches have no canonical join"))?
        }
    };
    if outward != actual { return Err(IrVerifyError::new("guard output disagrees with its actual selected branch types")); }
    Ok(())
}
